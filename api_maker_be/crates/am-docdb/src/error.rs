//! Why a query, an update or a pipeline is refused, in MongoDB's words.

/// A refusal : what MongoDB says for the same input (its code, the name of the code and its text), or what this
/// crate does not run.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Error {
    /// What MongoDB refuses, with its code (`2` BadValue, `9` FailedToParse, `14` TypeMismatch…) and its text.
    #[error("{message}")]
    Refused {
        /// MongoDB's code of the error.
        code: i32,
        /// MongoDB's name of the code (`BadValue`, `Location16608`…).
        code_name: String,
        /// The text MongoDB gives.
        message: String,
    },
    /// What MongoDB runs and this crate does not : a stage, an operator, an option.
    #[error("This {what} needs MongoDB as the store of API Maker : {name}.")]
    Unsupported {
        /// What kind of thing : `stage`, `query operator`, `expression`, `update operator`…
        what: &'static str,
        /// Its name, as it was written (`$graphLookup`).
        name: String,
    },
}

impl Error {
    /// A refusal with a code and the name MongoDB gives that code.
    #[must_use]
    pub fn refused(code: i32, code_name: &str, message: impl Into<String>) -> Self {
        Self::Refused { code, code_name: code_name.to_owned(), message: message.into() }
    }

    /// `BadValue` (2).
    #[must_use]
    pub fn bad_value(message: impl Into<String>) -> Self {
        Self::refused(2, "BadValue", message)
    }

    /// `FailedToParse` (9).
    #[must_use]
    pub fn failed_to_parse(message: impl Into<String>) -> Self {
        Self::refused(9, "FailedToParse", message)
    }

    /// `TypeMismatch` (14).
    #[must_use]
    pub fn type_mismatch(message: impl Into<String>) -> Self {
        Self::refused(14, "TypeMismatch", message)
    }

    /// `PathNotViable` (28).
    #[must_use]
    pub fn path_not_viable(message: impl Into<String>) -> Self {
        Self::refused(28, "PathNotViable", message)
    }

    /// `ConflictingUpdateOperators` (40).
    #[must_use]
    pub fn conflicting_update(message: impl Into<String>) -> Self {
        Self::refused(40, "ConflictingUpdateOperators", message)
    }

    /// `ImmutableField` (66).
    #[must_use]
    pub fn immutable_field(message: impl Into<String>) -> Self {
        Self::refused(66, "ImmutableField", message)
    }

    /// `InvalidOptions` (72).
    #[must_use]
    pub fn invalid_options(message: impl Into<String>) -> Self {
        Self::refused(72, "InvalidOptions", message)
    }

    /// `ConversionFailure` (241).
    #[must_use]
    pub fn conversion_failure(message: impl Into<String>) -> Self {
        Self::refused(241, "ConversionFailure", message)
    }

    /// A refusal MongoDB numbers by the place of its source which says it (`Location16608`).
    #[must_use]
    pub fn location(code: i32, message: impl Into<String>) -> Self {
        Self::Refused { code, code_name: format!("Location{code}"), message: message.into() }
    }

    /// What this crate does not run.
    #[must_use]
    pub fn unsupported(what: &'static str, name: impl Into<String>) -> Self {
        Self::Unsupported { what, name: name.into() }
    }

    /// MongoDB's code of the error ; `None` for what this crate does not run.
    #[must_use]
    pub fn code(&self) -> Option<i32> {
        match self {
            Self::Refused { code, .. } => Some(*code),
            Self::Unsupported { .. } => None,
        }
    }
}

#[cfg(test)]
#[allow(clippy::needless_pass_by_value, clippy::redundant_clone)]
mod tests {
    use super::*;

    #[test]
    fn an_error_says_mongodb_s_code_and_text() {
        let error = Error::location(16608, "can't $divide by zero");
        assert_eq!(error.code(), Some(16608));
        assert_eq!(error.to_string(), "can't $divide by zero");
        assert!(matches!(&error, Error::Refused { code_name, .. } if code_name == "Location16608"));
        assert_eq!(Error::bad_value("x").code(), Some(2));
        assert_eq!(Error::failed_to_parse("x").code(), Some(9));
        assert_eq!(Error::type_mismatch("x").code(), Some(14));
        assert_eq!(Error::path_not_viable("x").code(), Some(28));
        assert_eq!(Error::conflicting_update("x").code(), Some(40));
        assert_eq!(Error::immutable_field("x").code(), Some(66));
        assert_eq!(Error::invalid_options("x").code(), Some(72));
        assert_eq!(Error::conversion_failure("x").code(), Some(241));
    }

    #[test]
    fn what_is_not_run_says_what_and_its_name() {
        let error = Error::unsupported("stage", "$graphLookup");
        assert_eq!(error.code(), None);
        assert_eq!(error.to_string(), "This stage needs MongoDB as the store of API Maker : $graphLookup.");
    }
}
