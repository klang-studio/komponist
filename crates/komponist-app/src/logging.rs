//! File logging for the app process. Bridge and scan diagnostics use the existing control path.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use log::{Level, LevelFilter, Log, Metadata, Record};

const LIMIT: u64 = 1024 * 1024;
const MAX_LEVEL: LevelFilter = LevelFilter::Info;

pub(super) fn init(cache: &Path) {
    let file = match RotatingFile::open(cache, LIMIT) {
        Ok(file) => Some(file),
        Err(error) => {
            let _ = writeln!(
                io::stderr().lock(),
                "komponist: could not open log in {}: {error}",
                cache.display()
            );
            None
        }
    };
    let logger = Logger {
        file,
        reported_write_failure: AtomicBool::new(false),
    };
    if log::set_boxed_logger(Box::new(logger)).is_ok() {
        log::set_max_level(MAX_LEVEL);
    }
}

struct Logger {
    file: Option<RotatingFile>,
    reported_write_failure: AtomicBool,
}

impl Log for Logger {
    fn enabled(&self, metadata: &Metadata<'_>) -> bool {
        let target = metadata.target();
        metadata.level() <= MAX_LEVEL && (target == "komponist" || target.starts_with("komponist_"))
    }

    fn log(&self, record: &Record<'_>) {
        if !self.enabled(record.metadata()) {
            return;
        }
        let millis = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis();
        let line = format!(
            "{millis} {} {} {}: {}\n",
            std::process::id(),
            record.level(),
            record.target(),
            record.args()
        );
        if let Some(file) = &self.file
            && let Err(error) = file.write(&line)
            && !self.reported_write_failure.swap(true, Ordering::Relaxed)
        {
            let _ = writeln!(
                io::stderr().lock(),
                "komponist: could not write log: {error}"
            );
        }
        if self.file.is_none() || record.level() <= Level::Warn {
            let _ = io::stderr().lock().write_all(line.as_bytes());
        }
    }

    fn flush(&self) {}
}

struct RotatingFile {
    dir: PathBuf,
    limit: u64,
}

impl RotatingFile {
    fn open(dir: &Path, limit: u64) -> io::Result<Self> {
        fs::create_dir_all(dir)?;
        let log = Self {
            dir: dir.to_owned(),
            limit,
        };
        let _lock = log.lock()?;
        log.open_current()?;
        Ok(log)
    }

    fn lock(&self) -> io::Result<File> {
        // A separate file stays in place when the active log is renamed. Each write gets its
        // own handle and releases the lock on drop, including on errors.
        let lock = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(self.dir.join("komponist.log.lock"))?;
        lock.lock()?;
        Ok(lock)
    }

    fn open_current(&self) -> io::Result<File> {
        OpenOptions::new()
            .append(true)
            .create(true)
            .open(self.dir.join("komponist.log"))
    }

    fn write(&self, line: &str) -> io::Result<()> {
        let _lock = self.lock()?;
        let mut current = self.open_current()?;
        // Keep an exceptionally long plugin message within the per-file limit and keep UTF-8
        // intact. The reserved byte ensures the next record still starts on its own line.
        let max_content = usize::try_from(self.limit - 1).unwrap_or(usize::MAX);
        let content = line.strip_suffix('\n').unwrap_or(line);
        let content = &content[..content.floor_char_boundary(max_content)];
        let record_size = content.len() as u64 + 1;
        if current.metadata()?.len().saturating_add(record_size) > self.limit {
            drop(current);
            fs::rename(
                self.dir.join("komponist.log"),
                self.dir.join("komponist.log.1"),
            )?;
            current = self.open_current()?;
        }
        current.write_all(content.as_bytes())?;
        current.write_all(b"\n")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rotates_at_the_size_limit_and_replaces_the_archive() {
        let dir = tempfile::tempdir().unwrap();
        let log = RotatingFile::open(dir.path(), 10).unwrap();
        log.write("first\n").unwrap();
        log.write("two\n").unwrap();
        assert!(!dir.path().join("komponist.log.1").exists());
        log.write("third\n").unwrap();
        let read = |name| fs::read_to_string(dir.path().join(name)).unwrap();
        assert_eq!(read("komponist.log"), "third\n");
        assert_eq!(read("komponist.log.1"), "first\ntwo\n");
        log.write("äöüßé\n").unwrap();
        assert_eq!(read("komponist.log"), "äöüß\n");
        assert_eq!(read("komponist.log.1"), "third\n");
    }

    #[test]
    fn independent_writers_append_complete_records() {
        let dir = tempfile::tempdir().unwrap();
        let left = RotatingFile::open(dir.path(), LIMIT).unwrap();
        let right = RotatingFile::open(dir.path(), LIMIT).unwrap();
        std::thread::scope(|scope| {
            scope.spawn(move || {
                for i in 0..20 {
                    left.write(&format!("left {i}\n")).unwrap();
                }
            });
            for i in 0..20 {
                right.write(&format!("right {i}\n")).unwrap();
            }
        });
        let text = fs::read_to_string(dir.path().join("komponist.log")).unwrap();
        assert_eq!(text.lines().count(), 40);
        for i in 0..20 {
            for side in ["left", "right"] {
                assert!(text.lines().any(|line| line == format!("{side} {i}")));
            }
        }
    }

    #[test]
    fn opening_a_file_as_the_log_directory_fails() {
        let file = tempfile::NamedTempFile::new().unwrap();
        assert!(RotatingFile::open(file.path(), LIMIT).is_err());
    }

    #[test]
    fn info_and_higher_for_komponist_targets_reach_the_sink() {
        let dir = tempfile::tempdir().unwrap();
        let logger = Logger {
            file: Some(RotatingFile::open(dir.path(), LIMIT).unwrap()),
            reported_write_failure: AtomicBool::new(false),
        };
        let metadata = |level, target| Metadata::builder().level(level).target(target).build();
        for level in [Level::Error, Level::Warn, Level::Info] {
            assert!(logger.enabled(&metadata(level, "komponist_app::app")));
        }
        assert!(!logger.enabled(&metadata(Level::Debug, "komponist")));
        assert!(!logger.enabled(&metadata(Level::Error, "wgpu")));
        logger.log(
            &Record::builder()
                .level(Level::Info)
                .target("komponist_app::app")
                .args(format_args!("plugin diagnostic"))
                .build(),
        );
        let line = fs::read_to_string(dir.path().join("komponist.log")).unwrap();
        assert!(line.ends_with(" INFO komponist_app::app: plugin diagnostic\n"));
    }
}
