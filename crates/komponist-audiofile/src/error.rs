//! The error of every operation in this crate.

use std::fmt;

/// Why an audio file could not be read. The texts are English and technical; the UI maps the
/// variants to its own catalog texts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AudioFileError {
    /// The file could not be opened or read (the OS message).
    Io(String),
    /// Not a format this crate decodes (WAV, FLAC, OGG Vorbis, MP3), or a variant of one it does not.
    Unsupported(String),
    /// The file is damaged or ends in the middle of the data.
    Malformed(String),
    /// The file has no audio frames.
    Empty,
    /// The file is longer than the caller's limit.
    TooLong,
    /// Sample-rate conversion failed (a rate of 0, or the converter refused the ratio).
    Resample(String),
}

impl fmt::Display for AudioFileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            AudioFileError::Io(e) => write!(f, "cannot read the file: {e}"),
            AudioFileError::Unsupported(e) => write!(f, "unsupported audio format: {e}"),
            AudioFileError::Malformed(e) => write!(f, "damaged audio file: {e}"),
            AudioFileError::Empty => f.write_str("the file has no audio"),
            AudioFileError::TooLong => f.write_str("the file is longer than the limit"),
            AudioFileError::Resample(e) => write!(f, "sample-rate conversion failed: {e}"),
        }
    }
}

impl std::error::Error for AudioFileError {}

impl From<std::io::Error> for AudioFileError {
    fn from(e: std::io::Error) -> Self {
        AudioFileError::Io(e.to_string())
    }
}
