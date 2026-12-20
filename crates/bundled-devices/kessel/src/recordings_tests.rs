//! The check of the embedded recordings (`recordings.rs`, run by `build.rs`): the real
//! recordings pass, a Git LFS pointer, a missing file, a wrong header or size fail with the path
//! and the fix.

use std::path::{Path, PathBuf};

use crate::recordings::{check, sha256_hex};

/// The crate's recordings.
fn samples() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("samples")
}

/// A scratch folder with a `SOURCES.tsv` that lists `rows` (name, size) and the files `files`.
fn folder(rows: &[(&str, usize)], files: &[(&str, &[u8])]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let mut table = String::from("file\tsource\tpath\tbytes\tsha256\tlicence\n");
    for (name, bytes) in rows {
        let data = files
            .iter()
            .find(|(file, _)| file == name)
            .map_or(&[][..], |(_, data)| *data);
        let sha256 = sha256_hex(data);
        table.push_str(&format!(
            "{name}\tsource\tpath/{name}\t{bytes}\t{sha256}\tCC0-1.0\n"
        ));
    }
    std::fs::write(dir.path().join("SOURCES.tsv"), table).unwrap();
    for (name, data) in files {
        std::fs::write(dir.path().join(name), data).unwrap();
    }
    dir
}

const POINTER: &[u8] = b"version https://git-lfs.github.com/spec/v1\n\
oid sha256:2a16d804adcb2fa3ed20a12579ca30aa3628a9b876a87476a9259a419cd3fd12\nsize 81270\n";

#[test]
fn the_real_recordings_pass_the_check() {
    let files = check(&samples()).unwrap();
    let table = std::fs::read_to_string(samples().join("SOURCES.tsv")).unwrap();
    assert_eq!(files.len(), table.lines().count() - 1);
    assert!(files.iter().all(|f| f.exists()));
}

#[test]
fn a_real_recording_in_a_scratch_folder_passes() {
    let flac = std::fs::read(samples().join("t14_vl1_rr1.flac")).unwrap();
    let wav = std::fs::read(samples().join("SoloClap_vl1.wav")).unwrap();
    let dir = folder(
        &[
            ("t14_vl1_rr1.flac", flac.len()),
            ("SoloClap_vl1.wav", wav.len()),
        ],
        &[("t14_vl1_rr1.flac", &flac), ("SoloClap_vl1.wav", &wav)],
    );
    assert_eq!(check(dir.path()).unwrap().len(), 2);
}

#[test]
fn a_git_lfs_pointer_fails_with_its_path_and_the_fix() {
    for name in ["t14_vl1_rr1.flac", "SoloClap_vl1.wav"] {
        let dir = folder(&[(name, 81_270)], &[(name, POINTER)]);
        let e = check(dir.path()).unwrap_err();
        assert!(e.contains("Git LFS pointer"), "{e}");
        assert!(e.contains(name), "{e}");
        assert!(e.contains("git lfs pull"), "{e}");
    }
}

#[test]
fn a_missing_recording_fails() {
    let dir = folder(&[("t14_vl1_rr1.flac", 100)], &[]);
    let e = check(dir.path()).unwrap_err();
    assert!(
        e.contains("missing recording") && e.contains("t14_vl1_rr1.flac"),
        "{e}"
    );
    assert!(e.contains("git lfs pull"), "{e}");
}

#[test]
fn a_wrong_header_or_size_fails() {
    let junk = vec![0u8; 64];
    let dir = folder(&[("t14_vl1_rr1.flac", 64)], &[("t14_vl1_rr1.flac", &junk)]);
    let e = check(dir.path()).unwrap_err();
    assert!(e.contains("no valid FLAC or WAV header"), "{e}");
    let mut wav = b"RIFF\0\0\0\0WAVE".to_vec();
    wav.resize(64, 0);
    let dir = folder(&[("SoloClap_vl1.wav", 65)], &[("SoloClap_vl1.wav", &wav)]);
    let e = check(dir.path()).unwrap_err();
    assert!(e.contains("64 bytes, SOURCES.tsv lists 65"), "{e}");
}

#[test]
fn same_size_corruption_fails_the_sha256_check() {
    for name in ["t14_vl1_rr1.flac", "SoloClap_vl1.wav"] {
        let mut data = std::fs::read(samples().join(name)).unwrap();
        let dir = folder(&[(name, data.len())], &[(name, &data)]);
        let last = data.last_mut().unwrap();
        *last ^= 1;
        std::fs::write(dir.path().join(name), &data).unwrap();
        let err = check(dir.path()).unwrap_err();
        assert!(
            err.contains(name) && err.contains("SHA-256 mismatch"),
            "{err}"
        );
    }
}
