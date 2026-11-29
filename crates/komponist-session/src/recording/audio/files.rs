//! Recording folders and conservative migration of finalized takes. Originals survive every
//! failed copy/save; callers unlink them only after updating the document and its history.

use std::collections::BTreeMap;
use std::fs::{self, OpenOptions};
use std::io;
use std::path::{Path, PathBuf};

pub(super) fn directory(root: &Path, name: &str, date: &str) -> io::Result<PathBuf> {
    fs::create_dir_all(root)?;
    let name: String = name
        .chars()
        .filter(|c| c.is_alphanumeric() || matches!(c, ' ' | '-' | '_'))
        .take(64)
        .collect();
    let name = if name.trim().is_empty() {
        "komponist"
    } else {
        name.trim()
    };
    let date = if !date.is_empty()
        && date
            .bytes()
            .all(|byte| byte.is_ascii_digit() || byte == b'-')
    {
        date
    } else {
        "recording"
    };
    for index in 0..10_000 {
        let suffix = if index == 0 {
            String::new()
        } else {
            format!("-{index}")
        };
        let path = root.join(format!("{name}-{date}{suffix}"));
        match fs::create_dir(&path) {
            Ok(()) => return Ok(path),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error),
        }
    }
    Err(io::Error::new(
        io::ErrorKind::AlreadyExists,
        "recording folder names exhausted",
    ))
}

/// Creates Takes in an existing project directory. Save must never create the project folder.
fn ensure_takes_folder(target: &Path) -> io::Result<()> {
    match fs::create_dir(target) {
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists && target.is_dir() => Ok(()),
        result => result,
    }
}

/// Copies only explicitly owned finalized takes, never overwriting another recording. A failed
/// transaction deletes its own new copies and leaves all source paths usable.
pub(super) fn stage(paths: &[PathBuf], target: &Path) -> io::Result<BTreeMap<PathBuf, PathBuf>> {
    ensure_takes_folder(target)?;
    let mut copies = BTreeMap::new();
    let result = (|| {
        for source in paths {
            if source.parent() == Some(target) || copies.contains_key(source) {
                continue;
            }
            let stem = source.file_stem().unwrap_or_default().to_string_lossy();
            let extension = source.extension().unwrap_or_default().to_string_lossy();
            let mut placed = false;
            for index in 0..10_000 {
                let suffix = if index == 0 {
                    String::new()
                } else {
                    format!("-{index}")
                };
                let name = if extension.is_empty() {
                    format!("{stem}{suffix}")
                } else {
                    format!("{stem}{suffix}.{extension}")
                };
                let destination = target.join(name);
                let mut output = match OpenOptions::new()
                    .create_new(true)
                    .write(true)
                    .open(&destination)
                {
                    Ok(output) => output,
                    Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
                    Err(error) => return Err(error),
                };
                copies.insert(source.clone(), destination);
                let mut input = fs::File::open(source)?;
                io::copy(&mut input, &mut output)?;
                output.sync_all()?;
                placed = true;
                break;
            }
            if !placed {
                return Err(io::Error::new(
                    io::ErrorKind::AlreadyExists,
                    "recording file names exhausted",
                ));
            }
        }
        Ok(())
    })();
    if let Err(error) = result {
        for path in copies.values() {
            let _ = fs::remove_file(path);
        }
        return Err(error);
    }
    Ok(copies)
}

/// [`stage`], then flushes the entries of `target`: the caller deletes the originals once the
/// project is saved, and a power loss must not keep that deletion and lose the new entries (#281).
/// If the flush fails, the copies go again and the error comes back; the originals stay linked.
pub(super) fn stage_durably(
    paths: &[PathBuf],
    target: &Path,
) -> io::Result<BTreeMap<PathBuf, PathBuf>> {
    let copies = stage(paths, target)?;
    if let Err(error) = crate::project_io::sync_directory(target) {
        for path in copies.values() {
            let _ = fs::remove_file(path);
        }
        return Err(error);
    }
    Ok(copies)
}

