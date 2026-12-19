//! Helpers for [`codespan_reporting`] diagnostics.

use codespan_reporting::diagnostic::{Diagnostic, Severity};

/// Severity helpers for a [`Diagnostic`].
pub trait DiagnosticExt {
    /// Returns whether the diagnostic is a [`Severity::Bug`] or a [`Severity::Error`].
    fn is_error(&self) -> bool;
    /// Creates an error diagnostic in strict mode and a warning otherwise.
    fn warning_or_error(strict: bool) -> Self;
}

impl<F> DiagnosticExt for Diagnostic<F> {
    fn is_error(&self) -> bool {
        match self.severity {
            Severity::Bug | Severity::Error => true,
            Severity::Warning | Severity::Note | Severity::Help => false,
        }
    }

    fn warning_or_error(strict: bool) -> Self {
        if strict {
            Self::error()
        } else {
            Self::warning()
        }
    }
}
