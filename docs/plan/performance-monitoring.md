# Gibraltar-Rails v2.0 - Performance Monitoring

## Navigation
- **Previous**: [Deployment](deployment.md)  
- **Current**: Performance Monitoring
- **Next**: *End of Documentation*
- **Related**: [Architecture](architecture.md) | [Implementation Phases](implementation-phases.md)

---

## Performance Requirements

Gibraltar-Rails is designed to be **lightweight and non-intrusive**, ensuring it enhances rather than hinders Claude Code productivity. Performance targets are based on real-world usage patterns and developer expectations for monitoring tools.

### Quantitative Performance Targets

**Memory Usage:**
- **Per Session**: <50MB RAM during active monitoring
- **Baseline**: <10MB when idle (no active sessions)
- **Peak**: <100MB during high-frequency pattern detection
- **Memory Growth**: No memory leaks over extended sessions (24+ hours)

**CPU Usage:**
- **Active Monitoring**: <5% CPU usage during normal operation
- **Pattern Detection**: <10% CPU during intense pattern matching
- **Background**: <1% CPU when no sessions are active
- **File I/O**: Minimal impact on system file operations

**Response Time:**
- **Pattern Detection**: <5 seconds from JSONL write to pattern detection
- **Warning Generation**: <30 seconds from pattern trigger to warning file
- **Hook Response**: <2 seconds for slash command responses
- **Startup Time**: <3 seconds from SessionStart hook to active monitoring

**Resource Limits:**
- **File Handles**: Maximum 100 open files per Gibraltar-Rails instance
- **Network**: No network usage during normal operation (local-first design)
- **Disk I/O**: <10 IOPS during active monitoring
- **Line Processing**: Handle 1MB+ lines gracefully without crashing

## Performance Monitoring Architecture

### Real-time Performance Tracking

```rust
// src/performance/monitor.rs
use std::time::{Duration, Instant};
use std::collections::VecDeque;

pub struct PerformanceMonitor {
    memory_usage: MemoryTracker,
    cpu_usage: CpuTracker,
    latency_tracker: LatencyTracker,
    resource_limits: ResourceLimits,
}

pub struct MemoryTracker {
    current_usage: usize,
    peak_usage: usize,
    usage_history: VecDeque<(Instant, usize)>,
}

pub struct CpuTracker {
    process_id: u32,
    last_measurement: Instant,
    cpu_percent: f64,
    measurement_history: VecDeque<(Instant, f64)>,
}

pub struct LatencyTracker {
    pattern_detection_times: VecDeque<Duration>,
    warning_generation_times: VecDeque<Duration>,
    file_operation_times: VecDeque<Duration>,
}

impl PerformanceMonitor {
    pub fn new() -> Self {
        Self {
            memory_usage: MemoryTracker::new(),
            cpu_usage: CpuTracker::new(),
            latency_tracker: LatencyTracker::new(),
            resource_limits: ResourceLimits::default(),
        }
    }
    
    pub async fn track_operation<T, F>(&mut self, operation_name: &str, operation: F) -> Result<T, Error>
    where
        F: Future<Output = Result<T, Error>>,
    {
        let start_time = Instant::now();
        let start_memory = self.memory_usage.current_usage();
        
        let result = operation.await;
        
        let end_time = Instant::now();
        let end_memory = self.memory_usage.current_usage();
        
        // Record performance metrics
        self.record_operation_metrics(operation_name, start_time, end_time, start_memory, end_memory);
        
        result
    }
    
    pub fn get_performance_summary(&self) -> PerformanceSummary {
        PerformanceSummary {
            memory_usage_mb: self.memory_usage.current_usage / 1_048_576,
            peak_memory_mb: self.memory_usage.peak_usage / 1_048_576,
            cpu_usage_percent: self.cpu_usage.cpu_percent,
            avg_pattern_detection_ms: self.latency_tracker.avg_pattern_detection().as_millis() as u64,
            avg_warning_generation_ms: self.latency_tracker.avg_warning_generation().as_millis() as u64,
        }
    }
}
```

### Pattern Detection Performance

