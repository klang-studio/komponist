//! Renders single Reed notes for the calibration against recordings
//! (Forte engine revision, internal notes): `cargo run --release -p
//! komponist-forte --example reed_notes -- <out_dir> a1ff ab3mp …`. Each name
//! is a note (`a1`, `db4` …) and a layer (`pp`, `mp`, `f`, `ff`, the
//! velocity ranges of the reference mapping); writes `<name>.wav`, 6 s of
//! 32-bit float mono at 48 kHz from the engine alone, key held throughout.
use std::{fs, io::Write, path::Path};

use komponist_forte::{ForteProcessor, Model, Patch};
use komponist_processor::{Event, EventKind, NOTE_ID_NONE};

const RATE: f32 = 48_000.;
const SECONDS: f32 = 6.;

fn key(name: &str) -> Option<(u8, u8)> {
    let notes = [
        ("db", 1),
        ("eb", 3),
        ("gb", 6),
        ("ab", 8),
        ("bb", 10),
        ("c", 0),
        ("d", 2),
        ("e", 4),
        ("f", 5),
        ("g", 7),
        ("a", 9),
        ("b", 11),
    ];
    let (pitch, rest) = notes
        .iter()
        .find_map(|(n, p)| name.strip_prefix(n).map(|rest| (*p, rest)))?;
    let octave = rest.get(..1)?.parse::<u8>().ok()?;
    // Centers of the reference mapping's velocity ranges.
    let velocity = match &rest[1..] {
        "pp" => 20,
        "mp" => 52,
        "f" => 78,
        "ff" => 110,
        _ => return None,
    };
    Some((12 * (octave + 1) + pitch, velocity))
}

fn main() {
    let mut args = std::env::args().skip(1);
    let dir = args.next().expect("output directory");
    let dir = Path::new(&dir);
    fs::create_dir_all(dir).unwrap();
    for name in args {
        let (key, velocity) = key(&name).unwrap_or_else(|| panic!("note name {name}"));
        let mut p = ForteProcessor::new(Patch {
            model: Model::Reed,
            ..Patch::default()
        });
        komponist_processor::Processor::activate(&mut p, RATE, 512).unwrap();
        let frames = (SECONDS * RATE) as usize;
        let (mut left, mut right) = (vec![0.; frames], vec![0.; frames]);
        let on = Event {
            offset: 0,
            kind: EventKind::NoteOn {
                channel: 0,
                key,
                note_id: NOTE_ID_NONE,
                velocity,
            },
        };
        p.render_events(&[on], [&mut left[..512], &mut right[..512]]);
        for (l, r) in left[512..]
            .chunks_mut(512)
            .zip(right[512..].chunks_mut(512))
        {
            p.render_events(&[], [l, r]);
        }
        let mut data = Vec::with_capacity(frames * 4 + 44);
        let bytes = (frames * 4) as u32;
        data.extend_from_slice(b"RIFF");
        data.extend_from_slice(&(36 + bytes).to_le_bytes());
        data.extend_from_slice(b"WAVEfmt ");
        data.extend_from_slice(&16u32.to_le_bytes());
        data.extend_from_slice(&3u16.to_le_bytes());
        data.extend_from_slice(&1u16.to_le_bytes());
        data.extend_from_slice(&(RATE as u32).to_le_bytes());
        data.extend_from_slice(&(RATE as u32 * 4).to_le_bytes());
        data.extend_from_slice(&4u16.to_le_bytes());
        data.extend_from_slice(&32u16.to_le_bytes());
        data.extend_from_slice(b"data");
        data.extend_from_slice(&bytes.to_le_bytes());
        for x in &left {
            data.extend_from_slice(&x.to_le_bytes());
        }
        fs::File::create(dir.join(format!("{name}.wav")))
            .unwrap()
            .write_all(&data)
            .unwrap();
    }
}
