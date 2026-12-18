//! Bit-exact reference renders: a fixed set of scenarios (every part in both models, model
//! switches in a tail, kit tuning, resonance, room, every factory kit with a dense pattern, several
//! block sizes) and the parameter list and card layout, hashed and compared with
//! `testdata/render-hashes-<os>-<arch>-<profile>.txt`. They guard refactors that must not change
//! the sound. The repository holds the references of macOS aarch64 (dev and release; CI runs the
//! dev build there), where a missing file fails; another target without a reference file skips
//! with a note (the platform's libm, and the constant folding of an optimized build, may differ
//! in the last bit).
//!
//! `KESSEL_WRITE_RENDER_HASHES=1` writes the reference of the current target instead of
//! comparing; only for a change that is meant to alter the sound, explained in its commit.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use komponist_i18n::Lang;
use komponist_model::params::ParamId;

use crate::SPEC;
use crate::engine::{Art, Engine};

const RATE: f32 = 48_000.0;

const ARTS: [Art; 15] = [
    Art::Kick,
    Art::Snare,
    Art::Rimshot,
    Art::CrossStick,
    Art::Clap,
    Art::Tom(0),
    Art::Tom(1),
    Art::Tom(2),
    Art::Closed,
    Art::Open,
    Art::Pedal,
    Art::Bow,
    Art::Bell,
    Art::Crash,
    Art::Kick,
];

const MODELS: [&str; 6] = [
    "kick_model",
    "snare_model",
    "toms_model",
    "hats_model",
    "ride_model",
    "crash_model",
];

/// FNV-1a over bytes.
struct Hash(u64);

impl Hash {
    fn new() -> Self {
        Hash(0xcbf2_9ce4_8422_2325)
    }

    fn bytes(&mut self, b: &[u8]) {
        for &x in b {
            self.0 ^= u64::from(x);
            self.0 = self.0.wrapping_mul(0x0100_0000_01b3);
        }
    }

    fn samples(&mut self, x: &[f32]) {
        for v in x {
            self.bytes(&v.to_bits().to_le_bytes());
        }
    }
}

/// The core index of parameter `key`.
fn index(key: &str) -> usize {
    SPEC.wire(&ParamId::new(key))
        .unwrap_or_else(|| panic!("no {key}")) as usize
}

fn set(e: &mut Engine, key: &str, value: f64) {
    let i = index(key);
    e.set_param(i, SPEC.params()[i].snap(value));
}

fn engine(values: &[(&str, f64)]) -> Engine {
    let mut e = Engine::new(RATE);
    for (key, value) in values {
        set(&mut e, key, *value);
    }
    e
}

/// Renders `frames` in blocks of `block`, hashing both channels.
fn render(e: &mut Engine, frames: usize, block: usize, h: &mut Hash) {
    let mut l = vec![0.0; block];
    let mut r = vec![0.0; block];
    let mut left = frames;
    while left > 0 {
        let n = left.min(block);
        e.process([&mut l[..n], &mut r[..n]]);
        h.samples(&l[..n]);
        h.samples(&r[..n]);
        left -= n;
    }
}

/// A dense pattern of one second: (frame, articulation, velocity); `None` chokes the crash.
fn pattern() -> Vec<(usize, Option<Art>, u8)> {
    let step = 3000;
    let mut p = Vec::new();
    for i in 0..16 {
        let at = i * step;
        p.push((
            at,
            Some(if i % 4 == 0 { Art::Kick } else { Art::Closed }),
            100,
        ));
        if i % 8 == 4 {
            p.push((at, Some(Art::Snare), 112));
        }
        if i % 2 == 1 {
            p.push((at + 750, Some(Art::Closed), 60 + 4 * i as u8));
        }
    }
    p.extend([
        (6_000, Some(Art::Clap), 90),
        (9_000, Some(Art::Open), 96),
        (12_000, Some(Art::Pedal), 80),
        (21_000, Some(Art::Rimshot), 120),
        (25_500, Some(Art::CrossStick), 70),
        (30_000, Some(Art::Tom(0)), 110),
        (33_000, Some(Art::Tom(1)), 105),
        (36_000, Some(Art::Tom(2)), 100),
        (39_000, Some(Art::Crash), 127),
        (40_500, Some(Art::Bow), 90),
        (42_000, Some(Art::Bell), 100),
        (45_000, None, 0),
    ]);
    p.sort_by_key(|(at, _, _)| *at);
    p
}

