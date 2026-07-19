//! Resource protection for `Gibraltar-Rails` monitoring
//!
//! Provides hardcoded resource limits and validation functions to protect
//! against resource exhaustion during JSONL processing and pattern detection.
//! All limits are compile-time constants following the hardcoded simplicity philosophy.

use crate::{log_debug, log_warn, resource_limit};
use std::io::Write;
use std::path::Path;
use thiserror::Error;

/// Hardcoded resource limits from implementation plan
pub const MAX_LINE_LENGTH: usize = 1_048_576;    // 1MB per line
pub const MAX_FILE_SIZE: u64 = 104_857_600;      // 100MB per file
pub const MAX_MEMORY_USAGE: u64 = 52_428_800;    // 50MB per session
pub const MAX_RECURSION_DEPTH: usize = 32;       // Pattern detection depth

/// Resource limit error types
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

/// Memory usage information
#[derive(Debug, Clone)]
pub struct MemoryInfo {
    pub current_usage: u64,
    pub limit: u64,
    pub percentage: f32,
}

impl MemoryInfo {
    /// Check if memory usage is approaching the limit
    pub fn is_approaching_limit(&self) -> bool {
        self.percentage > 80.0 // 80% threshold
    }
}

/// Core resource validation functions

/// Check if line length is within limits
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

/// Check if file size is within limits
pub fn check_file_size(path: &Path) -> Result<(), ResourceError> {
    match std::fs::metadata(path) {
        Ok(metadata) => {
            let size = metadata.len();
            if size > MAX_FILE_SIZE {
                log_warn!("File size exceeded: {} bytes for {}", size, path.display());
                Err(ResourceError::FileTooLarge { actual: size })
            } else {
                log_debug!("File size OK: {} bytes for {}", size, path.display());
                Ok(())
            }
        }
        Err(e) => {
            log_debug!("Could not check file size for {}: {}", path.display(), e);
            Ok(()) // Allow operation to continue if we can't check size
        }
    }
}

/// Check current memory usage against limit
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
            log_debug!("Could not check memory usage: {}", e);
            Ok(()) // Continue if we can't check memory
        }
    }
}

/// Check recursion depth for pattern detection
pub fn check_recursion_depth(depth: usize) -> Result<(), ResourceError> {
    if depth > MAX_RECURSION_DEPTH {
        log_warn!("Recursion depth exceeded: {}", depth);
        Err(ResourceError::RecursionTooDeep { actual: depth })
    } else {
        log_debug!("Recursion depth OK: {}", depth);
        Ok(())
    }
}

/// Guard functions for integration points

/// Guard JSONL line processing
pub fn guard_jsonl_processing(line: &str) -> Result<(), crate::errors::GibraltarRailsError> {
    check_line_length(line).map_err(|_e| resource_limit!("line_length", line.len(), MAX_LINE_LENGTH))?;
    check_memory_usage().map_err(|_| resource_limit!("memory", 0, MAX_MEMORY_USAGE as usize))?;
    Ok(())
}

/// Guard file operations
pub fn guard_file_operation(path: &Path) -> Result<(), crate::errors::GibraltarRailsError> {
    check_file_size(path).map_err(|e| match e {
        ResourceError::FileTooLarge { actual } => {
            resource_limit!("file_size", actual as usize, MAX_FILE_SIZE as usize)
        }
        _ => resource_limit!("file_access", 0, 1)
    })?;
    Ok(())
}

/// Get current process memory usage
pub fn get_process_memory() -> Result<u64, ResourceError> {
    #[cfg(target_os = "linux")]
    {
        use std::fs;
        let status = fs::read_to_string("/proc/self/status")
            .map_err(|e| ResourceError::MemoryInfoUnavailable(format!("proc read: {}", e)))?;
        
        for line in status.lines() {
            if line.starts_with("VmRSS:") {
                let parts: Vec<&str> = line.split_whitespace().collect();
                if parts.len() >= 2 {
                    let kb: u64 = parts[1].parse()
                        .map_err(|e| ResourceError::MemoryInfoUnavailable(format!("parse: {}", e)))?;
                    return Ok(kb * 1024); // Convert KB to bytes
                }
            }
        }
        Err(ResourceError::MemoryInfoUnavailable("VmRSS not found".to_string()))
    }
    
    #[cfg(target_os = "macos")]
    {
        // Simplified memory tracking for macOS - return estimate
        Ok(10_000_000) // 10MB estimate for POC
    }
    
    #[cfg(target_os = "windows")]
    {
        // Simplified memory tracking for Windows - return estimate  
        Ok(10_000_000) // 10MB estimate for POC
    }
    
    #[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
    {
        Err(ResourceError::MemoryInfoUnavailable("Unsupported platform".to_string()))
    }
}

/// Track memory usage and get detailed info
pub fn track_memory_usage() -> Result<MemoryInfo, ResourceError> {
    let current = get_process_memory()?;
    let percentage = (current as f32 / MAX_MEMORY_USAGE as f32) * 100.0;
    
    Ok(MemoryInfo {
        current_usage: current,
        limit: MAX_MEMORY_USAGE,
        percentage,
    })
}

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