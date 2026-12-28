//! The crate's error type, its result alias and the crate-private helpers that build it.
//!
//! Pipeline functions return [`Result`], whose [`Error`] is a `thiserror` enum. Render
//! features and host hooks are other crates' code with their own failure modes, so the
//! [`PipelineFeature`](crate::PipelineFeature) and [`HostStages`](crate::HostStages)
//! methods return [`BoxResult`]: `?` converts any `std::error::Error + Send + Sync` value
//! (this crate's [`Error`], another crate's error enum or its catch-all error type) into it. The
//! pipeline wraps a failed feature `prepare`, `encode` or `encode_overlay` call and a failed
//! host `overlay` or `overlay_batch` hook in [`Error::Context`], naming the feature or host
//! node. Other failures (such as `begin_presentation_sequence`, `upscale`, `overlay_items`
//! or `begin_overlay`) pass through unnamed as [`Error::External`].

use std::{error::Error as StdError, fmt};

/// A boxed error from code outside this crate: a render feature, a host hook or a
/// dependency such as `engine-render-wgpu`.
pub type BoxError = Box<dyn StdError + Send + Sync + 'static>;

/// The result of this crate's functions.
pub type Result<T, E = Error> = std::result::Result<T, E>;

/// The result of [`PipelineFeature`](crate::PipelineFeature) and
/// [`HostStages`](crate::HostStages) methods.
pub type BoxResult<T> = std::result::Result<T, BoxError>;

/// An error from the render pipeline.
///
/// `Display` prints the outermost message. The alternate form (`{:#}`) of a
/// [`Context`](Error::Context) or [`External`](Error::External) error appends the source
/// chain separated by `": "`; the other variants have no source.
#[non_exhaustive]
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// An input or the pipeline's state failed a precondition (a size, count, name,
    /// stage or configuration out of range).
    #[error("{0}")]
    Invalid(String),
    /// A value or resource the operation needs is absent (not prepared, not rendered
    /// this frame, not registered).
    #[error("{0}")]
    Missing(String),
    /// A size or count computation overflowed.
    #[error("{0} overflow")]
    Overflow(&'static str),
    /// A lock guarding shared pipeline state was poisoned by a panicking thread.
    #[error("{0} lock poisoned")]
    Poisoned(&'static str),
    /// WGSL source failed to parse or validate.
    #[error("invalid WGSL: {0}")]
    Wgsl(String),
    /// A GPU error scope captured a validation error.
    #[error("GPU validation: {0}")]
    Validation(String),
    /// A GPU error scope captured an internal error, such as the driver's shader
    /// compiler rejecting a shader that wgpu accepted.
    #[error("GPU fault: {0}")]
    Fault(String),
    /// Reading a mapped GPU readback buffer failed.
    #[error("reading {what}: {error:?}")]
    Readback {
        /// What was read back, such as "the HDR readback".
        what: &'static str,
        /// The map failure (formatted into the message, not a source).
        error: wgpu::MapRangeError,
    },
    /// A failure with a message describing what was being done.
    #[error(fmt = fmt_context)]
    Context {
        /// What was being done when `source` failed.
        message: String,
        /// The underlying failure.
        source: BoxError,
    },
    /// A failure from a dependency, a render feature or a host hook, passed through
    /// unchanged.
    #[error(transparent)]
    External(ExternalError),
}

impl Error {
    /// Wraps a dependency's error (for example one from `engine-render-wgpu`)
    /// without adding a message.
    pub fn external(error: impl Into<BoxError>) -> Self {
        Self::External(ExternalError(error.into()))
    }
}

/// A source of a replayed error that is not this crate's [`Error`]: its message
/// and the messages below it.
#[derive(Debug)]
struct Replayed {
    message: String,
    source: Option<BoxError>,
}

impl fmt::Display for Replayed {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl StdError for Replayed {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        self.source.as_ref().map(|source| {
            let source: &(dyn StdError + 'static) = source.as_ref();
            source
        })
    }
}

impl Error {
    /// A copy of a remembered failure: the same variant and messages.
    #[doc(hidden)]
    #[must_use]
    pub fn replay(&self) -> Self {
        match self {
            Self::Invalid(m) => Self::Invalid(m.clone()),
            Self::Missing(m) => Self::Missing(m.clone()),
            Self::Overflow(what) => Self::Overflow(what),
            Self::Poisoned(what) => Self::Poisoned(what),
            Self::Wgsl(m) => Self::Wgsl(m.clone()),
            Self::Validation(m) => Self::Validation(m.clone()),
            Self::Fault(m) => Self::Fault(m.clone()),
            Self::Context { message, source } => Self::Context {
                message: message.clone(),
                source: Self::replay_source(source.as_ref()),
            },
            Self::External(inner) => Self::external(Self::replay_source(inner.get_ref())),
            Self::Readback { .. } => Self::Invalid(self.to_string()),
        }
    }

    /// [`Self::replay`] for the source of an error.
    #[doc(hidden)]
    #[must_use]
    pub fn replay_source(source: &(dyn StdError + 'static)) -> BoxError {
        match source.downcast_ref::<Self>() {
            Some(error) => Box::new(error.replay()),
            None => Box::new(Replayed {
                message: source.to_string(),
                source: source.source().map(Self::replay_source),
            }),
        }
    }
}

impl From<BoxError> for Error {
    fn from(error: BoxError) -> Self {
        Self::External(ExternalError(error))
    }
}

/// The error inside [`Error::External`].
///
/// `Display` and `source` forward to the wrapped error. The alternate form (`{:#}`)
/// also appends the wrapped error's source chain separated by `": "`, which a typical
/// error's own `Display` ignores.
#[derive(Debug)]
pub struct ExternalError(BoxError);

impl ExternalError {
    /// Borrows the wrapped error, for example to downcast it.
    pub fn get_ref(&self) -> &(dyn StdError + Send + Sync + 'static) {
        self.0.as_ref()
    }

    /// Returns the wrapped error.
    pub fn into_inner(self) -> BoxError {
        self.0
    }
}

impl fmt::Display for ExternalError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)?;
        if f.alternate() {
            write_chain(self.0.source(), f)?;
        }
        Ok(())
    }
}

