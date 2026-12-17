//! Embeds the CC0 recordings in `samples/` (Karoryfer Samples as FLAC, VCSL as WAV) into the
//! crate: writes `files.rs` with one `include_bytes!` per file, keyed by its stem, sorted by name.

use std::fmt::Write as _;
use std::path::Path;

fn main() {
    let dir = Path::new(&std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("samples");
    println!("cargo:rerun-if-changed=samples");
    let mut names: Vec<String> = std::fs::read_dir(&dir)
        .expect("the samples folder")
        .filter_map(|e| e.ok()?.file_name().into_string().ok())
        .filter(|n| n.ends_with(".flac") || n.ends_with(".wav"))
        .collect();
    names.sort();
    let mut s = String::from("pub static FILES: &[(&str, &[u8])] = &[\n");
    for n in &names {
        let stem = n.trim_end_matches(".flac").trim_end_matches(".wav");
        let path = dir.join(n);
        writeln!(
            s,
            "    ({stem:?}, include_bytes!({:?})),",
            path.display().to_string()
        )
        .unwrap();
    }
    s.push_str("];\n");
    let out = Path::new(&std::env::var("OUT_DIR").unwrap()).join("files.rs");
    std::fs::write(out, s).unwrap();
}
