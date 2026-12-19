//! Render each preset to a stereo WAV, without opening any audio or MIDI ports.
use komponist_device_core::Dsp;
use komponist_wind::{SPEC, Wind};
use std::io::{BufWriter, Write};
use std::path::PathBuf;
fn main() -> std::io::Result<()> {
    let path = PathBuf::from(std::env::args_os().nth(1).expect("output directory"));
    std::fs::create_dir_all(&path)?;
    let mut wind = Wind::default();
    let mut frames = Vec::new();
    for (i, preset) in SPEC.presets().iter().enumerate() {
        for (j, v) in SPEC.preset_values(i).unwrap().into_iter().enumerate() {
            wind.set_param(j, v);
        }
        wind.reset();
        frames.clear();
        let base = [62, 69, 62, 57, 48, 69, 45, 62, 62, 57, 55, 57][i];
        let chord = preset.name == "Sax Section";
        let voices = if chord { &[0, 4, 7, 10][..] } else { &[0][..] };
        let mut last = None;
        for (key, velocity, blocks, connect) in [
            (0, 67, 48, true),
            (3, 81, 37, true),
            (5, 92, 55, true),
            (7, 101, 135, false),
            (5, 84, 38, false),
            (3, 72, 37, true),
            (0, 64, 160, false),
        ] {
            for &offset in voices {
                wind.note_on(base + key + offset, velocity);
            }
            if let Some(old) = last {
                for &offset in voices {
                    wind.note_off(base + old + offset);
                }
            }
            last = connect.then_some(key);
            for block in 0..blocks + if connect { 0 } else { 40 } {
                if block == blocks {
                    for &offset in voices {
                        wind.note_off(base + key + offset);
                    }
                }
                let mut left = [0.; 256];
                let mut right = [0.; 256];
                wind.process([&[]; 2], [&mut left, &mut right]);
                for (l, r) in left.into_iter().zip(right) {
                    frames.extend([l, r]);
                }
            }
        }
        let mut out = BufWriter::new(std::fs::File::create(
            path.join(format!("{}.wav", preset.name)),
        )?);
        let bytes = frames.len() as u32 * 2;
        out.write_all(b"RIFF")?;
        out.write_all(&(36 + bytes).to_le_bytes())?;
        out.write_all(b"WAVEfmt \x10\0\0\0\x01\0\x02\0")?;
        for n in [48000_u32, 192000] {
            out.write_all(&n.to_le_bytes())?;
        }
        out.write_all(b"\x04\0\x10\0data")?;
        out.write_all(&bytes.to_le_bytes())?;
        for &s in &frames {
            out.write_all(&((s * 32767.) as i16).to_le_bytes())?;
        }
        out.flush()?;
    }
    Ok(())
}