**Regex Optimization:**
```rust
// src/patterns/optimization.rs
use regex::{Regex, RegexBuilder};
use std::sync::OnceLock;

pub struct OptimizedPatternMatcher {
    compiled_patterns: &'static CompiledPatterns,
}

struct CompiledPatterns {
    massive_changes: Regex,
    literal_newlines: Regex,
    assumption_loops: Vec<Regex>,
    code_duplication: Vec<Regex>,
    repetitive_fixing: Vec<Regex>,
}

static COMPILED_PATTERNS: OnceLock<CompiledPatterns> = OnceLock::new();

impl OptimizedPatternMatcher {
    pub fn new() -> Self {
        let compiled_patterns = COMPILED_PATTERNS.get_or_init(|| {
            CompiledPatterns {
                massive_changes: RegexBuilder::new(r"\+(\d{2,}).*-(\d{2,})")
                    .multi_line(true)
                    .build()
                    .expect("Invalid massive changes pattern"),
                    
                literal_newlines: RegexBuilder::new(r#""\\n"(?!["])"#)
                    .build()
                    .expect("Invalid literal newlines pattern"),
                    
                assumption_loops: vec![
                    Regex::new(r"(?:the )?issue is likely (?:in|with|caused by)").unwrap(),
                    Regex::new(r"this (?:might be|could be|is likely)").unwrap(),
                    Regex::new(r"(?:let me|I'll) (?:try|attempt) (?:a different|another) approach").unwrap(),
                ],
                
                code_duplication: vec![
                    Regex::new(r"(?:let me|I'll) (?:create|build|write) (?:a|my) (?:new|custom)").unwrap(),
                    Regex::new(r"(?:instead of using|rather than use|bypassing) (?:the )?existing").unwrap(),
                ],
                
                repetitive_fixing: vec![
                    Regex::new(r"let me (?:fix|correct|adjust) (?:the|this)").unwrap(),
                    Regex::new(r"(?:the|this) (?:issue|problem) persists").unwrap(),
                ],
            }
        });
        
        Self { compiled_patterns }
    }
    
    pub fn detect_patterns(&self, content: &str) -> Vec<PatternDetection> {
        let mut detections = Vec::new();
        
        // Use compiled regexes for maximum performance
        if self.compiled_patterns.massive_changes.is_match(content) {
            detections.push(PatternDetection::new("massive_changes", content));
        }
        
        if self.compiled_patterns.literal_newlines.is_match(content) {
            detections.push(PatternDetection::new("literal_newlines", content));
        }
        
        // Check multiple patterns efficiently
        for pattern in &self.compiled_patterns.assumption_loops {
            if pattern.is_match(content) {
                detections.push(PatternDetection::new("assumption_loops", content));
                break; // Only report once per content block
            }
        }
        
        detections
    }
}
```

### File System Performance

**Efficient JSONL Processing:**
```rust
// src/monitor/efficient_reader.rs
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::fs::File;
use std::io::SeekFrom;

pub struct EfficientJSONLReader {
    file_path: PathBuf,
    last_position: u64,
    buffer: Vec<u8>,
    line_buffer: String,
}

impl EfficientJSONLReader {
    pub async fn read_new_lines(&mut self) -> Result<Vec<ConversationEntry>, Error> {
        let mut file = File::open(&self.file_path).await?;
        file.seek(SeekFrom::Start(self.last_position)).await?;
        
        let mut reader = BufReader::with_capacity(8192, file);
        let mut entries = Vec::new();
        
        loop {
            self.line_buffer.clear();
            let bytes_read = reader.read_line(&mut self.line_buffer).await?;
            
            if bytes_read == 0 {
                break; // End of file
            }
            
            // Skip oversized lines to prevent memory issues
            if self.line_buffer.len() > 1_048_576 {
                self.last_position += bytes_read as u64;
                continue;
            }
            
            // Parse line only if it's not empty and properly formatted
            if !self.line_buffer.trim().is_empty() {
                match serde_json::from_str::<ConversationEntry>(&self.line_buffer) {
                    Ok(entry) => entries.push(entry),
                    Err(_) => {
                        // Skip malformed lines but continue processing
                        eprintln!("Warning: Skipped malformed JSONL line");
                    }
                }
            }
            
            self.last_position += bytes_read as u64;
        }
        
        Ok(entries)
    }
}
```

## Performance Benchmarking

### Benchmark Test Suite

