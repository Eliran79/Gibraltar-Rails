# Gibraltar-Rails v2.0 - Health Monitoring & Service Resilience

## Navigation
- **Previous**: [Resource Management](resource-management.md)
- **Current**: Health Monitoring
- **Next**: [Implementation Phases](implementation-phases.md)
- **Related**: [Error Handling](error-handling.md) | [Architecture](architecture.md)

---

## Health Monitoring Philosophy

Gibraltar-Rails implements **proactive health tracking** to maintain service reliability through:

- **Automatic State Transitions**: Service adapts to error patterns
- **Graduated Degradation**: Multiple health states before failure
- **Self-Recovery**: Automatic improvement when conditions stabilize
- **Clear Diagnostics**: Actionable health status information
- **Service Continuity**: Keep monitoring unless absolutely necessary to stop

## Implementation Status

✅ **Fully Implemented in src/health.rs:**
- Health state management with four levels
- Consecutive error and error rate tracking
- Automatic state transitions and recovery
- Diagnostic information generation
- Integration with error severity system

## Health State Model

The system defines four distinct health states with automatic transitions:

```rust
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
```

### State Transition Diagram

```
    Healthy
       ↓ (errors)
    Degraded
       ↓ (more errors)
    Failing
       ↓ (excessive errors)
    Stopped

    ↑ (recovery via successful operations at each level)
```

## Hardcoded Health Thresholds

All thresholds are compile-time constants for predictable behavior:

```rust
/// Hardcoded health thresholds
const MAX_CONSECUTIVE_ERRORS: u32 = 5;      // Errors before degradation
const DEGRADED_ERROR_THRESHOLD: u32 = 3;    // Trigger degraded state
const FAILING_ERROR_THRESHOLD: u32 = 8;     // Trigger failing state
const ERROR_RATE_WINDOW: Duration = Duration::from_secs(60);  // 1 minute window
```

### Threshold Rationale

1. **MAX_CONSECUTIVE_ERRORS (5)**
   - Tolerates transient failures
   - Prevents premature degradation
   - Allows for retry attempts

2. **DEGRADED_ERROR_THRESHOLD (3)**
   - Early warning of issues
   - Service continues with caution
   - Time for self-recovery

3. **FAILING_ERROR_THRESHOLD (8)**
   - Clear indication of persistent problems
   - Reduced functionality mode
   - User notification recommended

4. **ERROR_RATE_WINDOW (60s)**
   - Recent error context
   - Smooths out burst errors
   - Quick recovery possible

## Health Tracker Implementation

```rust
pub struct HealthTracker {
    current_state: HealthState,
    consecutive_errors: u32,
    last_error_time: Option<Instant>,
    error_count_last_minute: u32,
    last_successful_operation: Option<Instant>,
}
```

### Core Methods

#### Recording Errors

```rust
impl HealthTracker {
    pub fn record_error(&mut self, error: &Gibraltar-RailsError) -> bool {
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
}
```

#### Recording Success

```rust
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
```

## State Transition Logic

The health state updates automatically based on error patterns:

```rust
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
```

## Health Diagnostics

The system provides comprehensive diagnostics for debugging and monitoring:

```rust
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
```

## Integration with Service Components

### Error Handling Integration

```rust
// In error handling flow
let mut health_tracker = HealthTracker::new();

match operation_result {
    Ok(_) => {
        health_tracker.record_success();
        log_info!("Operation successful, health improved");
    }
    Err(e) => {
        let should_continue = health_tracker.record_error(&e);
        
        if should_continue {
            log_warn!("Error recorded, continuing with degraded health");
        } else {
            log_error!("Critical health state, stopping service");
            return Err(e);
        }
    }
}
```

### Logging Integration

```rust
// From src/logging.rs
pub fn log_health_status(component: &str, healthy: bool) {
    if healthy {
        log_info!("Health check passed: {}", component);
    } else {
        log_error!("Health check failed: {}", component);
    }
}
```

### Resource Management Integration

```rust
// When resource limits are hit
if let Err(e) = check_memory_usage() {
    health_tracker.record_error(&Gibraltar-RailsError::ResourceLimit {
        resource: "memory".to_string(),
        current: current_usage,
        limit: MAX_MEMORY_USAGE,
    });
    
    // Check if we should continue
    if !health_tracker.should_continue() {
        shutdown_monitoring();
    }
}
```

## Health-Based Service Behaviors

Different health states trigger different service behaviors:

### Healthy State
- All features enabled
- Normal resource limits
- Full pattern detection
- Regular warning generation

### Degraded State
- Continue core monitoring
- Reduce pattern complexity
- Increase logging verbosity
- Skip non-critical operations

### Failing State
- Minimal pattern detection only
- Emergency resource conservation
- Frequent health checks
- User notification recommended

### Stopped State
- Cease all monitoring
- Clean up resources
- Log final diagnostics
- Await manual restart

## Testing Health Transitions

The health system includes comprehensive tests:

```rust
#[cfg(test)]
mod tests {
    use super::*;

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
        let error = Gibraltar-RailsError::ResourceLimit {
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
```

## Health Monitoring Best Practices

### 1. Proactive Health Checks
- Check health before expensive operations
- Monitor trends, not just current state
- Use diagnostics for early warning

### 2. Graceful Degradation
- Define clear behavior per health state
- Preserve core functionality when degraded
- Communicate state changes to users

### 3. Recovery Strategies
- Record all successes to improve health
- Clear error counts after stable period
- Implement exponential backoff in failing state

### 4. Observability
- Log all state transitions
- Export health metrics if available
- Provide CLI commands for health status

## CLI Health Commands (Planned)

```bash
# Check current health status
gibraltar-rails health --project=/path/to/project

# Get detailed diagnostics
gibraltar-rails health --detailed

# Reset health state (manual recovery)
gibraltar-rails health --reset

# Monitor health in real-time
gibraltar-rails health --watch
```

## Future Enhancements

Potential improvements to health monitoring:

1. **Health History**: Track health transitions over time
2. **Predictive Health**: Anticipate failures before they occur
3. **Custom Health Checks**: User-defined health criteria
4. **Health Webhooks**: Notify external systems of health changes
5. **Automatic Remediation**: Self-healing actions for common issues

---

**Previous**: [Resource Management](resource-management.md) | **Next**: [Implementation Phases](implementation-phases.md)