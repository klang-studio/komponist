# Reed profiles

`sources.csv` pins the 111 CC0 recordings used here, including the upstream revision, URL and SHA-256 of every WAV. The source licenses are [VSCO 2 Community Edition](https://github.com/sgossner/VSCO-2-CE/blob/master/LICENSE) and [VCSL](https://github.com/sgossner/VCSL#license). No original waveforms are embedded.

From this directory, with Python, NumPy and SciPy installed, run the following to verify the bank. Omit `--download` for an existing cache of the original WAVs. Use `--write` only when intentionally regenerating the bank.

```sh
cache=$(mktemp -d)
python3 generate.py "$cache" --download
```

The file stores two pressure layers each for clarinet, tenor sax, bassoon and oboe, in that order. Each layer starts with a one-byte count. Each record starts with a MIDI key followed by 41 frames of 80 little-endian unsigned Q2.14 magnitudes. Frames are spaced 10 ms through 100 ms and 50 ms through 1.6 s. The held portion loops with a smooth change of direction. Geometry shifts the pitch at which a profile is read. Soprano, alto and baritone use the tenor spectra with size-dependent filtering. They remain approximations.

Run `cargo run -p komponist-wind --example audition -- /tmp/wind-audition` from the workspace to audition the factory presets offline.

## Brass

Run the same generator with `--brass` and a cache of the 75 CC0 VSCO 2 CE recordings in `brass.csv`. The layers in `brass.bin` are trumpet, trombone, horn and tuba at two pressures each, with 0.75-frame Gaussian smoothing. Flugelhorn uses the trumpet bank with more conical bore, darker bell and deeper cup. It has no separate recording. Brass and reed banks share the same record format.

## Flute

Use `--flute` with the same generator to reproduce the two flute layers from 17 CC0 VSCO 2 CE sustained notes in `flute.csv` (velocity layers 1 and 3). The bass flute transposes the flute spectra with a wider bore and a longer jet. Woodwind Choir blends the flute and clarinet banks. Neither uses additional recordings.
