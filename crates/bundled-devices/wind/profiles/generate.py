"""Rebuild the CC0 harmonic bank from pinned recordings outside the audio process."""
import argparse
import csv
import hashlib
import itertools
from pathlib import Path
from urllib.parse import unquote
from urllib.request import urlopen

import numpy as np
from scipy import signal
from scipy.io import wavfile
from scipy.ndimage import gaussian_filter1d

ROOT = Path(__file__).resolve().parent
RATE = 24000


def check_pitch(path, note, fundamental, body):
    """Reject a recording whose partials sit closer to a neighbouring semitone than to its note.

    The partial search below is narrower than a semitone, so a mislabelled file would
    otherwise give a profile made of the gaps between its partials.
    """
    def strength(f):
        bins = [round(h*f*8192/RATE) for h in range(1, 81) if h*f < 5000]
        return np.mean([body[max(1, k-1):k+2].max() for k in bins])
    if strength(fundamental) < max(strength(fundamental*2**(s/12)) for s in (-1, 1)):
        raise ValueError(f'{path.name} does not sound at note {note}')


def profile(path, note, smoothing):
    rate, x = wavfile.read(path)
    x = x.astype(float)
    if x.ndim == 2:
        x = x.mean(axis=1)
    x = signal.resample_poly(x, RATE, rate) / np.max(abs(x))
    rms = np.sqrt(np.mean(x[:len(x)//120*120].reshape(-1, 120)**2, axis=1))
    x = x[max(0, np.argmax(rms > np.percentile(rms, 80)*.08)-2)*120:]
    fundamental = 440 * 2**((note-69)/12)
    width = max(1000, int(5*RATE/fundamental))
    frames = np.lib.stride_tricks.sliding_window_view(np.pad(x, width//2), width)[::240][:161]
    fft = abs(np.fft.rfft(frames*np.hanning(width), 8192))
    check_pitch(path, note, fundamental, fft[25:100].mean(axis=0))
    partials = np.zeros((80, 161))
    for i in range(80):
        freq = (i+1)*fundamental
        if freq < 10800:
            margin = min(freq*.026, fundamental*.32)
            lo = max(1, int((freq-margin)*8192/RATE))
            hi = int((freq+margin)*8192/RATE)+1
            partials[i] = fft[:, lo:hi].max(axis=1)
    partials /= np.linalg.norm(partials[:, 25:100], axis=0).mean()
    smooth = gaussian_filter1d(partials, smoothing, axis=1)
    assert np.isfinite(smooth).all() and smooth.min() >= 0 and smooth.max() < 4
    return np.rint(smooth[:, list(range(11))+list(range(15, 161, 5))].T*16384).astype('<u2').tobytes()


def generate(directory, download, name):
    smoothing = .75 if name == 'brass' else .6
    bank = bytearray()
    with (ROOT/('sources.csv' if name == 'reeds' else name+'.csv')).open() as manifest:
        records = list(csv.DictReader(manifest))
    for _, layer in itertools.groupby(records, lambda r: (r['instrument'], r['layer'])):
        files = list(layer)
        bank.append(len(files))
        for row in files:
            url = row['url']
            assert row['license'] == 'CC0-1.0' and row['revision'] in url
            path = directory/unquote(url.split('/')[-1])
            if download and not path.exists():
                path.write_bytes(urlopen(url, timeout=60).read())
            if hashlib.sha256(path.read_bytes()).hexdigest() != row['sha256']:
                raise ValueError(path)
            note = int(row['note'])
            bank.append(note)
            bank.extend(profile(path, note, smoothing))
    return bank


if __name__ == '__main__':
    parser = argparse.ArgumentParser()
    parser.add_argument('directory', type=Path)
    parser.add_argument('--download', action='store_true')
    parser.add_argument('--write', action='store_true')
    group = parser.add_mutually_exclusive_group()
    for bank in ('brass', 'flute'):
        group.add_argument('--'+bank, dest='bank', action='store_const', const=bank)
    parser.set_defaults(bank='reeds')
    args = parser.parse_args()
    data = generate(args.directory, args.download, args.bank)
    target = ROOT/(args.bank+'.bin')
    if args.write:
        target.write_bytes(data)
    if target.read_bytes() != data:
        raise SystemExit('Profile mismatch')
    print(len(data), hashlib.sha256(data).hexdigest())