fn play(e: &mut Engine, events: &[(usize, Option<Art>, u8)], total: usize, block: usize) -> u64 {
    let mut h = Hash::new();
    let mut at = 0;
    for &(when, art, vel) in events {
        render(e, when - at, block, &mut h);
        at = when;
        match art {
            Some(art) => e.strike(art, vel),
            None => e.choke_crash(),
        }
    }
    render(e, total - at, block, &mut h);
    h.0
}

/// Every scenario's hash, by name.
fn scenarios() -> Vec<(String, u64)> {
    let mut out = Vec::new();
    // Every articulation in all three models.
    for model in [0.0, 1.0, 2.0] {
        let models: Vec<(&str, f64)> = MODELS.iter().map(|m| (*m, model)).collect();
        for (i, &art) in ARTS.iter().enumerate().take(14) {
            let mut e = engine(&models);
            e.strike(art, 100);
            let mut h = Hash::new();
            render(&mut e, 4800, 64, &mut h);
            out.push((format!("part {i} {art:?} model {model}"), h.0));
        }
    }
    let mut e = engine(&[("kick_model", 2.0)]);
    let events = [(0, Some(Art::Kick), 111), (2317, Some(Art::Kick), 78)];
    out.push((
        "FM kick with retrigger".to_owned(),
        play(&mut e, &events, 9600, 17),
    ));
    // Model switches in the tail, in odd blocks.
    for (from, to) in [
        (0.0, 1.0),
        (1.0, 0.0),
        (0.0, 2.0),
        (2.0, 1.0),
        (1.0, 2.0),
        (2.0, 0.0),
    ] {
        for (i, &art) in ARTS.iter().enumerate().take(14) {
            let models: Vec<(&str, f64)> = MODELS.iter().map(|m| (*m, from)).collect();
            let mut e = engine(&models);
            let mut h = Hash::new();
            e.strike(art, 110);
            render(&mut e, 2000, 17, &mut h);
            for m in MODELS {
                set(&mut e, m, to);
            }
            e.strike(art, 90);
            render(&mut e, 3000, 17, &mut h);
            out.push((format!("switch {i} {art:?} {from} → {to}"), h.0));
        }
    }
    // Kit tuning, resonance and room, both models.
    for model in [0.0, 1.0] {
        let models: Vec<(&str, f64)> = MODELS.iter().map(|m| (*m, model)).collect();
        let cases: [(&str, Vec<(&str, f64)>); 3] = [
            ("kit tune", vec![("kit_tune", 7.0)]),
            ("resonance", vec![("kit_resonance", 1.0), ("kit_room", 0.0)]),
            ("room", vec![("kit_room", 1.0), ("kit_room_size", 1.0)]),
        ];
        for (name, values) in cases {
            let mut e = engine(&models.iter().copied().chain(values).collect::<Vec<_>>());
            let mut h = Hash::new();
            for &art in &ARTS {
                e.strike(art, 105);
                render(&mut e, 1200, 64, &mut h);
                if name == "kit tune" && art == Art::Crash {
                    set(&mut e, "kit_tune", -5.0);
                }
            }
            render(&mut e, 9600, 64, &mut h);
            out.push((format!("{name} model {model}"), h.0));
        }
    }
    // Every factory kit with the dense pattern; the first in several block sizes.
    let events = pattern();
    for (index, preset) in SPEC.presets().iter().enumerate() {
        let values = SPEC.preset_values(index).unwrap();
        let blocks: &[usize] = if index == 0 { &[1, 17, 64, 100] } else { &[64] };
        for &block in blocks {
            let mut e = Engine::new(RATE);
            for (w, v) in values.iter().enumerate() {
                e.set_param(w, *v);
            }
            let hash = play(&mut e, &events, 52_000, block);
            out.push((format!("kit {} blocks {block}", preset.name), hash));
        }
    }
    // The parameter list and the card layout.
    for lang in [Lang::De, Lang::En] {
        let mut h = Hash::new();
        for p in SPEC.params_in(lang) {
            h.bytes(serde_json::to_string(p).unwrap().as_bytes());
        }
        out.push((format!("params {lang:?}"), h.0));
        let mut h = Hash::new();
        h.bytes(format!("{:?}", SPEC.layout_in(lang)).as_bytes());
        out.push((format!("layout {lang:?}"), h.0));
    }
    out
}