```rust
// benches/performance_benchmarks.rs
use criterion::{black_box, criterion_group, criterion_main, Criterion};
use gibraltar-rails::patterns::OptimizedPatternMatcher;
use gibraltar-rails::monitor::SessionMonitor;

fn benchmark_pattern_detection(c: &mut Criterion) {
    let matcher = OptimizedPatternMatcher::new();
    
    // Test with various content sizes
    let small_content = generate_test_content(100);    // 100 lines
    let medium_content = generate_test_content(1000);  // 1000 lines
    let large_content = generate_test_content(10000);  // 10000 lines
    
    c.bench_function("pattern_detection_small", |b| {
        b.iter(|| matcher.detect_patterns(black_box(&small_content)))
    });
    
    c.bench_function("pattern_detection_medium", |b| {
        b.iter(|| matcher.detect_patterns(black_box(&medium_content)))
    });
    
    c.bench_function("pattern_detection_large", |b| {
        b.iter(|| matcher.detect_patterns(black_box(&large_content)))
    });
}

fn benchmark_jsonl_processing(c: &mut Criterion) {
    let rt = tokio::runtime::Runtime::new().unwrap();
    
    c.bench_function("jsonl_processing", |b| {
        b.to_async(&rt).iter(|| async {
            let mut reader = EfficientJSONLReader::new("/tmp/test_session.jsonl").await.unwrap();
            reader.read_new_lines().await.unwrap()
        })
    });
}

fn benchmark_sliding_window_operations(c: &mut Criterion) {
    let mut counter = PatternCounter::new("test_pattern");
    let now = Utc::now();
    
    c.bench_function("sliding_window_operations", |b| {
        b.iter(|| {
            counter.add_occurrence(black_box(now));
            counter.should_trigger_warning(black_box(now))
        })
    });
}

criterion_group!(
    benches,
    benchmark_pattern_detection,
    benchmark_jsonl_processing,
    benchmark_sliding_window_operations
);
criterion_main!(benches);
```

### Performance Testing Framework

```rust
// src/performance/testing.rs
pub struct PerformanceTestSuite {
    test_data_generator: TestDataGenerator,
    performance_monitor: PerformanceMonitor,
}

impl PerformanceTestSuite {
    pub async fn run_memory_stress_test(&mut self) -> Result<MemoryTestResults, Error> {
        println!("🧪 Running memory stress test...");
        
        let initial_memory = self.performance_monitor.current_memory_usage();
        
        // Generate large amounts of test data
        for i in 0..1000 {
            let test_content = self.test_data_generator.generate_conversation(1000); // 1000 lines
            
            // Process content through pattern detection
            let _detections = self.pattern_matcher.detect_patterns(&test_content);
            
            // Check memory usage every 100 iterations
            if i % 100 == 0 {
                let current_memory = self.performance_monitor.current_memory_usage();
                let memory_growth = current_memory - initial_memory;
                
                println!("Iteration {}: Memory usage = {}MB (+{}MB)", 
                        i, current_memory / 1_048_576, memory_growth / 1_048_576);
                
                if memory_growth > 100_000_000 { // 100MB growth limit
                    return Err(Error::MemoryLimitExceeded);
                }
            }
        }
        
        Ok(MemoryTestResults {
            initial_memory,
            final_memory: self.performance_monitor.current_memory_usage(),
            peak_memory: self.performance_monitor.peak_memory_usage(),
        })
    }
    
    pub async fn run_cpu_load_test(&mut self) -> Result<CpuTestResults, Error> {
        println!("🧪 Running CPU load test...");
        
        let start_time = Instant::now();
        let mut cpu_measurements = Vec::new();
        
        // Continuous processing for 60 seconds
        while start_time.elapsed() < Duration::from_secs(60) {
            let test_content = self.test_data_generator.generate_high_pattern_content();
            let _detections = self.pattern_matcher.detect_patterns(&test_content);
            
            // Measure CPU usage every second
            if cpu_measurements.is_empty() || 
               start_time.elapsed().as_secs() > cpu_measurements.len() as u64 {
                let cpu_usage = self.performance_monitor.current_cpu_usage();
                cpu_measurements.push(cpu_usage);
                
                if cpu_usage > 15.0 { // 15% CPU limit during stress test
                    return Err(Error::CpuLimitExceeded);
                }
            }
        }
        
        Ok(CpuTestResults {
            average_cpu: cpu_measurements.iter().sum::<f64>() / cpu_measurements.len() as f64,
            peak_cpu: cpu_measurements.iter().cloned().fold(0.0, f64::max),
            measurements: cpu_measurements,
        })
    }
}
```

