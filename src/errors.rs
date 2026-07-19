//! Simple error types for `Gibraltar-Rails`
//!
//! This module provides a minimal, hardcoded error handling system focused on
//! developer experience during POC development. Follows the "fail fast, fail clearly"
//! principle with descriptive error messages and simple recovery logic.

use std::path::PathBuf;
use thiserror::Error;

/// `Gibraltar-Rails` result type alias
pub type Result<T> = std::result::Result<T, GibraltarRailsError>;

/// Core `Gibraltar-Rails` error types - hardcoded and minimal
#[derive(Debug, Error)]
pub enum GibraltarRailsError {
    /// File system operation failures
    #[error("File operation failed: {path} - {source}")]
    FileOperation {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },

    /// Pattern detection failures (non-critical)
    #[error("Pattern detection failed: {pattern_name} - {message}")]
    PatternDetection {
        pattern_name: String,
        message: String,
    },

    /// Resource limit violations
    #[error("Resource limit exceeded: {resource} ({current}/{limit})")]
    ResourceLimit {
        resource: String,
        current: usize,
        limit: usize,
    },

    /// Invalid project path validation
    #[error("Invalid project path: {path} - {reason}")]
    InvalidProjectPath {
        path: PathBuf,
        reason: String,
    },

    /// Warning file operation failures
    #[error("Warning file operation failed: {operation} - {source}")]
    WarningFile {
        operation: String,
        #[source]
        source: Box<dyn std::error::Error + Send + Sync>,
    },

    /// Session monitoring failures
    #[error("Session monitoring failed: {session_id} - {message}")]
    SessionMonitoring {
        session_id: String,
        message: String,
    },

    /// File system monitoring errors
    #[error("File monitoring error: {0}")]
    Monitoring(String),

    /// File handling errors
    #[error("File handling error: {0}")]
    FileHandling(String),

    /// Async I/O operation errors
    #[error("Async I/O error: {0}")]
    AsyncIo(String),

    /// Platform-specific errors
    #[error("Platform error: {0}")]
    Platform(String),

    /// Configuration errors
    #[error("Configuration error: {0}")]
    Configuration(String),

    /// Streaming operation errors
    #[error("Streaming error: {0}")]
    Streaming(String),
}

/// CLI-specific error types for argument validation and command execution
#[derive(Debug, Error)]
pub enum CliError {
    /// Invalid command line arguments
    #[error("Invalid argument '{arg}': {reason}")]
    InvalidArgument {
        arg: String,
        reason: String,
    },

    /// Invalid project path
    #[error("Invalid project path '{path}': {reason}")]
    InvalidProjectPath {
        path: PathBuf,
        reason: String,
    },

    /// Invalid configuration path
    #[error("Invalid config path '{path}': {reason}")]
    InvalidConfigPath {
        path: PathBuf,
        reason: String,
    },

    /// Configuration validation error
    #[error("Configuration validation failed: {message}")]
    ConfigValidation {
        message: String,
    },

    /// Command execution error
    #[error("Command execution failed: {command} - {reason}")]
    CommandExecution {
        command: String,
        reason: String,
    },

    /// Hook integration error
    #[error("Hook integration failed: {hook_type} - {reason}")]
    HookIntegration {
        hook_type: String,
        reason: String,
    },

    /// Pattern testing error
    #[error("Pattern testing failed: {pattern} - {reason}")]
    PatternTesting {
        pattern: String,
        reason: String,
    },

    /// Service management error
    #[error("Service management failed: {operation} - {reason}")]
    ServiceManagement {
        operation: String,
        reason: String,
    },
}

/// Error severity for recovery decisions
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ErrorSeverity {
    /// Continue monitoring, log warning
    Warning,
    /// Stop current operation, continue session
    Recoverable,
    /// Stop session monitoring, requires restart
    Fatal,
}

