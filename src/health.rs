//! Basic health tracking for `Gibraltar-Rails` monitoring service
//!
//! Provides simple health state tracking with hardcoded thresholds.
//! Follows the "hardcoded simplicity" philosophy with fixed error limits
//! and basic diagnostics for debugging.

use crate::errors::{GibraltarRailsError, ErrorSeverity};
use std::time::{Duration, Instant};

/// Hardcoded health thresholds
const MAX_CONSECUTIVE_ERRORS: u32 = 5;
const DEGRADED_ERROR_THRESHOLD: u32 = 3;
const FAILING_ERROR_THRESHOLD: u32 = 8;
const ERROR_RATE_WINDOW: Duration = Duration::from_secs(60);

/// Simple health states for service monitoring
#[derive(Debug, Clone, PartialEq)]
pub enum HealthState {
    /// All systems operational
    Healthy,
    /// Minor issues, but functional
    Degraded { reason: String },
    /// High error rate, reduced functionality
    Failing { consecutive_errors: u32 },
    /// Service halted due to critical errors
    Stopped,
}

/// Basic health tracking with hardcoded thresholds
pub struct HealthTracker {
    current_state: HealthState,
    consecutive_errors: u32,
    last_error_time: Option<Instant>,
    error_count_last_minute: u32,
    last_successful_operation: Option<Instant>,
}

impl HealthTracker {
    /// Create new health tracker with healthy initial state
    pub fn new() -> Self {
        Self {
            current_state: HealthState::Healthy,
            consecutive_errors: 0,
            last_error_time: None,
            error_count_last_minute: 0,
            last_successful_operation: Some(Instant::now()),
        }
    }

    /// Record successful operation - improves health state
    pub fn record_success(&mut self) {
        self.last_successful_operation = Some(Instant::now());
        self.consecutive_errors = 0;
        
        // Cleanup old error rate tracking
        if let Some(last_error) = self.last_error_time {
            if last_error.elapsed() > ERROR_RATE_WINDOW {
                self.error_count_last_minute = 0;
            }
        }

        // Improve health state if we've had recent success
        if matches!(self.current_state, HealthState::Degraded { .. } | HealthState::Failing { .. }) {
            self.current_state = HealthState::Healthy;
        }
    }

    /// Record error occurrence and update health state
    pub fn record_error(&mut self, error: &GibraltarRailsError) -> bool {
        self.last_error_time = Some(Instant::now());
        self.error_count_last_minute += 1;

        // Count consecutive errors for fatal/recoverable errors
        if error.severity() != ErrorSeverity::Warning {
            self.consecutive_errors += 1;
        }

        // Update health state based on error patterns
        self.update_health_state();

        // Return whether monitoring should continue
        !matches!(self.current_state, HealthState::Stopped)
    }

    /// Update health state based on current error patterns
    fn update_health_state(&mut self) {
        // Check for service stop condition
        if self.consecutive_errors >= MAX_CONSECUTIVE_ERRORS * 3 {
            self.current_state = HealthState::Stopped;
            return;
        }

        // Check for failing condition
        if self.consecutive_errors >= FAILING_ERROR_THRESHOLD 
            || self.error_count_last_minute > FAILING_ERROR_THRESHOLD {
            self.current_state = HealthState::Failing {
                consecutive_errors: self.consecutive_errors,
            };
            return;
        }

        // Check for degraded condition
        if self.consecutive_errors >= DEGRADED_ERROR_THRESHOLD 
            || self.error_count_last_minute > DEGRADED_ERROR_THRESHOLD {
            let reason = if self.consecutive_errors >= DEGRADED_ERROR_THRESHOLD {
                format!("Consecutive errors: {}", self.consecutive_errors)
            } else {
                format!("High error rate: {} errors/minute", self.error_count_last_minute)
            };
            self.current_state = HealthState::Degraded { reason };
            return;
        }

        // Otherwise healthy
        self.current_state = HealthState::Healthy;
    }

    /// Get current health state
    pub fn get_health(&self) -> &HealthState {
        &self.current_state
    }

    /// Get basic health diagnostics
    pub fn get_diagnostics(&self) -> HealthDiagnostics {
        HealthDiagnostics {
            current_state: self.current_state.clone(),
            consecutive_errors: self.consecutive_errors,
            errors_last_minute: self.error_count_last_minute,
            time_since_last_success: self.last_successful_operation
                .map_or(Duration::from_secs(0), |t| t.elapsed()),
            time_since_last_error: self.last_error_time
                .map(|t| t.elapsed()),
        }
    }

    /// Should the monitoring service continue running?
    pub fn should_continue(&self) -> bool {
        !matches!(self.current_state, HealthState::Stopped)
    }
}

impl Default for HealthTracker {
    fn default() -> Self {
        Self::new()
    }
}

/// Health diagnostic information
#[derive(Debug, Clone)]
pub struct HealthDiagnostics {
    pub current_state: HealthState,
    pub consecutive_errors: u32,
    pub errors_last_minute: u32,
    pub time_since_last_success: Duration,
    pub time_since_last_error: Option<Duration>,
}

impl HealthDiagnostics {
    /// Format health status for CLI display
    pub fn format_status(&self) -> String {
        match &self.current_state {
            HealthState::Healthy => {
                format!("✓ Healthy ({}s since last success)", 
                    self.time_since_last_success.as_secs())
            }
            HealthState::Degraded { reason } => {
                format!("⚠ Degraded: {} ({} consecutive errors)", 
                    reason, self.consecutive_errors)
            }
            HealthState::Failing { consecutive_errors } => {
                format!("⚠ Failing: {} consecutive errors ({}/min)", 
                    consecutive_errors, self.errors_last_minute)
            }
            HealthState::Stopped => {
                "✗ Stopped: Too many consecutive errors".to_string()
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::errors::GibraltarRailsError;

    #[test]
    fn new_tracker_is_healthy() {
        let tracker = HealthTracker::new();
        assert_eq!(tracker.get_health(), &HealthState::Healthy);
        assert!(tracker.should_continue());
    }

    #[test]
    fn successful_operations_improve_health() {
        let mut tracker = HealthTracker::new();
        
        // Force degraded state
        tracker.consecutive_errors = 4;
        tracker.current_state = HealthState::Degraded { 
            reason: "test".to_string() 
        };
        
        // Record success should restore health
        tracker.record_success();
        assert_eq!(tracker.get_health(), &HealthState::Healthy);
        assert_eq!(tracker.consecutive_errors, 0);
    }

    #[test]
    fn error_progression_to_stopped_state() {
        let mut tracker = HealthTracker::new();
        
        // Create a recoverable error
        let error = GibraltarRailsError::ResourceLimit {
            resource: "test".to_string(),
            current: 100,
            limit: 50,
        };
        
        // Record many errors to trigger stop
        for _ in 0..(MAX_CONSECUTIVE_ERRORS * 3) {
            tracker.record_error(&error);
        }
        
        assert_eq!(tracker.get_health(), &HealthState::Stopped);
        assert!(!tracker.should_continue());
    }
}