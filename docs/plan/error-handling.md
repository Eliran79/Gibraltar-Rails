# Gibraltar-Rails v2.0 - Error Handling & Recovery

## Navigation
- **Previous**: [Patterns](patterns.md)
- **Current**: Error Handling
- **Next**: [Resource Management](resource-management.md)
- **Related**: [Architecture](architecture.md) | [Health Monitoring](health-monitoring.md)

---

## Error Handling Philosophy

Gibraltar-Rails implements a **fail-safe, non-intrusive** error handling strategy that prioritizes:

- **Service Continuity**: Errors should not crash the monitoring service
- **User Transparency**: Clear, actionable error messages for developers
- **Graceful Degradation**: Partial functionality is better than complete failure
- **Recovery Automation**: Self-healing when conditions improve
- **Minimal Disruption**: Never interfere with Claude Code operations

## Implementation Status

✅ **Fully Implemented in src/errors.rs:**
- Comprehensive error type enumeration
- Error severity classification system
- User-actionable message generation
- Helper macros for error creation
- Recovery decision logic

## Error Type Hierarchy

### Core Error Types (src/errors.rs)

```rust
#[derive(Debug, Error)]
pub enum Gibraltar-RailsError {
    /// File system operation failures
    FileOperation {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },

    /// Pattern detection failures (non-critical)
    PatternDetection {
        pattern_name: String,
        message: String,
    },

    /// Resource limit violations
    ResourceLimit {
        resource: String,
        current: usize,
        limit: usize,
    },

    /// Invalid project path validation
    InvalidProjectPath {
        path: PathBuf,
        reason: String,
    },

    /// Warning file operation failures
    WarningFile {
        operation: String,
        #[source]
        source: Box<dyn std::error::Error + Send + Sync>,
    },

    /// Session monitoring failures
    SessionMonitoring {
        session_id: String,
        message: String,
    },
}
```

## Error Severity Classification

The system classifies errors into three severity levels to determine appropriate recovery actions:

### Severity Levels (src/errors.rs)

```rust
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ErrorSeverity {
    /// Continue monitoring, log warning
    Warning,
    
    /// Stop current operation, continue session
    Recoverable,
    
    /// Stop session monitoring, requires restart
    Fatal,
}
```

### Severity Determination Logic

```rust
impl Gibraltar-RailsError {
    pub fn severity(&self) -> ErrorSeverity {
        match self {
            // File operations depend on IO error type
            Self::FileOperation { source, .. } => match source.kind() {
                std::io::ErrorKind::NotFound => ErrorSeverity::Warning,
                std::io::ErrorKind::PermissionDenied => ErrorSeverity::Fatal,
                _ => ErrorSeverity::Recoverable,
            },
            
            // Pattern detection never fatal
            Self::PatternDetection { .. } => ErrorSeverity::Warning,
            
            // Resource limits are recoverable
            Self::ResourceLimit { .. } => ErrorSeverity::Recoverable,
            
            // Invalid paths are fatal (can't monitor)
            Self::InvalidProjectPath { .. } => ErrorSeverity::Fatal,
            
            // Warning file issues are recoverable
            Self::WarningFile { .. } => ErrorSeverity::Recoverable,
            
            // Session issues are recoverable
            Self::SessionMonitoring { .. } => ErrorSeverity::Recoverable,
        }
    }
}
```

## Recovery Strategies

### Automatic Recovery

The system implements automatic recovery based on error severity:

1. **Warning Level Errors**
   - Log the error for debugging
   - Continue normal operation
   - Track frequency for health monitoring
   - Example: File not found during initial check

2. **Recoverable Errors**
   - Stop the failing operation
   - Continue monitoring other aspects
   - Retry with exponential backoff if appropriate
   - Example: Temporary file lock, resource limit hit

3. **Fatal Errors**
   - Stop monitoring for affected session
   - Log error details for user
   - Clean up resources
   - Example: Permission denied on critical path

### Health-Based Recovery (src/health.rs)

The health tracking system provides additional recovery logic:

```rust
pub struct HealthTracker {
    current_state: HealthState,
    consecutive_errors: u32,
    last_error_time: Option<Instant>,
    error_count_last_minute: u32,
}

impl HealthTracker {
    pub fn record_error(&mut self, error: &Gibraltar-RailsError) -> bool {
        // Track error patterns
        if error.severity() != ErrorSeverity::Warning {
            self.consecutive_errors += 1;
        }
        
        // Update health state
        self.update_health_state();
        
        // Return whether to continue
        !matches!(self.current_state, HealthState::Stopped)
    }
    
    pub fn record_success(&mut self) {
        // Reset error counters on success
        self.consecutive_errors = 0;
        
        // Improve health state
        if matches!(self.current_state, HealthState::Degraded { .. }) {
            self.current_state = HealthState::Healthy;
        }
    }
}
```

## User-Actionable Messages

All errors provide clear, actionable messages for users:

```rust
impl Gibraltar-RailsError {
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
        }
    }
}
```

## Error Creation Helpers

The system provides convenient macros for consistent error creation:

```rust
// Create file operation error
macro_rules! file_error {
    ($path:expr, $source:expr) => {
        Gibraltar-RailsError::FileOperation {
            path: $path.into(),
            source: $source,
        }
    };
}

// Create resource limit error
macro_rules! resource_limit {
    ($resource:expr, $current:expr, $limit:expr) => {
        Gibraltar-RailsError::ResourceLimit {
            resource: $resource.to_string(),
            current: $current,
            limit: $limit,
        }
    };
}

// Create pattern detection error
macro_rules! pattern_error {
    ($pattern:expr, $msg:expr) => {
        Gibraltar-RailsError::PatternDetection {
            pattern_name: $pattern.to_string(),
            message: $msg.to_string(),
        }
    };
}

// Create project path error
macro_rules! path_error {
    ($path:expr, $reason:expr) => {
        Gibraltar-RailsError::InvalidProjectPath {
            path: $path.into(),
            reason: $reason.to_string(),
        }
    };
}
```

## Integration with Logging

Error handling is integrated with the logging system for debugging:

```rust
// From src/logging.rs
pub fn log_error_context<E: std::fmt::Display>(error: &E, context: &str) {
    log_error!("{}: {}", context, error);
}

// Usage example
if let Err(e) = check_file_size(&path) {
    log_error_context(&e, "File size validation failed");
    
    // Decide recovery based on severity
    if e.should_continue() {
        log_info!("Continuing despite error");
    } else {
        return Err(e);
    }
}
```

## Error Handling Best Practices

### 1. Early Validation
- Validate inputs at boundaries
- Use guard functions for resource checks
- Fail fast with clear messages

### 2. Contextual Information
- Include relevant paths in file errors
- Add resource values in limit errors
- Provide session IDs for monitoring errors

### 3. Recovery Logic
- Always check `should_continue()` after errors
- Record errors in health tracker
- Implement exponential backoff for retries

### 4. User Communication
- Use `user_message()` for display
- Log technical details separately
- Never expose internal paths or sensitive data

## Testing Error Scenarios

The error handling system includes comprehensive tests:

```rust
#[cfg(test)]
mod tests {
    #[test]
    fn error_severity_classification() {
        let permission_error = Gibraltar-RailsError::FileOperation {
            path: "/test".into(),
            source: io::Error::new(io::ErrorKind::PermissionDenied, "denied"),
        };
        assert_eq!(permission_error.severity(), ErrorSeverity::Fatal);
        assert!(!permission_error.should_continue());

        let pattern_error = Gibraltar-RailsError::PatternDetection {
            pattern_name: "test".to_string(),
            message: "failed".to_string(),
        };
        assert_eq!(pattern_error.severity(), ErrorSeverity::Warning);
        assert!(pattern_error.should_continue());
    }

    #[test]
    fn user_messages_are_actionable() {
        let error = Gibraltar-RailsError::InvalidProjectPath {
            path: "/invalid".into(),
            reason: "not a directory".to_string(),
        };
        let msg = error.user_message();
        assert!(msg.contains("/invalid"));
        assert!(msg.contains("not a directory"));
    }
}
```

## Future Improvements

While the error handling system is fully functional, potential enhancements include:

1. **Error Telemetry**: Anonymous error reporting for pattern improvement
2. **Retry Policies**: Configurable retry strategies per error type
3. **Error Aggregation**: Combine similar errors to reduce noise
4. **Circuit Breakers**: Temporarily disable failing components
5. **Error Recovery Hooks**: User-defined recovery scripts

---

**Previous**: [Patterns](patterns.md) | **Next**: [Resource Management](resource-management.md)