/// The targets the repository holds reference renders for (both profiles): a missing reference
/// there is an error, not a skip.
const SUPPORTED: [(&str, &str); 1] = [("macos", "aarch64")];

/// The build profile of this test binary, as the reference file names it.
fn profile() -> &'static str {
    if cfg!(debug_assertions) {
        "dev"
    } else {
        "release"
    }
}

fn reference_path(os: &str, arch: &str, profile: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join(format!("testdata/render-hashes-{os}-{arch}-{profile}.txt"))
}

/// The reference renders at `path`, or `None` when there are none and they are not `required`;
/// any other read error, and a missing required reference, is an error.
fn load_reference(path: &Path, required: bool) -> Result<Option<String>, String> {
    match std::fs::read_to_string(path) {
        Ok(text) => Ok(Some(text)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound && !required => Ok(None),
        Err(e) => Err(format!("reference renders {}: {e}", path.display())),
    }
}

/// The reference files of every supported target exist, and a missing reference only skips on
/// another target (F16): a deleted or misnamed file must not turn the bit-exactness check off.
#[test]
fn required_render_references_must_exist() {
    for (os, arch) in SUPPORTED {
        for profile in ["dev", "release"] {
            let path = reference_path(os, arch, profile);
            assert!(path.is_file(), "missing {}", path.display());
        }
    }
    let missing = reference_path("none", "none", "dev");
    assert!(load_reference(&missing, true).is_err());
    assert_eq!(load_reference(&missing, false), Ok(None));
    // Another read error (here: a directory) is an error even where no reference is required.
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("testdata");
    assert!(load_reference(&dir, false).is_err());
}

#[test]
fn the_reference_renders_stay_bit_identical() {
    let (os, arch) = (std::env::consts::OS, std::env::consts::ARCH);
    let path = reference_path(os, arch, profile());
    let write = std::env::var_os("KESSEL_WRITE_RENDER_HASHES").is_some();
    let reference = if write {
        None
    } else {
        let required = SUPPORTED.contains(&(os, arch));
        match load_reference(&path, required) {
            Ok(Some(text)) => Some(text),
            Ok(None) => {
                eprintln!(
                    "no reference renders for this target ({}); skipped",
                    path.display()
                );
                return;
            }
            Err(e) => panic!("{e}"),
        }
    };
    let got = scenarios();
    let mut text = String::new();
    for (name, hash) in &got {
        writeln!(text, "{hash:016x} {name}").unwrap();
    }
    let Some(reference) = reference else {
        std::fs::write(&path, &text).unwrap();
        return;
    };
    let mut changed = Vec::new();
    for (want, got) in reference.lines().zip(text.lines()) {
        if want != got {
            changed.push(format!("{want}  →  {got}"));
        }
    }
    assert_eq!(
        reference.lines().count(),
        got.len(),
        "the scenario list changed"
    );
    assert!(
        changed.is_empty(),
        "renders changed:\n{}",
        changed.join("\n")
    );
}