impl StdError for ExternalError {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        self.0.source()
    }
}

/// Writes a context layer: the message, then the source chain in the alternate form.
fn fmt_context(message: &str, source: &BoxError, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.write_str(message)?;
    if f.alternate() {
        write_chain(Some(source.as_ref()), f)?;
    }
    Ok(())
}

/// Writes `": {error}"` for `first` and each error in its source chain.
fn write_chain(
    first: Option<&(dyn StdError + 'static)>,
    f: &mut fmt::Formatter<'_>,
) -> fmt::Result {
    let mut next = first;
    while let Some(error) = next {
        write!(f, ": {error}")?;
        next = error.source();
    }
    Ok(())
}

/// Adds a message to a failed `Result` or a `None`.
pub(crate) trait Context<T> {
    /// Wraps the failure in [`Error::Context`] (a `None` becomes [`Error::Missing`]).
    fn context<C: fmt::Display>(self, message: C) -> Result<T>;

    /// Like [`Context::context`], building the message only on failure.
    fn with_context<C: fmt::Display, F: FnOnce() -> C>(self, message: F) -> Result<T>;
}

impl<T, E: Into<BoxError>> Context<T> for std::result::Result<T, E> {
    fn context<C: fmt::Display>(self, message: C) -> Result<T> {
        self.map_err(|source| Error::Context {
            message: message.to_string(),
            source: source.into(),
        })
    }

    fn with_context<C: fmt::Display, F: FnOnce() -> C>(self, message: F) -> Result<T> {
        self.map_err(|source| Error::Context {
            message: message().to_string(),
            source: source.into(),
        })
    }
}

impl<T> Context<T> for Option<T> {
    fn context<C: fmt::Display>(self, message: C) -> Result<T> {
        self.ok_or_else(|| Error::Missing(message.to_string()))
    }

    fn with_context<C: fmt::Display, F: FnOnce() -> C>(self, message: F) -> Result<T> {
        self.ok_or_else(|| Error::Missing(message().to_string()))
    }
}

/// Returns [`Error::Invalid`] with a formatted message, converted into the function's
/// error type.
macro_rules! bail {
    ($($message:tt)+) => {
        return ::core::result::Result::Err(::core::convert::Into::into(
            $crate::error::Error::Invalid(::std::format!($($message)+)),
        ))
    };
}

/// Returns [`Error::Invalid`] with a formatted message unless `condition` holds.
macro_rules! ensure {
    ($condition:expr, $($message:tt)+) => {
        if $condition {
        } else {
            $crate::error::bail!($($message)+);
        }
    };
}

pub(crate) use {bail, ensure};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn alternate_display_prints_the_chain() {
        let inner: Result<()> = Err(Error::Invalid("inner".into()));
        let error = inner.context("middle").context("outer").unwrap_err();
        assert_eq!(error.to_string(), "outer");
        assert_eq!(format!("{error:#}"), "outer: middle: inner");
    }

    /// A std error with a source whose own `Display` ignores the alternate flag.
    #[derive(Debug)]
    struct Outer(Error);

    impl fmt::Display for Outer {
        fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            f.write_str("outer")
        }
    }

    impl StdError for Outer {
        fn source(&self) -> Option<&(dyn StdError + 'static)> {
            Some(&self.0)
        }
    }

    #[test]
    fn alternate_display_of_external_prints_the_inner_chain() {
        let error = Error::external(Outer(Error::Invalid("inner".into())));
        assert_eq!(error.to_string(), "outer");
        assert_eq!(format!("{error:#}"), "outer: inner");
    }

    #[test]
    fn external_forwards_source_without_repeating_itself() {
        let error = Error::external(Outer(Error::Invalid("inner".into())));
        let source = StdError::source(&error).expect("source forwarded");
        assert_eq!(source.to_string(), "inner");
        let wrapped: Result<()> = Err(error);
        let error = wrapped.context("ctx").unwrap_err();
        assert_eq!(format!("{error:#}"), "ctx: outer: inner");
    }

    #[test]
    fn none_becomes_missing() {
        let error = None::<u8>.context("absent").unwrap_err();
        assert!(matches!(error, Error::Missing(ref message) if message == "absent"));
    }

    #[test]
    fn macros_convert_into_the_return_type() {
        fn boxed(fail: bool) -> BoxResult<()> {
            ensure!(!fail, "failed {}", 1);
            Ok(())
        }
        let error = boxed(true).unwrap_err();
        assert_eq!(error.to_string(), "failed 1");
        assert!(error.downcast_ref::<Error>().is_some());
    }
}
#[cfg(test)]
mod replay_tests {
    use super::*;

    #[test]
    fn a_replayed_error_keeps_variant_and_messages() {
        let parse = Error::Wgsl("bad token".into());
        let inner: std::result::Result<(), Error> = Err(parse);
        let error = inner.context("<shader>:1").unwrap_err();
        let copy = error.replay();
        assert!(matches!(copy, Error::Context { .. }));
        assert_eq!(format!("{copy:#}"), format!("{error:#}"));
        assert_eq!(format!("{copy:#}"), "<shader>:1: invalid WGSL: bad token");
    }
}