/// Hidden folders in `Takes` that hold copies a staging worker made but nobody accepted yet.
const STAGING_PREFIX: &str = ".komponist-staging-";

/// The lock file next to a staging folder: `<folder>.lock`.
const LOCK_SUFFIX: &str = ".lock";

/// A private staging folder in `Takes` (#221) and the lock that marks it as in use: the worker
/// that owns it holds the lock file next to it until the folder is gone, so
/// [`reclaim_abandoned`] (also of another komponist instance with the same `Takes`) never deletes
/// it while it is in use (#281). Dropping it deletes the folder, then the lock file.
pub(super) struct PrivateFolder {
    path: PathBuf,
    lock_path: PathBuf,
    /// Held while this value lives; closing it releases the lock.
    _lock: fs::File,
}

impl PrivateFolder {
    /// A new private folder in `target`. The lock file is created and locked before the folder
    /// exists, so whoever finds the folder finds its lock held.
    fn create(target: &Path) -> io::Result<PrivateFolder> {
        for _ in 0..100 {
            let (lock, lock_path) = tempfile::Builder::new()
                .prefix(STAGING_PREFIX)
                .suffix(LOCK_SUFFIX)
                .tempfile_in(target)?
                .keep()
                .map_err(|error| error.error)?;
            let locked = lock.try_lock();
            let path = lock_path.with_file_name(
                lock_path
                    .file_name()
                    .and_then(|name| name.to_str())
                    .and_then(|name| name.strip_suffix(LOCK_SUFFIX))
                    .unwrap_or_default(),
            );
            let created = locked
                .map_err(io::Error::from)
                .and_then(|()| fs::create_dir(&path));
            match created {
                Ok(()) => {
                    return Ok(PrivateFolder {
                        path,
                        lock_path,
                        _lock: lock,
                    });
                }
                Err(error) => {
                    drop(lock);
                    let _ = fs::remove_file(&lock_path);
                    // A folder of that name without the lock: a leftover, try another name.
                    if error.kind() != io::ErrorKind::AlreadyExists {
                        return Err(error);
                    }
                }
            }
        }
        Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            "staging folder names exhausted",
        ))
    }

    /// The folder.
    pub(super) fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for PrivateFolder {
    fn drop(&mut self) {
        let removed = match fs::remove_dir_all(&self.path) {
            Ok(()) => true,
            Err(error) => error.kind() == io::ErrorKind::NotFound,
        };
        // A folder that could not be deleted stays locked until the handle closes, then it is
        // abandoned like one of an app that ended; without its lock file it would be as well.
        if removed {
            let _ = fs::remove_file(&self.lock_path);
        }
    }
}

/// Copies of finished takes in a private folder inside `target` (`Takes`), so nothing sees them
/// under a final name before the app accepts them (#221): `(private folder, source → copy)`.
/// [`publish`] gives them their final names. On an error the private folder is gone.
pub(super) fn stage_private(
    paths: &[PathBuf],
    target: &Path,
) -> io::Result<(PrivateFolder, BTreeMap<PathBuf, PathBuf>)> {
    ensure_takes_folder(target)?;
    let private = PrivateFolder::create(target)?;
    let copies = stage(paths, private.path())?;
    Ok((private, copies))
}

/// Gives privately staged copies final names in `target` (`source → final path`), never
/// replacing a file there: a hard link, or, where links are not supported, a rename that refuses
/// to replace (a metadata operation, never a copy: this runs on the UI thread, #281). A linked
/// copy keeps its private name for the private folder's owner to delete. On an error, the files
/// published so far are removed again.
pub(super) fn publish(
    copies: &BTreeMap<PathBuf, PathBuf>,
    target: &Path,
) -> io::Result<BTreeMap<PathBuf, PathBuf>> {
    publish_with(copies, target, |from, to| fs::hard_link(from, to))
}

