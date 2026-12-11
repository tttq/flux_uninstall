//! Error types shared across the workspace.

use std::fmt;

/// Errors produced by the platform backends.
#[derive(Debug, thiserror::Error)]
pub enum FluxError {
    /// A registry key or value could not be read (Windows).
    #[error("registry error: {0}")]
    Registry(String),

    /// A file system operation failed.
    #[error("filesystem error at {path}: {source}")]
    Io {
        path: String,
        #[source]
        source: std::io::Error,
    },

    /// A generic I/O failure not tied to a specific path.
    #[error("io error: {0}")]
    PlainIo(#[from] std::io::Error),

    /// The requested capability is not implemented on this platform.
    #[error("not supported on this platform: {0}")]
    Unsupported(&'static str),

    /// The feature requires a Pro licence and none is active.
    #[error("feature '{0}' requires a Pro licence")]
    FeatureLocked(&'static str),

    /// The operation was cancelled by the user.
    #[error("operation cancelled")]
    Cancelled,

    /// Anything else.
    #[error("{0}")]
    Other(String),
}

impl FluxError {
    /// Build an [`FluxError::Io`] for `path`.
    pub fn io(path: impl Into<String>, source: std::io::Error) -> Self {
        FluxError::Io {
            path: path.into(),
            source,
        }
    }

    /// Build an [`FluxError::Other`].
    pub fn other(msg: impl Into<String>) -> Self {
        FluxError::Other(msg.into())
    }
}

/// Convenience result alias.
pub type Result<T> = std::result::Result<T, FluxError>;

/// A removable artifact discovered by a scanner.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TraceLocation {
    /// Registry hive / root path, or filesystem root that was searched.
    pub root: String,
    /// The exact key or path of the artifact.
    pub path: String,
}

impl fmt::Display for TraceLocation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.path)
    }
}
