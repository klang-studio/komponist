//! Embeds the CC0 recordings in `samples/` (Karoryfer Samples as FLAC, VCSL as WAV) into the
//! crate: writes `files.rs` with one `include_bytes!` per file `samples/SOURCES.tsv` lists, keyed
//! by its stem, sorted by name. Fails when a recording is missing, a Git LFS pointer or no
//! FLAC or WAV file, or when its SHA-256 differs from the manifest (`src/recordings.rs`).

use std::fmt::Write as _;
use std::path::Path;

#[path = "src/recordings.rs"]
mod recordings;

fn main() {
    let dir = Path::new(&std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("samples");
    println!("cargo:rerun-if-changed=samples");
    let mut files = match recordings::check(&dir) {
        Ok(files) => files,
        Err(e) => panic!("Kessel's recordings: {e}"),
    };
    files.sort();
    let mut s = String::from("pub static FILES: &[(&str, &[u8])] = &[\n");
    for path in &files {
        let stem = path.file_stem().and_then(|s| s.to_str()).unwrap();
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
