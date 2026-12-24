//! Error types returned by [`crate`] operations.

use std::path::PathBuf;

/// Result alias for `export2-core` operations.
pub type Result<T> = std::result::Result<T, Error>;

/// Errors produced while inspecting, transforming, or watching assets.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum Error {
    /// Failed to read or write a file on disk.
    #[error("i/o error at {path}: {source}")]
    Io {
        /// Path associated with the failed operation.
        path: PathBuf,
        /// Underlying operating system error.
        #[source]
        source: std::io::Error,
    },

    /// Input format could not be identified or is not supported.
    #[error("unsupported format: {detail}")]
    UnsupportedFormat {
        /// Description of the unrecognized format or extension.
        detail: String,
    },

    /// Requested conversion between two formats is not supported.
    #[error("cannot convert {from} to {to}")]
    UnsupportedConversion {
        /// Source format name.
        from: String,
        /// Target format name.
        to: String,
    },

    /// A color string could not be parsed.
    #[error("invalid color `{input}`: {reason}")]
    InvalidColor {
        /// Raw input string.
        input: String,
        /// Explanation of why parsing failed.
        reason: String,
    },

    /// A recipe file or rule definition is invalid.
    #[error("invalid recipe: {detail}")]
    InvalidRecipe {
        /// Validation or parse failure reason.
        detail: String,
    },

    /// A glob pattern could not be compiled.
    #[error("invalid glob pattern `{pattern}`: {source}")]
    InvalidGlob {
        /// Raw glob pattern string.
        pattern: String,
        /// Underlying glob compilation error.
        #[source]
        source: globset::Error,
    },

    /// Decoding or encoding a media asset failed.
    #[error("{format} processing failed: {detail}")]
    Codec {
        /// Format identifier (e.g. `"png"`, `"svg"`, `"glb"`).
        format: &'static str,
        /// Failure details.
        detail: String,
    },

    /// File watcher setup or runtime failure.
    #[error("watch error: {detail}")]
    Watch {
        /// Failure details.
        detail: String,
    },
}

impl Error {
    pub(crate) fn io(path: impl Into<PathBuf>, source: std::io::Error) -> Self {
        Self::Io {
            path: path.into(),
            source,
        }
    }

    pub(crate) fn codec(format: &'static str, detail: impl Into<String>) -> Self {
        Self::Codec {
            format,
            detail: detail.into(),
        }
    }
}

const _: () = {
    const fn assert_error_traits<T: std::error::Error + Send + Sync + 'static>() {}
    assert_error_traits::<Error>();
};
