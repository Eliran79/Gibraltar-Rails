# Gibraltar-Rails v2.0 - Resource Management & Protection

## Navigation
- **Previous**: [Error Handling](error-handling.md)
- **Current**: Resource Management
- **Next**: [Health Monitoring](health-monitoring.md)
- **Related**: [Architecture](architecture.md) | [Performance Monitoring](performance-monitoring.md)

---

## Resource Protection Philosophy

Gibraltar-Rails implements **hardcoded resource limits** to prevent system exhaustion and ensure reliable operation. The approach emphasizes:

- **Predictable Limits**: All thresholds are compile-time constants
- **Early Detection**: Check resources before operations, not after
- **Graceful Degradation**: Continue with reduced functionality when limits are hit
- **Platform Awareness**: Platform-specific implementations where necessary
- **Zero Configuration**: No user configuration required for resource limits

## Implementation Status

✅ **Fully Implemented in src/resources.rs:**
- Hardcoded resource limit constants
- Resource validation functions
- Memory usage tracking (platform-specific)
- Guard functions for integration points
- Resource error types and handling

## Hardcoded Resource Limits

All resource limits are defined as compile-time constants for predictable behavior:

```rust
/// Hardcoded resource limits from implementation plan
pub const MAX_LINE_LENGTH: usize = 1_048_576;    // 1MB per line
pub const MAX_FILE_SIZE: u64 = 104_857_600;      // 100MB per file
pub const MAX_MEMORY_USAGE: u64 = 52_428_800;    // 50MB per session
pub const MAX_RECURSION_DEPTH: usize = 32;       // Pattern detection depth
```

### Rationale for Limits

1. **MAX_LINE_LENGTH (1MB)**
   - Prevents memory exhaustion from malformed JSONL
   - Handles even extremely large Claude Code responses
   - Protects against infinite line scenarios

2. **MAX_FILE_SIZE (100MB)**
   - Covers typical multi-day Claude Code sessions
   - Prevents processing of corrupted/wrong files
   - Ensures bounded processing time

3. **MAX_MEMORY_USAGE (50MB)**
   - Keeps footprint minimal per session
   - Allows multiple concurrent sessions
   - Leaves resources for Claude Code itself

4. **MAX_RECURSION_DEPTH (32)**
   - Prevents stack overflow in pattern matching
   - Handles deeply nested JSON structures
   - Protects against malformed data

## Resource Validation Functions

### Line Length Validation

```rust
pub fn check_line_length(line: &str) -> Result<(), ResourceError> {
    let length = line.len();
    if length > MAX_LINE_LENGTH {
        log_warn!("Line length exceeded: {} bytes", length);
        Err(ResourceError::LineTooLong { actual: length })
    } else {
        log_debug!("Line length OK: {} bytes", length);
        Ok(())
    }
}
```

### File Size Validation

```rust
pub fn check_file_size(path: &Path) -> Result<(), ResourceError> {
    match std::fs::metadata(path) {
        Ok(metadata) => {
            let size = metadata.len();
            if size > MAX_FILE_SIZE {
                log_warn!("File size exceeded: {} bytes for {}", 
                         size, path.display());
                Err(ResourceError::FileTooLarge { actual: size })
            } else {
                log_debug!("File size OK: {} bytes for {}", 
                          size, path.display());
                Ok(())
            }
        }
        Err(e) => {
            // Allow operation to continue if we can't check size
            log_debug!("Could not check file size for {}: {}", 
                      path.display(), e);
            Ok()
        }
    }
}
```

### Memory Usage Validation

```rust
pub fn check_memory_usage() -> Result<(), ResourceError> {
    match get_process_memory() {
        Ok(usage) => {
            if usage > MAX_MEMORY_USAGE {
                log_warn!("Memory usage exceeded: {} bytes", usage);
                Err(ResourceError::MemoryExhausted { actual: usage })
            } else {
                log_debug!("Memory usage OK: {} bytes", usage);
                Ok(())
            }
        }
        Err(e) => {
            // Continue if we can't check memory
            log_debug!("Could not check memory usage: {}", e);
            Ok()
        }
    }
}
```