/// [`publish`] with the hard link (tests make it fail).
fn publish_with(
    copies: &BTreeMap<PathBuf, PathBuf>,
    target: &Path,
    link: impl Fn(&Path, &Path) -> io::Result<()>,
) -> io::Result<BTreeMap<PathBuf, PathBuf>> {
    let mut published = BTreeMap::new();
    let result = (|| {
        for (source, copy) in copies {
            let stem = source.file_stem().unwrap_or_default().to_string_lossy();
            let extension = source.extension().unwrap_or_default().to_string_lossy();
            let mut placed = None;
            for index in 0..10_000 {
                let suffix = if index == 0 {
                    String::new()
                } else {
                    format!("-{index}")
                };
                let name = if extension.is_empty() {
                    format!("{stem}{suffix}")
                } else {
                    format!("{stem}{suffix}.{extension}")
                };
                let destination = target.join(name);
                // Both fail instead of replacing an existing file: try the next name then.
                let linked = match link(copy, &destination) {
                    Err(error) if error.kind() != io::ErrorKind::AlreadyExists => {
                        crate::project_io::rename_no_replace(copy, &destination)
                    }
                    linked => linked,
                };
                match linked {
                    Ok(()) => {}
                    Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
                    Err(error) => return Err(error),
                }
                placed = Some(destination);
                break;
            }
            let destination = placed.ok_or_else(|| {
                io::Error::new(
                    io::ErrorKind::AlreadyExists,
                    "recording file names exhausted",
                )
            })?;
            published.insert(source.clone(), destination);
        }
        Ok(())
    })();
    if let Err(error) = result {
        for path in published.values() {
            let _ = fs::remove_file(path);
        }
        return Err(error);
    }
    Ok(published)
}

/// Deletes private staging folders that a staging worker left in `target` (`Takes`) when the
/// app ended before it could clean up (#221). A folder whose lock is held belongs to a worker
/// that is still at work, in this or another komponist instance, and stays (#281); so does one
/// whose lock cannot be checked. A folder without a lock file is abandoned.
pub(crate) fn reclaim_abandoned(target: &Path) {
    let Ok(entries) = fs::read_dir(target) else {
        return;
    };
    for entry in entries.flatten() {
        let Some(name) = entry
            .file_name()
            .to_str()
            .filter(|name| name.starts_with(STAGING_PREFIX) && !name.ends_with(LOCK_SUFFIX))
            .map(str::to_owned)
        else {
            continue;
        };
        if !entry.file_type().is_ok_and(|kind| kind.is_dir()) {
            continue;
        }
        let lock_path = target.join(format!("{name}{LOCK_SUFFIX}"));
        let lock = match OpenOptions::new().write(true).open(&lock_path) {
            Ok(lock) => match lock.try_lock() {
                Ok(()) => Some(lock),
                // In use, or it cannot be told: spare it.
                Err(_) => continue,
            },
            Err(error) if error.kind() == io::ErrorKind::NotFound => None,
            Err(_) => continue,
        };
        // The lock stays held (by this process) until the folder and its lock file are gone.
        if fs::remove_dir_all(entry.path()).is_ok() && lock.is_some() {
            let _ = fs::remove_file(&lock_path);
        }
    }
}

/// A link may reach an owned source via a symlink rather than the writer's original spelling.
pub(super) fn canonical_copies(copies: &BTreeMap<PathBuf, PathBuf>) -> BTreeMap<PathBuf, PathBuf> {
    copies
        .iter()
        .filter_map(|(source, copy)| Some((fs::canonicalize(source).ok()?, copy.clone())))
        .collect()
}