impl GibraltarRailsError {
    /// Determine error severity for recovery decisions
    pub fn severity(&self) -> ErrorSeverity {
        match self {
            Self::FileOperation { source, .. } => match source.kind() {
                std::io::ErrorKind::NotFound => ErrorSeverity::Warning,
                std::io::ErrorKind::PermissionDenied => ErrorSeverity::Fatal,
                _ => ErrorSeverity::Recoverable,
            },
            Self::PatternDetection { .. } => ErrorSeverity::Warning,
            Self::ResourceLimit { .. } => ErrorSeverity::Recoverable,
            Self::InvalidProjectPath { .. } => ErrorSeverity::Fatal,
            Self::WarningFile { .. } => ErrorSeverity::Recoverable,
            Self::SessionMonitoring { .. } => ErrorSeverity::Recoverable,
            Self::Monitoring(_) => ErrorSeverity::Recoverable,
            Self::FileHandling(_) => ErrorSeverity::Recoverable,
            Self::AsyncIo(_) => ErrorSeverity::Recoverable,
            Self::Platform(_) => ErrorSeverity::Fatal,
            Self::Configuration(_) => ErrorSeverity::Fatal,
            Self::Streaming(_) => ErrorSeverity::Recoverable,
        }
    }

    /// Should monitoring continue after this error?
    pub fn should_continue(&self) -> bool {
        matches!(self.severity(), ErrorSeverity::Warning | ErrorSeverity::Recoverable)
    }

    /// Get user-actionable message
    pub fn user_message(&self) -> String {
        match self {
            Self::FileOperation { path, .. } => {
                format!("Cannot access file: {}", path.display())
            }
            Self::PatternDetection { pattern_name, .. } => {
                format!("Pattern detection temporarily unavailable: {}", pattern_name)
            }
            Self::ResourceLimit { resource, limit, .. } => {
                format!("Resource limit reached: {} (limit: {})", resource, limit)
            }
            Self::InvalidProjectPath { path, reason } => {
                format!("Invalid project path {}: {}", path.display(), reason)
            }
            Self::WarningFile { operation, .. } => {
                format!("Warning system temporarily unavailable: {}", operation)
            }
            Self::SessionMonitoring { session_id, .. } => {
                format!("Session monitoring interrupted: {}", session_id)
            }
            Self::Monitoring(msg) => format!("File monitoring issue: {}", msg),
            Self::FileHandling(msg) => format!("File handling issue: {}", msg),
            Self::AsyncIo(msg) => format!("I/O operation issue: {}", msg),
            Self::Platform(msg) => format!("Platform compatibility issue: {}", msg),
            Self::Configuration(msg) => format!("Configuration issue: {}", msg),
            Self::Streaming(msg) => format!("Streaming operation issue: {}", msg),
        }
    }
}

/// Helper macros for common error creation patterns
pub mod macros {
    /// Create file operation error
    #[macro_export]
    macro_rules! file_error {
        ($path:expr, $source:expr) => {
            $crate::errors::GibraltarRailsError::FileOperation {
                path: $path.into(),
                source: $source,
            }
        };
    }

    /// Create resource limit error
    #[macro_export]
    macro_rules! resource_limit {
        ($resource:expr, $current:expr, $limit:expr) => {
            $crate::errors::GibraltarRailsError::ResourceLimit {
                resource: $resource.to_string(),
                current: $current,
                limit: $limit,
            }
        };
    }

    /// Create pattern detection error with context
    #[macro_export]
    macro_rules! pattern_error {
        ($pattern:expr, $msg:expr) => {
            $crate::errors::GibraltarRailsError::PatternDetection {
                pattern_name: $pattern.to_string(),
                message: $msg.to_string(),
            }
        };
    }

    /// Create project path error
    #[macro_export]
    macro_rules! path_error {
        ($path:expr, $reason:expr) => {
            $crate::errors::GibraltarRailsError::InvalidProjectPath {
                path: $path.into(),
                reason: $reason.to_string(),
            }
        };
    }

    
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io;

    #[test]
    fn error_severity_classification() {
        let permission_error = GibraltarRailsError::FileOperation {
            path: "/test".into(),
            source: io::Error::new(io::ErrorKind::PermissionDenied, "denied"),
        };
        assert_eq!(permission_error.severity(), ErrorSeverity::Fatal);
        assert!(!permission_error.should_continue());

        let pattern_error = GibraltarRailsError::PatternDetection {
            pattern_name: "test".to_string(),
            message: "failed".to_string(),
        };
        assert_eq!(pattern_error.severity(), ErrorSeverity::Warning);
        assert!(pattern_error.should_continue());
    }

    #[test]
    fn user_messages_are_actionable() {
        let error = GibraltarRailsError::InvalidProjectPath {
            path: "/invalid".into(),
            reason: "not a directory".to_string(),
        };
        let msg = error.user_message();
        assert!(msg.contains("/invalid"));
        assert!(msg.contains("not a directory"));
    }
}