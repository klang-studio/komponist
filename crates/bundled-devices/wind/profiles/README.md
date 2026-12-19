# Reed profiles

`sources.csv` pins the 111 CC0 recordings used here, including the upstream revision, URL and SHA-256 of every WAV. The source licenses are [VSCO 2 Community Edition](https://github.com/sgossner/VSCO-2-CE/blob/master/LICENSE) and [VCSL](https://github.com/sgossner/VCSL#license). No original waveforms are embedded.

From this directory, with Python, NumPy and SciPy installed, run the following to verify the bank. Omit `--download` for an existing cache of the original WAVs. Use `--write` only when intentionally regenerating the bank.

```sh
cache=$(mktemp -d)
python3 generate.py "$cache" --download
```

The file stores two pressure layers each for clarinet, tenor sax, bassoon and oboe, in that order. Each layer starts with a one-byte count. Each record starts with a MIDI key followed by 41 frames of 80 little-endian unsigned Q2.14 magnitudes. Frames are spaced 10 ms through 100 ms and 50 ms through 1.6 s. The held portion loops with a smooth change of direction. Geometry shifts the pitch at which a profile is read. Soprano, alto and baritone use the tenor spectra with size-dependent filtering. They remain approximations.

Run `cargo run -p komponist-wind --example reeds -- /tmp/wind-reeds` from the workspace to audition the factory presets offline.