/// Saves independent checkpoint assets. The capture worker continues appending to its own
/// files; Esc may delete those files without invalidating an already saved project. Rebuilding
/// the header and copying exactly the flushed prefix avoids saving a concurrently changing
/// RIFF length. Short cycle prefixes receive the same silent tail as finalized takes.
pub(super) fn checkpoint(
    takes: &[crate::recording::writer::RecordedTake],
    target: &Path,
) -> io::Result<Vec<crate::recording::writer::RecordedTake>> {
    ensure_takes_folder(target)?;
    let mut created = Vec::new();
    let result = (|| {
        let mut snapshots = Vec::new();
        for take in takes.iter().filter(|take| take.frames > 0) {
            let mut reader = hound::WavReader::open(&take.path).map_err(io::Error::other)?;
            let spec = reader.spec();
            if spec.channels != take.channels || spec.sample_rate != take.sample_rate {
                return Err(io::Error::other("recording checkpoint format changed"));
            }
            let frames = take.window_frames.unwrap_or(take.frames).max(take.frames);
            let bytes = frames
                .checked_mul(u64::from(spec.channels))
                .and_then(|n| n.checked_mul(u64::from(spec.bits_per_sample.div_ceil(8))))
                .ok_or_else(|| io::Error::other("checkpoint size overflow"))?;
            if bytes > u64::from(u32::MAX) - 128 {
                return Err(io::Error::other("checkpoint exceeds WAV size limit"));
            }
            let stem = take.path.file_stem().unwrap_or_default().to_string_lossy();
            let mut destination = None;
            for index in 0..10_000 {
                let path = target.join(format!("checkpoint-{stem}-{index}.wav"));
                match OpenOptions::new().create_new(true).write(true).open(&path) {
                    Ok(file) => {
                        destination = Some((path, file));
                        break;
                    }
                    Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
                    Err(error) => return Err(error),
                }
            }
            let (path, file) =
                destination.ok_or_else(|| io::Error::other("checkpoint names exhausted"))?;
            created.push(path.clone());
            let mut writer = hound::WavWriter::new(std::io::BufWriter::new(file), spec)
                .map_err(io::Error::other)?;
            let samples = take.frames * u64::from(spec.channels);
            match spec.sample_format {
                hound::SampleFormat::Int => {
                    let mut input = reader.samples::<i32>();
                    for _ in 0..samples {
                        let value = input
                            .next()
                            .ok_or_else(|| io::Error::other("short recording checkpoint"))?
                            .map_err(io::Error::other)?;
                        writer.write_sample(value).map_err(io::Error::other)?;
                    }
                    for _ in samples..frames * u64::from(spec.channels) {
                        writer.write_sample(0_i32).map_err(io::Error::other)?;
                    }
                }
                hound::SampleFormat::Float => {
                    let mut input = reader.samples::<f32>();
                    for _ in 0..samples {
                        let value = input
                            .next()
                            .ok_or_else(|| io::Error::other("short recording checkpoint"))?
                            .map_err(io::Error::other)?;
                        writer.write_sample(value).map_err(io::Error::other)?;
                    }
                    for _ in samples..frames * u64::from(spec.channels) {
                        writer.write_sample(0.0_f32).map_err(io::Error::other)?;
                    }
                }
            }
            writer.finalize().map_err(io::Error::other)?;
            let mut snapshot = take.clone();
            snapshot.path = path;
            snapshot.frames = frames;
            snapshots.push(snapshot);
        }
        Ok(snapshots)
    })();
    if result.is_err() {
        for path in created {
            let _ = fs::remove_file(path);
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    fn scratch() -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "komponist-recording-files-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }
    #[test]
    fn migration_never_overwrites_existing_takes_and_keeps_originals_until_commit() {
        let root = scratch();
        let source = root.join("Take.wav");
        let target = root.join("Takes");
        fs::create_dir_all(&target).unwrap();
        fs::write(&source, b"recording").unwrap();
        fs::write(target.join("Take.wav"), b"previous recording").unwrap();
        let copies = stage(std::slice::from_ref(&source), &target).unwrap();
        assert_eq!(fs::read(&source).unwrap(), b"recording");
        assert_eq!(
            fs::read(target.join("Take.wav")).unwrap(),
            b"previous recording"
        );
        assert_eq!(fs::read(&copies[&source]).unwrap(), b"recording");
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn failed_copy_rolls_back_only_new_files_and_preserves_sources() {
        let root = scratch();
        let source = root.join("Take.wav");
        let target = root.join("Takes");
        fs::write(&source, b"recording").unwrap();
        assert!(stage(&[source.clone(), root.join("missing.wav")], &target).is_err());
        assert!(source.is_file());
        assert_eq!(fs::read_dir(&target).unwrap().count(), 0);
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn private_copies_get_final_names_only_when_published() {
        let root = scratch();
        let source = root.join("Take.wav");
        let target = root.join("Takes");
        fs::create_dir_all(&target).unwrap();
        fs::write(&source, b"recording").unwrap();
        fs::write(target.join("Take.wav"), b"previous recording").unwrap();
        let (private, copies) = stage_private(std::slice::from_ref(&source), &target).unwrap();
        assert!(private.path().starts_with(&target));
        assert!(!target.join("Take-1.wav").exists(), "no final name yet");
        let published = publish(&copies, &target).unwrap();
        assert_eq!(published[&source], target.join("Take-1.wav"));
        // The private name stays for the folder's owner.
        assert!(copies[&source].is_file());
        assert_eq!(fs::read(target.join("Take-1.wav")).unwrap(), b"recording");
        assert_eq!(
            fs::read(target.join("Take.wav")).unwrap(),
            b"previous recording"
        );
        // The owner deletes the folder and its lock; published files stay.
        drop(private);
        assert_eq!(names(&target), ["Take-1.wav", "Take.wav"]);
        fs::remove_dir_all(root).unwrap();
    }

    /// The entries of `folder`, sorted.
    fn names(folder: &Path) -> Vec<String> {
        let mut names: Vec<_> = fs::read_dir(folder)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }

    /// #281: without hard links, publishing renames the private copy without replacing a file
    /// (no copy of the WAV), and a name in use is skipped.
    #[test]
    fn publishing_without_hard_links_renames_and_never_replaces_a_file() {
        let root = scratch();
        let source = root.join("Take.wav");
        let target = root.join("Takes");
        fs::create_dir_all(&target).unwrap();
        fs::write(&source, b"recording").unwrap();
        fs::write(target.join("Take.wav"), b"previous recording").unwrap();
        let (private, copies) = stage_private(std::slice::from_ref(&source), &target).unwrap();
        let no_links = |_: &Path, _: &Path| Err(io::Error::from(io::ErrorKind::Unsupported));
        let published = publish_with(&copies, &target, no_links).unwrap();
        assert_eq!(published[&source], target.join("Take-1.wav"));
        assert_eq!(fs::read(target.join("Take-1.wav")).unwrap(), b"recording");
        assert_eq!(
            fs::read(target.join("Take.wav")).unwrap(),
            b"previous recording"
        );
        assert!(!copies[&source].exists(), "moved, not copied");
        drop(private);
        assert_eq!(names(&target), ["Take-1.wav", "Take.wav"]);
        fs::remove_dir_all(root).unwrap();
    }

    /// The rename behind it refuses to replace a file.
    #[test]
    fn a_no_replace_rename_never_replaces_a_file() {
        let root = scratch();
        let (from, to) = (root.join("copy.wav"), root.join("Take.wav"));
        fs::write(&from, b"recording").unwrap();
        fs::write(&to, b"previous recording").unwrap();
        let error = crate::project_io::rename_no_replace(&from, &to).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::AlreadyExists);
        assert_eq!(fs::read(&to).unwrap(), b"previous recording");
        assert_eq!(fs::read(&from).unwrap(), b"recording");
        crate::project_io::rename_no_replace(&from, &root.join("Take-1.wav")).unwrap();
        assert_eq!(fs::read(root.join("Take-1.wav")).unwrap(), b"recording");
        assert!(!from.exists());
        fs::remove_dir_all(root).unwrap();
    }

    /// #281: reclaiming spares the folder of a worker that is still at work (its lock is held)
    /// and deletes abandoned ones: with a lock nobody holds (the app ended) or without one.
    #[test]
    fn reclaim_spares_the_folder_of_an_active_worker() {
        let root = scratch();
        let target = root.join("Takes");
        fs::create_dir_all(&target).unwrap();
        let active = PrivateFolder::create(&target).unwrap();
        fs::write(active.path().join("Take.wav"), b"in progress").unwrap();
        let ended = target.join(".komponist-staging-ended");
        fs::create_dir_all(&ended).unwrap();
        fs::write(ended.join("Take.wav"), b"abandoned").unwrap();
        fs::write(target.join(".komponist-staging-ended.lock"), b"").unwrap();
        let lockless = target.join(".komponist-staging-crashed");
        fs::create_dir_all(&lockless).unwrap();
        fs::write(target.join("Take.wav"), b"published").unwrap();
        reclaim_abandoned(&target);
        assert_eq!(
            fs::read(active.path().join("Take.wav")).unwrap(),
            b"in progress"
        );
        let active_name = active.path().file_name().unwrap().to_string_lossy();
        let mut expected = vec![
            active_name.to_string(),
            format!("{active_name}{LOCK_SUFFIX}"),
            "Take.wav".to_owned(),
        ];
        expected.sort();
        assert_eq!(names(&target), expected);
        drop(active);
        assert_eq!(names(&target), ["Take.wav"]);
        fs::remove_dir_all(root).unwrap();
    }

    /// #281: the synchronous save path flushes Takes before the originals can go; if that fails,
    /// its copies go again and the sources stay.
    #[test]
    fn a_failed_flush_of_staged_copies_removes_them() {
        let root = scratch();
        let source = root.join("Take.wav");
        let target = root.join("Takes");
        fs::write(&source, b"recording").unwrap();
        crate::project_io::set_directory_sync_failure_for_test(true);
        let result = stage_durably(std::slice::from_ref(&source), &target);
        crate::project_io::set_directory_sync_failure_for_test(false);
        assert!(result.is_err());
        assert!(names(&target).is_empty());
        assert_eq!(fs::read(&source).unwrap(), b"recording");
        let copies = stage_durably(std::slice::from_ref(&source), &target).unwrap();
        assert_eq!(fs::read(&copies[&source]).unwrap(), b"recording");
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn recording_directories_are_unique_and_cannot_escape_the_root() {
        let root = scratch();
        let first = directory(&root, "../../Song/", "2026-11-28").unwrap();
        let second = directory(&root, "../../Song/", "2026-11-28").unwrap();
        let unsafe_date = directory(&root, "Song", "../../other/root").unwrap();
        assert_ne!(first, second);
        assert_eq!(first.parent(), Some(root.as_path()));
        assert_eq!(unsafe_date.parent(), Some(root.as_path()));
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn checkpoint_survives_discard_of_the_live_file_and_pads_a_partial_loop() {
        let root = scratch();
        let path = root.join("live.wav");
        let mut writer = hound::WavWriter::create(
            &path,
            hound::WavSpec {
                channels: 1,
                sample_rate: 48_000,
                bits_per_sample: 24,
                sample_format: hound::SampleFormat::Int,
            },
        )
        .unwrap();
        for _ in 0..64 {
            writer.write_sample(123_i32).unwrap();
        }
        writer.flush().unwrap();
        let take = crate::recording::writer::RecordedTake {
            track: komponist_model::TrackId(1),
            path: path.clone(),
            frames: 64,
            window_frames: Some(128),
            window_end: None,
            sample_rate: 48_000,
            channels: 1,
            start: komponist_model::Tick::ZERO,
            lap: 0,
        };
        let snapshots = checkpoint(&[take], &root.join("Takes")).unwrap();
        writer.finalize().unwrap();
        fs::remove_file(path).unwrap();
        let mut reader = hound::WavReader::open(&snapshots[0].path).unwrap();
        let samples: Vec<_> = reader.samples::<i32>().map(Result::unwrap).collect();
        assert_eq!(samples.len(), 128);
        assert!(samples[..64].iter().all(|sample| *sample == 123));
        assert!(samples[64..].iter().all(|sample| *sample == 0));
        fs::remove_dir_all(root).unwrap();
    }
}
