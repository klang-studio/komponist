//! The check shared by `build.rs` and the recording tests.
//!
//! The recordings live in Git LFS. A checkout without it holds small text pointers under the
//! same names; embedding those would build a Kessel whose acoustic hi-hat, ride, crash, toms and
//! clap stay silent. So every file `samples/SOURCES.tsv` lists must exist, have the listed size
//! start with its format's header and match the listed SHA-256 digest.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

/// The start of a Git LFS pointer file.
const LFS_POINTER: &[u8] = b"version https://git-lfs";

/// What to run when a recording is missing or a pointer.
const FIX: &str = "run `git lfs install && git lfs pull` in the repository (Kessel's recordings are stored in Git LFS)";

/// The recordings `dir/SOURCES.tsv` lists, in its order, each checked; an error names the file
/// and the fix.
pub fn check(dir: &Path) -> Result<Vec<PathBuf>, String> {
    let sources = dir.join("SOURCES.tsv");
    let table = std::fs::read_to_string(&sources)
        .map_err(|e| format!("{}: {e}; {FIX}", sources.display()))?;
    let mut files = Vec::new();
    for (line, row) in table.lines().enumerate().skip(1) {
        let cols: Vec<&str> = row.split('\t').collect();
        let (Some(name), Some(bytes), Some(sha256)) = (cols.first(), cols.get(3), cols.get(4))
        else {
            return Err(format!(
                "{}:{}: too few columns",
                sources.display(),
                line + 1
            ));
        };
        let bytes: u64 = bytes.parse().map_err(|_| {
            format!(
                "{}:{}: size {bytes:?} is no number",
                sources.display(),
                line + 1
            )
        })?;
        let path = dir.join(name);
        check_file(&path, bytes, sha256)?;
        files.push(path);
    }
    if files.is_empty() {
        return Err(format!("{} lists no recordings", sources.display()));
    }
    Ok(files)
}

fn check_file(path: &Path, bytes: u64, sha256: &str) -> Result<(), String> {
    let data = std::fs::read(path)
        .map_err(|e| format!("missing recording {}: {e}; {FIX}", path.display()))?;
    if data.starts_with(LFS_POINTER) {
        return Err(format!(
            "{} is a Git LFS pointer, not the recording; {FIX}",
            path.display()
        ));
    }
    let header = match path.extension().and_then(|e| e.to_str()) {
        Some("flac") => data.starts_with(b"fLaC"),
        Some("wav") => data.len() >= 12 && &data[..4] == b"RIFF" && &data[8..12] == b"WAVE",
        _ => return Err(format!("{}: neither FLAC nor WAV", path.display())),
    };
    if !header {
        return Err(format!(
            "{} has no valid FLAC or WAV header; {FIX}",
            path.display()
        ));
    }
    if data.len() as u64 != bytes {
        return Err(format!(
            "{} has {} bytes, SOURCES.tsv lists {bytes}; {FIX}",
            path.display(),
            data.len()
        ));
    }
    if sha256.len() != 64 || !sha256.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err(format!(
            "{}: invalid SHA-256 digest in SOURCES.tsv",
            path.display()
        ));
    }
    let actual = sha256_hex(&data);
    if !actual.eq_ignore_ascii_case(sha256) {
        return Err(format!(
            "{}: SHA-256 mismatch (expected {sha256}, got {actual}); {FIX}",
            path.display()
        ));
    }
    Ok(())
}

pub(crate) fn sha256_hex(data: &[u8]) -> String {
    let mut hex = String::with_capacity(64);
    for byte in Sha256::digest(data) {
        write!(hex, "{byte:02x}").expect("writing to a String succeeds");
    }
    hex
}
