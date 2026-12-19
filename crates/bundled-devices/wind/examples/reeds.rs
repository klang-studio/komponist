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
            change(
                &mut wind,
                voices,
                last.map(|old| base + old),
                base + key,
                velocity,
            );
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

fn change(wind: &mut Wind, voices: &[u8], previous: Option<u8>, next: u8, velocity: u8) {
    let contains = |root: u8, key: u8| voices.iter().any(|offset| root + offset == key);
    // Keep common tones and preserve note-on before note-off for mono legato.
    for &offset in voices {
        if previous.is_none_or(|old| !contains(old, next + offset)) {
            wind.note_on(next + offset, velocity);
        }
    }
    if let Some(old) = previous {
        for &offset in voices {
            if !contains(next, old + offset) {
                wind.note_off(old + offset);
            }
        }
    }
}
#[test]
fn shared_keys_survive_section_changes() {
    let mut wind = Wind::default();
    for (j, v) in SPEC.preset_values(11).unwrap().into_iter().enumerate() {
        wind.set_param(j, v);
    }
    let chord = &[0, 4, 7, 10];
    change(&mut wind, chord, None, 57, 80);
    change(&mut wind, chord, Some(57), 60, 90);
    assert_eq!(wind.motion().voices, 4);
    for key in [64, 67, 60, 70] {
        wind.note_off(key);
    }
    assert_eq!(wind.motion().voices, 0);
}
