//! Console-only logging for `Gibraltar-Rails` development
//!
//! Provides simple, development-friendly console logging with color coding
//! and optional debug mode. Follows hardcoded simplicity with no configuration
//! files - only environment variable control.

use std::io::Write;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

/// Debug mode state - checked once at startup
static DEBUG_MODE: AtomicBool = AtomicBool::new(false);

/// Initialize logging system - checks `CLAUDERAILS_DEBUG` environment variable
pub fn init(_level: log::LevelFilter) -> Result<(), Box<dyn std::error::Error>> {
    let debug = std::env::var("CLAUDERAILS_DEBUG").is_ok();
    DEBUG_MODE.store(debug, Ordering::Relaxed);
    if debug {
        println!("\x1b[36m[{}] INFO:\x1b[0m Debug logging enabled", timestamp());
    }
    Ok(())
}

/// Check if debug mode is enabled
pub fn is_debug_enabled() -> bool {
    DEBUG_MODE.load(Ordering::Relaxed)
}

/// Simple timestamp formatting using std library only
pub fn timestamp() -> String {
    use std::time::{SystemTime, UNIX_EPOCH};
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    format!("{:02}:{:02}:{:02}", 
        (now / 3600) % 24, 
        (now / 60) % 60, 
        now % 60)
}

/// Console logging macros with color coding
#[macro_export]
macro_rules! log_info {
    ($($arg:tt)*) => {
        println!("\x1b[36m[{}] INFO:\x1b[0m {}", 
            $crate::logging::timestamp(), 
            format_args!($($arg)*));
        let _ = std::io::stdout().flush();
    };
}

#[macro_export]
macro_rules! log_warn {
    ($($arg:tt)*) => {
        eprintln!("\x1b[33m[{}] WARN:\x1b[0m {}", 
            $crate::logging::timestamp(), 
            format_args!($($arg)*));
        let _ = std::io::stderr().flush();
    };
}

#[macro_export]
macro_rules! log_error {
    ($($arg:tt)*) => {
        eprintln!("\x1b[31m[{}] ERROR:\x1b[0m {}", 
            $crate::logging::timestamp(), 
            format_args!($($arg)*));
        let _ = std::io::stderr().flush();
    };
}

#[macro_export]
macro_rules! log_debug {
    ($($arg:tt)*) => {
        if $crate::logging::is_debug_enabled() {
            println!("\x1b[90m[{}] DEBUG:\x1b[0m {}", 
                $crate::logging::timestamp(), 
                format_args!($($arg)*));
            let _ = std::io::stdout().flush();
        }
    };
}

/// RAII-based operation timing for automatic performance debugging
pub struct OperationTimer {
    operation: String,
    start: Instant,
}

impl OperationTimer {
    /// Start timing an operation
    pub fn new(operation: &str) -> Self {
        log_debug!("Starting operation: {}", operation);
        Self {
            operation: operation.to_string(),
            start: Instant::now(),
        }
    }

    /// Log progress during long operations
    pub fn log_progress(&self, message: &str) {
        let elapsed = self.start.elapsed().as_millis();
        log_debug!("[{}] {}ms: {}", self.operation, elapsed, message);
    }
}

impl Drop for OperationTimer {
    fn drop(&mut self) {
        let duration = self.start.elapsed();
        if duration.as_millis() > 100 {
            // Log slow operations as warnings
            log_warn!("Operation '{}' took {}ms", self.operation, duration.as_millis());
        } else {
            log_debug!("Operation '{}' completed in {}ms", self.operation, duration.as_millis());
        }
    }
}

/// Error logging helpers for consistent error reporting
pub fn log_error_context<E: std::fmt::Display>(error: &E, context: &str) {
    log_error!("{}: {}", context, error);
}

/// Health tracking integration
pub fn log_health_status(component: &str, healthy: bool) {
    if healthy {
        log_info!("Health check passed: {}", component);
    } else {
        log_error!("Health check failed: {}", component);
    }
}

/// Format file path for logging (truncate long paths)
pub fn format_path(path: &std::path::Path) -> String {
    let path_str = path.to_string_lossy();
    if path_str.len() > 50 {
        format!("...{}", &path_str[path_str.len() - 47..])
    } else {
        path_str.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn timestamp_format_is_valid() {
        let ts = timestamp();
        assert_eq!(ts.len(), 8); // HH:MM:SS format
        assert_eq!(ts.chars().nth(2), Some(':'));
        assert_eq!(ts.chars().nth(5), Some(':'));
    }

    #[test]
    fn operation_timer_tracks_duration() {
        let timer = OperationTimer::new("test_operation");
        std::thread::sleep(Duration::from_millis(1));
        // Timer should log completion when dropped
    }

    #[test]
    fn path_formatting_truncates_long_paths() {
        let long_path = std::path::Path::new(
            "/very/long/path/that/should/be/truncated/because/it/is/too/long/file.txt"
        );
        let formatted = format_path(long_path);
        assert!(formatted.len() <= 50);
        assert!(formatted.starts_with("..."));
    }
}