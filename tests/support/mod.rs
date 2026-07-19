//! Test Support Modules for Gibraltar-Rails Integration Tests
//!
//! This module provides comprehensive test support infrastructure including:
//! - Test environment management and setup
//! - Realistic test data generation
//! - Mock services for Claude Code integration
//! - Quality assurance framework
//! - Performance monitoring and validation
//! - Cross-platform compatibility utilities

pub mod test_environment;
pub mod test_data_generator;
pub mod quality_assurance;

// Re-export commonly used items for convenience
pub use test_environment::{TestEnvironment, TestEnvironmentConfig, CommandResult};
pub use test_data_generator::{TestDataGenerator, PatternTestCase, ConversationContext};
pub use quality_assurance::{QualityAssuranceFramework, QAConfig, QAReport};

/// Common test utilities and helpers
pub mod utils {
    use std::path::Path;
    use std::time::Duration;
    use tokio::fs;
    
    /// Wait for a file to exist with timeout
    pub async fn wait_for_file(path: &Path, timeout: Duration) -> bool {
        let start = std::time::Instant::now();
        
        while start.elapsed() < timeout {
            if path.exists() {
                return true;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        
        false
    }
    
    /// Wait for a condition to be true with timeout
    pub async fn wait_for_condition<F>(mut condition: F, timeout: Duration) -> bool 
    where
        F: FnMut() -> bool,
    {
        let start = std::time::Instant::now();
        
        while start.elapsed() < timeout {
            if condition() {
                return true;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        
        false
    }
    
    /// Clean up test files and directories
    pub async fn cleanup_test_files(paths: &[&Path]) {
        for path in paths {
            if path.exists() {
                if path.is_dir() {
                    let _ = fs::remove_dir_all(path).await;
                } else {
                    let _ = fs::remove_file(path).await;
                }
            }
        }
    }
    
    /// Validate JSON content
    pub fn validate_json(content: &str) -> Result<serde_json::Value, serde_json::Error> {
        serde_json::from_str(content)
    }
    
    /// Validate JSONL content (each line must be valid JSON)
    pub fn validate_jsonl(content: &str) -> Result<Vec<serde_json::Value>, serde_json::Error> {
        let mut values = Vec::new();
        
        for line in content.lines() {
            if !line.trim().is_empty() {
                let value: serde_json::Value = serde_json::from_str(line)?;
                values.push(value);
            }
        }
        
        Ok(values)
    }
    
    /// Create a temporary file with specific content
    pub async fn create_temp_file_with_content(
        dir: &Path, 
        filename: &str, 
        content: &str
    ) -> Result<std::path::PathBuf, std::io::Error> {
        let file_path = dir.join(filename);
        
        if let Some(parent) = file_path.parent() {
            fs::create_dir_all(parent).await?;
        }
        
        fs::write(&file_path, content).await?;
        Ok(file_path)
    }
    
    /// Generate a unique test identifier
    pub fn generate_test_id() -> String {
        format!("test-{}-{}", 
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_millis()
        )
    }
}

/// Platform-specific test utilities
pub mod platform {
    /// Check if running on CI
    pub fn is_ci() -> bool {
        std::env::var("CI").is_ok() || 
        std::env::var("GITHUB_ACTIONS").is_ok() ||
        std::env::var("GITLAB_CI").is_ok()
    }
    
    /// Get current platform name
    pub fn platform_name() -> &'static str {
        if cfg!(target_os = "linux") {
            "linux"
        } else if cfg!(target_os = "macos") {
            "macos"
        } else if cfg!(target_os = "windows") {
            "windows"
        } else {
            "unknown"
        }
    }
    
    /// Check if platform supports specific features
    pub fn supports_file_notifications() -> bool {
        // Most platforms support file notifications
        !cfg!(target_arch = "wasm32")
    }
    
    pub fn supports_process_management() -> bool {
        // Most platforms support process management
        !cfg!(target_arch = "wasm32")
    }
    
    /// Get platform-specific test timeout multiplier
    pub fn timeout_multiplier() -> f32 {
        if is_ci() {
            // CI environments are often slower
            if cfg!(target_os = "windows") {
                2.5  // Windows CI is typically slower
            } else {
                2.0
            }
        } else {
            1.0
        }
    }
    
    /// Get platform-specific resource limits
    pub fn platform_resource_limits() -> (u64, f64) { // (memory_mb, cpu_percent)
        if is_ci() {
            // More generous limits in CI
            (200, 50.0)
        } else {
            // Strict limits for local development
            (100, 20.0)
        }
    }
}

/// Test assertion helpers
pub mod assertions {
    use std::time::Duration;
    
    /// Assert that a duration is within expected range
    pub fn assert_duration_within(actual: Duration, expected: Duration, tolerance_percent: f64) {
        let tolerance = expected.as_millis() as f64 * (tolerance_percent / 100.0);
        let min_ms = expected.as_millis() as f64 - tolerance;
        let max_ms = expected.as_millis() as f64 + tolerance;
        let actual_ms = actual.as_millis() as f64;
        
        assert!(
            actual_ms >= min_ms && actual_ms <= max_ms,
            "Duration {:?} not within {}% of expected {:?} (range: {:.0}ms - {:.0}ms)",
            actual, tolerance_percent, expected, min_ms, max_ms
        );
    }
    
    /// Assert that memory usage is within limits
    pub fn assert_memory_within_limit(actual_mb: u64, limit_mb: u64) {
        assert!(
            actual_mb <= limit_mb,
            "Memory usage {}MB exceeds limit of {}MB",
            actual_mb, limit_mb
        );
    }
    
    /// Assert that CPU usage is within limits
    pub fn assert_cpu_within_limit(actual_percent: f64, limit_percent: f64) {
        assert!(
            actual_percent <= limit_percent,
            "CPU usage {:.1}% exceeds limit of {:.1}%",
            actual_percent, limit_percent
        );
    }
    
    /// Assert that throughput meets requirements
    pub fn assert_throughput_meets_requirement(actual: f64, required: f64) {
        assert!(
            actual >= required,
            "Throughput {:.2} items/sec below requirement of {:.2} items/sec",
            actual, required
        );
    }
    
    /// Assert that accuracy meets threshold
    pub fn assert_accuracy_meets_threshold(actual_percent: f64, threshold_percent: f64) {
        assert!(
            actual_percent >= threshold_percent,
            "Accuracy {:.1}% below threshold of {:.1}%",
            actual_percent, threshold_percent
        );
    }
}

/// Performance testing utilities
pub mod performance {
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::sync::Arc;
    use std::time::{Duration, Instant};
    
    /// Simple performance counter for testing
    pub struct PerformanceCounter {
        start_time: Instant,
        operation_count: Arc<AtomicU64>,
    }
    
    impl PerformanceCounter {
        pub fn new() -> Self {
            Self {
                start_time: Instant::now(),
                operation_count: Arc::new(AtomicU64::new(0)),
            }
        }
        
        pub fn increment(&self) {
            self.operation_count.fetch_add(1, Ordering::Relaxed);
        }
        
        pub fn increment_by(&self, count: u64) {
            self.operation_count.fetch_add(count, Ordering::Relaxed);
        }
        
        pub fn get_throughput(&self) -> f64 {
            let elapsed = self.start_time.elapsed();
            let count = self.operation_count.load(Ordering::Relaxed);
            
            if elapsed.as_secs_f64() > 0.0 {
                count as f64 / elapsed.as_secs_f64()
            } else {
                0.0
            }
        }
        
        pub fn get_count(&self) -> u64 {
            self.operation_count.load(Ordering::Relaxed)
        }
        
        pub fn get_elapsed(&self) -> Duration {
            self.start_time.elapsed()
        }
    }
    
    /// Memory usage tracker for testing
    pub struct MemoryTracker {
        initial_memory: u64,
        peak_memory: Arc<AtomicU64>,
    }
    
    impl MemoryTracker {
        pub fn new() -> Self {
            let initial = Self::get_current_memory();
            Self {
                initial_memory: initial,
                peak_memory: Arc::new(AtomicU64::new(initial)),
            }
        }
        
        pub fn update(&self) {
            let current = Self::get_current_memory();
            let mut peak = self.peak_memory.load(Ordering::Relaxed);
            
            while current > peak {
                match self.peak_memory.compare_exchange_weak(
                    peak, 
                    current, 
                    Ordering::Relaxed, 
                    Ordering::Relaxed
                ) {
                    Ok(_) => break,
                    Err(actual) => peak = actual,
                }
            }
        }
        
        pub fn get_peak_memory_mb(&self) -> u64 {
            self.peak_memory.load(Ordering::Relaxed) / 1024 / 1024
        }
        
        pub fn get_memory_delta_mb(&self) -> i64 {
            let current = Self::get_current_memory();
            (current as i64 - self.initial_memory as i64) / 1024 / 1024
        }
        
        fn get_current_memory() -> u64 {
            // Platform-specific memory usage detection
            #[cfg(target_os = "linux")]
            {
                if let Ok(status) = std::fs::read_to_string("/proc/self/status") {
                    for line in status.lines() {
                        if line.starts_with("VmRSS:") {
                            let parts: Vec<_> = line.split_whitespace().collect();
                            if parts.len() >= 2 {
                                if let Ok(kb) = parts[1].parse::<u64>() {
                                    return kb * 1024; // Convert KB to bytes
                                }
                            }
                        }
                    }
                }
            }
            
            #[cfg(target_os = "macos")]
            {
                use std::process::Command;
                if let Ok(output) = Command::new("ps")
                    .args(&["-o", "rss=", "-p", &std::process::id().to_string()])
                    .output()
                {
                    if let Ok(rss_str) = String::from_utf8(output.stdout) {
                        if let Ok(rss_kb) = rss_str.trim().parse::<u64>() {
                            return rss_kb * 1024; // Convert KB to bytes
                        }
                    }
                }
            }
            
            // Default fallback
            0
        }
    }
}