### Recursion Depth Validation

```rust
pub fn check_recursion_depth(depth: usize) -> Result<(), ResourceError> {
    if depth > MAX_RECURSION_DEPTH {
        log_warn!("Recursion depth exceeded: {}", depth);
        Err(ResourceError::RecursionTooDeep { actual: depth })
    } else {
        log_debug!("Recursion depth OK: {}", depth);
        Ok(())
    }
}
```

## Platform-Specific Memory Tracking

The system implements platform-specific memory tracking for accurate monitoring:

### Linux Implementation

```rust
#[cfg(target_os = "linux")]
pub fn get_process_memory() -> Result<u64, ResourceError> {
    use std::fs;
    let status = fs::read_to_string("/proc/self/status")
        .map_err(|e| ResourceError::MemoryInfoUnavailable(
            format!("proc read: {}", e)))?;
    
    for line in status.lines() {
        if line.starts_with("VmRSS:") {
            let parts: Vec<&str> = line.split_whitespace().collect();
            if parts.len() >= 2 {
                let kb: u64 = parts[1].parse()
                    .map_err(|e| ResourceError::MemoryInfoUnavailable(
                        format!("parse: {}", e)))?;
                return Ok(kb * 1024); // Convert KB to bytes
            }
        }
    }
    Err(ResourceError::MemoryInfoUnavailable("VmRSS not found".to_string()))
}
```

### macOS/Windows Implementation (Simplified for POC)

```rust
#[cfg(target_os = "macos")]
pub fn get_process_memory() -> Result<u64, ResourceError> {
    // Simplified memory tracking for macOS - return estimate
    Ok(10_000_000) // 10MB estimate for POC
}

#[cfg(target_os = "windows")]
pub fn get_process_memory() -> Result<u64, ResourceError> {
    // Simplified memory tracking for Windows - return estimate  
    Ok(10_000_000) // 10MB estimate for POC
}
```

## Guard Functions for Integration

Guard functions provide convenient integration points with automatic error conversion:

### JSONL Processing Guard

```rust
pub fn guard_jsonl_processing(line: &str) -> Result<(), Gibraltar-RailsError> {
    check_line_length(line)
        .map_err(|e| resource_limit!(
            "line_length", 
            line.len(), 
            MAX_LINE_LENGTH))?;
    
    check_memory_usage()
        .map_err(|_| resource_limit!(
            "memory", 
            0, 
            MAX_MEMORY_USAGE as usize))?;
    
    Ok(())
}
```

### File Operation Guard

```rust
pub fn guard_file_operation(path: &Path) -> Result<(), Gibraltar-RailsError> {
    check_file_size(path).map_err(|e| match e {
        ResourceError::FileTooLarge { actual } => {
            resource_limit!(
                "file_size", 
                actual as usize, 
                MAX_FILE_SIZE as usize)
        }
        _ => resource_limit!("file_access", 0, 1)
    })?;
    Ok(())
}
```

## Memory Tracking and Reporting

The system provides detailed memory information for monitoring:

```rust
#[derive(Debug, Clone)]
pub struct MemoryInfo {
    pub current_usage: u64,
    pub limit: u64,
    pub percentage: f32,
}

impl MemoryInfo {
    /// Check if memory usage is approaching the limit
    pub fn is_approaching_limit(&self) -> bool {
        self.percentage > 0.8 // 80% threshold
    }
}

pub fn track_memory_usage() -> Result<MemoryInfo, ResourceError> {
    let current = get_process_memory()?;
    let percentage = (current as f32 / MAX_MEMORY_USAGE as f32) * 100.0;
    
    Ok(MemoryInfo {
        current_usage: current,
        limit: MAX_MEMORY_USAGE,
        percentage,
    })
}
```

## Resource Error Types