## Performance Optimization Strategies

### Memory Management

**Resource Limits and Cleanup:**
```rust
// src/performance/memory_management.rs
pub struct MemoryManager {
    allocation_tracker: AllocationTracker,
    cleanup_scheduler: CleanupScheduler,
    resource_limits: ResourceLimits,
}

impl MemoryManager {
    pub fn enforce_limits(&mut self) -> Result<(), Error> {
        // Check current memory usage
        let current_usage = self.get_current_memory_usage();
        
        if current_usage > self.resource_limits.max_memory_usage {
            // Trigger cleanup procedures
            self.emergency_cleanup().await?;
            
            // Verify cleanup was effective
            let post_cleanup_usage = self.get_current_memory_usage();
            if post_cleanup_usage > self.resource_limits.max_memory_usage {
                return Err(Error::MemoryLimitExceeded);
            }
        }
        
        Ok(())
    }
    
    async fn emergency_cleanup(&mut self) -> Result<(), Error> {
        // 1. Clear pattern detection caches
        self.clear_pattern_caches();
        
        // 2. Trim sliding window histories
        self.trim_sliding_windows();
        
        // 3. Clear old warning data
        self.cleanup_old_warnings().await?;
        
        // 4. Force garbage collection
        self.force_gc();
        
        Ok(())
    }
}
```

### CPU Optimization

**Efficient Pattern Matching:**
```rust
// src/patterns/cpu_optimization.rs
pub struct CPUOptimizedMatcher {
    pattern_cache: LruCache<String, Vec<PatternDetection>>,
    fast_filters: FastFilters,
}

impl CPUOptimizedMatcher {
    pub fn detect_patterns_optimized(&mut self, content: &str) -> Vec<PatternDetection> {
        // 1. Check cache first
        if let Some(cached) = self.pattern_cache.get(content) {
            return cached.clone();
        }
        
        // 2. Apply fast filters to skip expensive patterns
        if !self.fast_filters.has_potential_patterns(content) {
            return Vec::new();
        }
        
        // 3. Run full pattern detection
        let detections = self.run_full_pattern_detection(content);
        
        // 4. Cache results for future use
        if content.len() < 10000 { // Cache only reasonable-sized content
            self.pattern_cache.put(content.to_string(), detections.clone());
        }
        
        detections
    }
}

pub struct FastFilters {
    // Pre-compiled simple patterns for quick filtering
    has_code_indicators: Regex,
    has_assumption_words: Regex,
    has_error_indicators: Regex,
}

impl FastFilters {
    pub fn has_potential_patterns(&self, content: &str) -> bool {
        // Quick checks to avoid expensive pattern matching
        self.has_code_indicators.is_match(content) ||
        self.has_assumption_words.is_match(content) ||
        self.has_error_indicators.is_match(content)
    }
}
```

## Performance Monitoring Dashboard

### Monitoring Command Interface

```bash
# Real-time performance monitoring
gibraltar-rails monitor-performance --live

# Performance summary report
gibraltar-rails performance-report --last-24h

# Resource usage analysis
gibraltar-rails analyze-resources --session SESSION_ID

# Performance alerts configuration
gibraltar-rails set-performance-alerts --memory-limit 75MB --cpu-limit 8%
```

### Performance Metrics Collection

```rust
// src/performance/metrics.rs
pub struct MetricsCollector {
    metrics_file: PathBuf,
    collection_interval: Duration,
}

#[derive(Serialize, Deserialize)]
pub struct PerformanceMetrics {
    pub timestamp: DateTime<Utc>,
    pub memory_usage_mb: f64,
    pub cpu_usage_percent: f64,
    pub active_sessions: usize,
    pub patterns_detected_per_minute: f64,
    pub warnings_generated_per_hour: f64,
    pub file_operations_per_second: f64,
}

impl MetricsCollector {
    pub async fn collect_metrics(&self) -> Result<PerformanceMetrics, Error> {
        let system_info = SystemInfo::new();
        
        Ok(PerformanceMetrics {
            timestamp: Utc::now(),
            memory_usage_mb: system_info.memory_usage() as f64 / 1_048_576.0,
            cpu_usage_percent: system_info.cpu_usage(),
            active_sessions: SessionManager::active_session_count(),
            patterns_detected_per_minute: self.calculate_pattern_rate().await?,
            warnings_generated_per_hour: self.calculate_warning_rate().await?,
            file_operations_per_second: self.calculate_io_rate().await?,
        })
    }
    
    pub async fn save_metrics(&self, metrics: &PerformanceMetrics) -> Result<(), Error> {
        let mut file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.metrics_file).await?;
            
        let json_line = serde_json::to_string(metrics)?;
        file.write_all(format!("{}\n", json_line).as_bytes()).await?;
        file.flush().await?;
        
        Ok(())
    }
}
```

