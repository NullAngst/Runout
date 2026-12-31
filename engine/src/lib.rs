//! Runout engine: everything that touches audio. Shared by the desktop app and
//! the `runout` command-line tool.

pub mod album_match;
pub mod analysis;
pub mod audio;
pub mod batch;
pub mod auto;
pub mod chain;
pub mod channel_balance;
pub mod checksums;
pub mod cuts;
pub mod dsp;
pub mod export;
pub mod export_names;
pub mod flac_write;
pub mod groove_noise;
pub mod import_tags;
pub mod info_file;
pub mod level;
pub mod low_end;
pub mod media;
pub mod mono_record;
pub mod ops;
pub mod presets;
pub mod project;
pub mod render;
pub mod rotation;
pub mod selftest;
pub mod tiles;
pub mod tune;
pub mod verify;

#[derive(Debug, Clone)]
pub enum Error {
    Io(String),
    Decode(String),
    Encode(String),
    Project(String),
    /// An exported file failed its read-back check.
    Verify(String),
    Cancelled,
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::Io(s) => write!(f, "file error: {s}"),
            Error::Decode(s) => write!(f, "could not read audio: {s}"),
            Error::Encode(s) => write!(f, "could not write: {s}"),
            Error::Project(s) => write!(f, "{s}"),
            Error::Verify(s) => write!(f, "export check failed: {s}"),
            Error::Cancelled => write!(f, "cancelled"),
        }
    }
}

impl std::error::Error for Error {}

pub type Result<T> = std::result::Result<T, Error>;