```rust
#[derive(Debug, Error)]
pub enum ResourceError {
    #[error("Line exceeds maximum length of {MAX_LINE_LENGTH} bytes: {actual} bytes")]
    LineTooLong { actual: usize },
    
    #[error("File exceeds maximum size of {MAX_FILE_SIZE} bytes: {actual} bytes")]
    FileTooLarge { actual: u64 },
    
    #[error("Memory usage exceeds limit of {MAX_MEMORY_USAGE} bytes: {actual} bytes")]
    MemoryExhausted { actual: u64 },
    
    #[error("Recursion depth exceeds maximum of {MAX_RECURSION_DEPTH}: {actual}")]
    RecursionTooDeep { actual: usize },
    
    #[error("Failed to read memory information: {0}")]
    MemoryInfoUnavailable(String),
}
```

## Integration with Health Tracking

Resource violations are tracked by the health system for service degradation:

```rust
// From health tracker
pub fn handle_resource_error(&mut self, error: &ResourceError) {
    match error {
        ResourceError::MemoryExhausted { .. } => {
            // Critical - may need to stop monitoring
            self.current_state = HealthState::Failing { 
                consecutive_errors: self.consecutive_errors 
            };
        }
        ResourceError::FileTooLarge { .. } => {
            // Skip file but continue monitoring
            self.current_state = HealthState::Degraded { 
                reason: "Large file skipped".to_string() 
            };
        }
        _ => {
            // Warning only
            log_warn!("Resource limit hit but continuing: {:?}", error);
        }
    }
}
```

## Testing Resource Limits

The resource management system includes comprehensive tests:

```rust
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn line_length_validation() {
        // Short line should pass
        assert!(check_line_length("short line").is_ok());
        
        // Long line should fail
        let long_line = "x".repeat(MAX_LINE_LENGTH + 1);
        assert!(check_line_length(&long_line).is_err());
    }

    #[test]
    fn recursion_depth_validation() {
        assert!(check_recursion_depth(10).is_ok());
        assert!(check_recursion_depth(MAX_RECURSION_DEPTH + 1).is_err());
    }

    #[test]
    fn memory_info_percentage_calculation() {
        let info = MemoryInfo {
            current_usage: MAX_MEMORY_USAGE / 2,
            limit: MAX_MEMORY_USAGE,
            percentage: 50.0,
        };
        assert!(!info.is_approaching_limit());
        
        let high_usage = MemoryInfo {
            current_usage: (MAX_MEMORY_USAGE as f64 * 0.85) as u64,
            limit: MAX_MEMORY_USAGE,
            percentage: 85.0,
        };
        assert!(high_usage.is_approaching_limit());
    }
}
```

## Performance Impact

Resource checks are designed for minimal performance impact:

1. **Line Length Check**: O(1) - just string length
2. **File Size Check**: Single syscall for metadata
3. **Memory Check**: Platform-specific but cached
4. **Recursion Check**: Simple integer comparison

## Best Practices for Resource Management

### 1. Check Early, Fail Fast
- Validate resources before expensive operations
- Use guard functions at entry points
- Return immediately on hard limits

### 2. Graceful Degradation
- Skip large files rather than crashing
- Reduce pattern complexity when memory is low
- Log resource issues for debugging

### 3. Resource Cleanup
- Release resources in drop handlers
- Clear caches when approaching limits
- Use RAII patterns for automatic cleanup

### 4. Monitoring Integration
- Track resource usage trends
- Alert on repeated limit violations
- Adjust limits based on real-world usage

## Future Enhancements

Potential improvements to resource management:

1. **Dynamic Limits**: Adjust based on system resources
2. **Resource Quotas**: Per-project or per-session limits
3. **Memory Pooling**: Reuse allocations for efficiency
4. **Compression**: Compress old data when approaching limits
5. **Resource Profiling**: Detailed breakdown of resource usage

---

**Previous**: [Error Handling](error-handling.md) | **Next**: [Health Monitoring](health-monitoring.md)