### Performance Alerting

```rust
// src/performance/alerts.rs
pub struct PerformanceAlerter {
    alert_thresholds: AlertThresholds,
    alert_cooldowns: HashMap<AlertType, Instant>,
}

#[derive(Clone)]
pub struct AlertThresholds {
    pub memory_limit_mb: f64,
    pub cpu_limit_percent: f64,
    pub response_time_limit_ms: u64,
    pub pattern_detection_limit_ms: u64,
}

impl PerformanceAlerter {
    pub async fn check_and_alert(&mut self, metrics: &PerformanceMetrics) -> Result<(), Error> {
        // Check memory usage
        if metrics.memory_usage_mb > self.alert_thresholds.memory_limit_mb {
            self.send_alert(AlertType::MemoryUsage, format!(
                "High memory usage: {:.1}MB (limit: {:.1}MB)",
                metrics.memory_usage_mb,
                self.alert_thresholds.memory_limit_mb
            )).await?;
        }
        
        // Check CPU usage
        if metrics.cpu_usage_percent > self.alert_thresholds.cpu_limit_percent {
            self.send_alert(AlertType::CpuUsage, format!(
                "High CPU usage: {:.1}% (limit: {:.1}%)",
                metrics.cpu_usage_percent,
                self.alert_thresholds.cpu_limit_percent
            )).await?;
        }
        
        Ok(())
    }
    
    async fn send_alert(&mut self, alert_type: AlertType, message: String) -> Result<(), Error> {
        // Check cooldown to prevent alert spam
        if let Some(last_alert) = self.alert_cooldowns.get(&alert_type) {
            if last_alert.elapsed() < Duration::from_minutes(15) {
                return Ok(()); // Skip alert due to cooldown
            }
        }
        
        // Log alert
        eprintln!("🚨 Gibraltar-Rails Performance Alert: {}", message);
        
        // Update cooldown
        self.alert_cooldowns.insert(alert_type, Instant::now());
        
        Ok(())
    }
}
```

## Performance Validation

### Success Criteria Validation

**Automated Performance Testing:**
```rust
// src/performance/validation.rs
pub struct PerformanceValidator;

impl PerformanceValidator {
    pub async fn validate_all_requirements() -> Result<ValidationResults, Error> {
        let mut results = ValidationResults::new();
        
        // Memory usage validation
        results.memory_validation = Self::validate_memory_usage().await?;
        
        // CPU usage validation  
        results.cpu_validation = Self::validate_cpu_usage().await?;
        
        // Response time validation
        results.response_time_validation = Self::validate_response_times().await?;
        
        // Resource limits validation
        results.resource_limits_validation = Self::validate_resource_limits().await?;
        
        Ok(results)
    }
    
    async fn validate_memory_usage() -> Result<ValidationResult, Error> {
        let test_suite = PerformanceTestSuite::new();
        let memory_results = test_suite.run_memory_stress_test().await?;
        
        let passed = memory_results.peak_memory < 50_000_000; // 50MB limit
        
        Ok(ValidationResult {
            passed,
            message: if passed {
                "Memory usage within limits".to_string()
            } else {
                format!("Memory usage exceeded limit: {}MB", memory_results.peak_memory / 1_048_576)
            },
            details: Some(format!("{:?}", memory_results)),
        })
    }
}
```

This comprehensive performance monitoring system ensures Gibraltar-Rails meets its performance targets while providing visibility into resource usage and system health. The combination of real-time monitoring, automated testing, and performance optimization strategies ensures Gibraltar-Rails remains lightweight and efficient even under heavy usage.

---

**Previous**: [Deployment](deployment.md) | **Next**: *Complete - Return to [Overview](overview.md)*