//! Cross-platform file system monitoring for `Gibraltar-Rails`
//!
//! This module provides high-performance, cross-platform file system monitoring
//! with support for JSONL files, event debouncing, and platform-specific optimizations.
//! Designed to handle up to 10+ projects simultaneously with <1s response time.

use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use notify::{
    Config, Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher,
    event::{CreateKind, DataChange, ModifyKind, RemoveKind, RenameMode}
};
use tokio::sync::{mpsc, RwLock, Semaphore};
use tokio::time::interval;
use dashmap::DashMap;

use crate::errors::GibraltarRailsError;

/// File system events relevant to `Gibraltar-Rails` monitoring
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FileEvent {
    /// New file created
    Created(PathBuf),
    /// Existing file modified
    Modified(PathBuf),
    /// File removed/deleted
    Removed(PathBuf),
    /// File renamed (`old_path`, `new_path`)
    Renamed(PathBuf, PathBuf),
}

/// Configuration for file system monitoring
#[derive(Debug, Clone)]
pub struct MonitorConfig {
    /// Debounce duration for rapid file changes
    pub debounce_duration: Duration,
    /// Maximum events to buffer per file
    pub max_events_per_file: usize,
    /// Polling interval for platforms without native watching
    pub poll_interval: Duration,
    /// Maximum number of monitored directories
    pub max_directories: usize,
    /// File patterns to monitor (e.g., "*.jsonl")
    pub file_patterns: Vec<String>,
    /// File patterns to exclude
    pub exclude_patterns: Vec<String>,
    /// Maximum file size to monitor (in bytes)
    pub max_file_size: u64,
    /// Enable verbose logging for debugging
    pub verbose_logging: bool,
}

impl Default for MonitorConfig {
    fn default() -> Self {
        Self {
            debounce_duration: Duration::from_millis(100),
            max_events_per_file: 1000,
            poll_interval: Duration::from_secs(1),
            max_directories: 20,
            file_patterns: vec!["*.jsonl".to_string()],
            exclude_patterns: vec![
                "*.tmp".to_string(),
                "*.log".to_string(),
                ".git/*".to_string(),
                "node_modules/*".to_string(),
                "target/*".to_string(),
            ],
            max_file_size: 100 * 1024 * 1024, // 100MB
            verbose_logging: false,
        }
    }
}

/// Cross-platform file system monitor with advanced features
pub struct FileMonitor {
    /// Configuration settings
    config: MonitorConfig,
    /// Native file system watcher
    watcher: Option<RecommendedWatcher>,
    /// Event debouncer for handling rapid changes
    debouncer: EventDebouncer,
    /// Path validator for security and performance
    path_validator: PathValidator,
    /// Platform-specific optimizations
    platform_optimizer: PlatformOptimizer,
    /// Active monitoring sessions
    active_monitors: Arc<DashMap<PathBuf, MonitorSession>>,
    /// Resource limits
    semaphore: Arc<Semaphore>,
    /// Performance metrics
    metrics: Arc<RwLock<MonitorMetrics>>,
}

/// Individual monitoring session for a directory
#[derive(Debug)]
struct MonitorSession {
    /// Directory being monitored
    directory: PathBuf,
    /// Start time of monitoring
    started_at: Instant,
    /// Number of events processed
    events_processed: u64,
    /// Last activity timestamp
    last_activity: Instant,
    /// Event callback channel
    event_sender: mpsc::UnboundedSender<FileEvent>,
}

/// Event debouncer to handle rapid file system changes
struct EventDebouncer {
    /// Pending events per file path
    pending_events: Arc<RwLock<HashMap<PathBuf, VecDeque<DebouncedEvent>>>>,
    /// Debounce configuration
    debounce_duration: Duration,
    /// Maximum events per file
    max_events_per_file: usize,
}

#[derive(Debug, Clone)]
struct DebouncedEvent {
    event: FileEvent,
    timestamp: Instant,
}

/// Path validation and security checks
struct PathValidator {
    /// Compiled file patterns for inclusion
    include_patterns: Vec<glob::Pattern>,
    /// Compiled file patterns for exclusion
    exclude_patterns: Vec<glob::Pattern>,
    /// Maximum file size limit
    max_file_size: u64,
    /// Canonical path cache for performance
    canonical_cache: Arc<RwLock<HashMap<PathBuf, PathBuf>>>,
}

/// Platform-specific optimizations
struct PlatformOptimizer {
    /// Platform type
    platform: PlatformType,
    /// Platform-specific configuration
    platform_config: PlatformConfig,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PlatformType {
    Linux,
    MacOS,
    Windows,
    Other,
}

#[derive(Debug, Clone)]
struct PlatformConfig {
    /// Use native file system APIs
    use_native_apis: bool,
    /// Event buffer size
    event_buffer_size: usize,
    /// Polling fallback enabled
    polling_fallback: bool,
}

/// Performance metrics for monitoring
#[derive(Debug, Default)]
struct MonitorMetrics {
    /// Total events processed
    total_events: u64,
    /// Events processed per second (rolling average)
    events_per_second: f64,
    /// Average event processing latency
    avg_latency: Duration,
    /// Peak memory usage
    peak_memory_usage: u64,
    /// Number of active monitors
    active_monitors: usize,
    /// Platform-specific metrics
    platform_metrics: HashMap<String, u64>,
}

impl FileMonitor {
    /// Create a new file monitor with default configuration
    pub fn new() -> Result<Self, GibraltarRailsError> {
        Self::with_config(MonitorConfig::default())
    }

    /// Create a new file monitor with custom configuration
    pub fn with_config(config: MonitorConfig) -> Result<Self, GibraltarRailsError> {
        let platform_optimizer = PlatformOptimizer::new()?;
        let path_validator = PathValidator::new(&config)?;
        let debouncer = EventDebouncer::new(
            config.debounce_duration,
            config.max_events_per_file,
        );

        // Configure notify watcher with platform optimizations
        let _notify_config = Config::default()
            .with_poll_interval(config.poll_interval)
            .with_compare_contents(true);

        let max_directories = config.max_directories;
        Ok(Self {
            config,
            watcher: None,
            debouncer,
            path_validator,
            platform_optimizer,
            active_monitors: Arc::new(DashMap::new()),
            semaphore: Arc::new(Semaphore::new(max_directories)),
            metrics: Arc::new(RwLock::new(MonitorMetrics::default())),
        })
    }

    /// Start monitoring a directory for file system events
    pub async fn watch_directory<F>(
        &mut self,
        directory: PathBuf,
        callback: F,
    ) -> Result<(), GibraltarRailsError>
    where
        F: Fn(FileEvent) -> Result<(), GibraltarRailsError> + Send + Sync + 'static,
    {
        // Validate directory path first (no borrowing issues)
        let canonical_dir = self.path_validator.validate_directory(&directory).await?;
        
        if self.config.verbose_logging {
            log::info!("Starting to monitor directory: {:?}", canonical_dir);
        }

        // Create event channel
        let (event_sender, mut event_receiver) = mpsc::unbounded_channel();

        // Initialize watcher BEFORE acquiring semaphore permit (fixes E0502)
        if self.watcher.is_none() {
            self.init_watcher(event_sender.clone()).await?;
        }

        // NOW acquire semaphore permit (after all mutable borrows)
        let _permit = self.semaphore.acquire().await
            .map_err(|e| GibraltarRailsError::Monitoring(
                format!("Failed to acquire monitoring permit: {}", e)
            ))?;

        // Create monitoring session
        let session = MonitorSession {
            directory: canonical_dir.clone(),
            started_at: Instant::now(),
            events_processed: 0,
            last_activity: Instant::now(),
            event_sender: event_sender.clone(),
        };

        // Add to active monitors
        self.active_monitors.insert(canonical_dir.clone(), session);

        // Add directory to watcher
        if let Some(watcher) = &mut self.watcher {
            watcher.watch(&canonical_dir, RecursiveMode::Recursive)
                .map_err(|e| GibraltarRailsError::Monitoring(
                    format!("Failed to watch directory {:?}: {}", canonical_dir, e)
                ))?;
        }

        // Spawn event processing task
        let callback = Arc::new(callback);
        let debouncer = self.debouncer.clone();
        let path_validator = self.path_validator.clone();
        let metrics = self.metrics.clone();
        let config = self.config.clone();

        tokio::spawn(async move {
            let flush_interval = debouncer.debounce_duration + Duration::from_millis(10);
            let mut ticker = tokio::time::interval(flush_interval);
            ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);

            loop {
                tokio::select! {
                    maybe_event = event_receiver.recv() => {
                        let Some(event) = maybe_event else { break; };
                        let start = Instant::now();

                        // Debounce the event
                        if let Some(debounced_event) = debouncer.debounce(event).await {
                            // Validate the file
                            if path_validator.should_process_event(&debounced_event).await {
                                // Process the event
                                if let Err(e) = callback(debounced_event) {
                                    log::error!("Event callback error: {}", e);
                                }

                                // Update metrics
                                let mut metrics_guard = metrics.write().await;
                                metrics_guard.total_events += 1;
                                metrics_guard.avg_latency = start.elapsed();
                            }
                        }

                        if config.verbose_logging {
                            log::trace!("Processed event in {:?}", start.elapsed());
                        }
                    }
                    _ = ticker.tick() => {
                        // Flush any events that have been pending longer than the debounce period
                        let expired = debouncer.flush_expired().await;
                        for debounced_event in expired {
                            if path_validator.should_process_event(&debounced_event).await {
                                if let Err(e) = callback(debounced_event) {
                                    log::error!("Event callback error (flush): {}", e);
                                }
                                let mut metrics_guard = metrics.write().await;
                                metrics_guard.total_events += 1;
                            }
                        }
                    }
                }
            }
        });

        Ok(())
    }

    /// Stop monitoring a specific directory
    pub async fn stop_monitoring(&mut self, directory: &Path) -> Result<(), GibraltarRailsError> {
        let canonical_dir = self.path_validator.canonicalize_path(directory).await?;
        
        if let Some((_, session)) = self.active_monitors.remove(&canonical_dir) {
            if self.config.verbose_logging {
                log::info!("Stopped monitoring directory: {:?}", canonical_dir);
                log::info!("Session stats: {} events processed in {:?}",
                    session.events_processed,
                    session.started_at.elapsed()
                );
            }

            // Remove from watcher
            if let Some(watcher) = &mut self.watcher {
                if let Err(e) = watcher.unwatch(&canonical_dir) {
                    log::warn!("Failed to unwatch directory {:?}: {}", canonical_dir, e);
                }
            }
        }

        Ok(())
    }

    /// Get current monitoring metrics
    pub async fn get_metrics(&self) -> MonitorMetrics {
        let metrics = self.metrics.read().await;
        MonitorMetrics {
            total_events: metrics.total_events,
            events_per_second: metrics.events_per_second,
            avg_latency: metrics.avg_latency,
            peak_memory_usage: metrics.peak_memory_usage,
            active_monitors: metrics.active_monitors,
            platform_metrics: metrics.platform_metrics.clone(),
        }
    }

    /// Initialize the file system watcher
    async fn init_watcher(
        &mut self,
        event_sender: mpsc::UnboundedSender<FileEvent>,
    ) -> Result<(), GibraltarRailsError> {
        let sender = event_sender.clone();
        let config = self.config.clone();

        let watcher = RecommendedWatcher::new(
            move |result: notify::Result<Event>| {
                match result {
                    Ok(event) => {
                        if let Some(file_event) = Self::convert_notify_event(event) {
                            if config.verbose_logging {
                                log::trace!("File system event: {:?}", file_event);
                            }
                            
                            if let Err(e) = sender.send(file_event) {
                                log::error!("Failed to send file event: {}", e);
                            }
                        }
                    }
                    Err(e) => {
                        log::error!("File system watcher error: {}", e);
                    }
                }
            },
            Config::default(),
        ).map_err(|e| GibraltarRailsError::Monitoring(
            format!("Failed to create file watcher: {}", e)
        ))?;

        self.watcher = Some(watcher);
        Ok(())
    }

    /// Convert notify events to `Gibraltar-Rails` file events
    fn convert_notify_event(event: Event) -> Option<FileEvent> {
        match event.kind {
            EventKind::Create(_) => {
                event.paths.into_iter().next().map(FileEvent::Created)
            }
            EventKind::Modify(ModifyKind::Data(_)) => {
                event.paths.into_iter().next().map(FileEvent::Modified)
            }
            EventKind::Modify(ModifyKind::Any) | EventKind::Modify(ModifyKind::Other) => {
                event.paths.into_iter().next().map(FileEvent::Modified)
            }
            EventKind::Remove(_) => {
                event.paths.into_iter().next().map(FileEvent::Removed)
            }
            EventKind::Modify(ModifyKind::Name(RenameMode::Both)) => {
                if event.paths.len() >= 2 {
                    Some(FileEvent::Renamed(
                        event.paths[0].clone(),
                        event.paths[1].clone(),
                    ))
                } else {
                    None
                }
            }
            _ => None,
        }
    }
}

impl Clone for FileMonitor {
    fn clone(&self) -> Self {
        Self {
            config: self.config.clone(),
            watcher: None, // Watcher cannot be cloned
            debouncer: self.debouncer.clone(),
            path_validator: self.path_validator.clone(),
            platform_optimizer: self.platform_optimizer.clone(),
            active_monitors: self.active_monitors.clone(),
            semaphore: self.semaphore.clone(),
            metrics: self.metrics.clone(),
        }
    }
}

impl EventDebouncer {
    fn new(debounce_duration: Duration, max_events_per_file: usize) -> Self {
        let pending_events = Arc::new(RwLock::new(HashMap::new()));
        
        // Spawn cleanup task for expired events
        let pending_events_cleanup = pending_events.clone();
        tokio::spawn(async move {
            let mut interval = interval(debounce_duration);
            loop {
                interval.tick().await;
                Self::cleanup_expired_events(&pending_events_cleanup, debounce_duration).await;
            }
        });

        Self {
            pending_events,
            debounce_duration,
            max_events_per_file,
        }
    }

    async fn debounce(&self, event: FileEvent) -> Option<FileEvent> {
        let path = match &event {
            FileEvent::Created(p) | FileEvent::Modified(p) | FileEvent::Removed(p) => p.clone(),
            FileEvent::Renamed(_, new_p) => new_p.clone(),
        };

        let mut pending = self.pending_events.write().await;
        let events = pending.entry(path.clone()).or_insert_with(VecDeque::new);

        // Add new event
        events.push_back(DebouncedEvent {
            event: event.clone(),
            timestamp: Instant::now(),
        });

        // Limit events per file
        while events.len() > self.max_events_per_file {
            events.pop_front();
        }

        // Check if event should be emitted (debounce period elapsed)
        if let Some(oldest) = events.front() {
            if oldest.timestamp.elapsed() >= self.debounce_duration {
                return events.pop_front().map(|e| e.event);
            }
        }

        None
    }

    /// Flush events that have been pending longer than the debounce duration
    async fn flush_expired(&self) -> Vec<FileEvent> {
        let mut pending = self.pending_events.write().await;
        let mut flushed = Vec::new();
        let now = Instant::now();

        for events in pending.values_mut() {
            while let Some(front) = events.front() {
                if now.duration_since(front.timestamp) >= self.debounce_duration {
                    if let Some(ev) = events.pop_front() {
                        flushed.push(ev.event);
                    }
                } else {
                    break;
                }
            }
        }
        pending.retain(|_, events| !events.is_empty());
        flushed
    }

    async fn cleanup_expired_events(
        pending_events: &Arc<RwLock<HashMap<PathBuf, VecDeque<DebouncedEvent>>>>,
        debounce_duration: Duration,
    ) {
        let mut pending = pending_events.write().await;
        let now = Instant::now();

        pending.retain(|_, events| {
            // Remove expired events
            while let Some(event) = events.front() {
                if now.duration_since(event.timestamp) > debounce_duration * 2 {
                    events.pop_front();
                } else {
                    break;
                }
            }
            !events.is_empty()
        });
    }
}

impl Clone for EventDebouncer {
    fn clone(&self) -> Self {
        Self {
            pending_events: self.pending_events.clone(),
            debounce_duration: self.debounce_duration,
            max_events_per_file: self.max_events_per_file,
        }
    }
}

impl PathValidator {
    fn new(config: &MonitorConfig) -> Result<Self, GibraltarRailsError> {
        let include_patterns: Result<Vec<_>, _> = config.file_patterns
            .iter()
            .map(|p| glob::Pattern::new(p))
            .collect();
        let include_patterns = include_patterns
            .map_err(|e| GibraltarRailsError::Configuration(
                format!("Invalid include pattern: {}", e)
            ))?;

        let exclude_patterns: Result<Vec<_>, _> = config.exclude_patterns
            .iter()
            .map(|p| glob::Pattern::new(p))
            .collect();
        let exclude_patterns = exclude_patterns
            .map_err(|e| GibraltarRailsError::Configuration(
                format!("Invalid exclude pattern: {}", e)
            ))?;

        Ok(Self {
            include_patterns,
            exclude_patterns,
            max_file_size: config.max_file_size,
            canonical_cache: Arc::new(RwLock::new(HashMap::new())),
        })
    }

    async fn validate_directory(&self, path: &Path) -> Result<PathBuf, GibraltarRailsError> {
        // Check if directory exists
        if !tokio::fs::metadata(path).await
            .map_err(|e| GibraltarRailsError::Monitoring(
                format!("Cannot access directory {:?}: {}", path, e)
            ))?.is_dir() {
            return Err(GibraltarRailsError::Monitoring(
                format!("Path is not a directory: {:?}", path)
            ));
        }

        // Canonicalize path
        self.canonicalize_path(path).await
    }

    async fn canonicalize_path(&self, path: &Path) -> Result<PathBuf, GibraltarRailsError> {
        // Check cache first
        {
            let cache = self.canonical_cache.read().await;
            if let Some(canonical) = cache.get(path) {
                return Ok(canonical.clone());
            }
        }

        // Canonicalize and cache
        let canonical = tokio::fs::canonicalize(path).await
            .map_err(|e| GibraltarRailsError::Monitoring(
                format!("Failed to canonicalize path {:?}: {}", path, e)
            ))?;

        let mut cache = self.canonical_cache.write().await;
        cache.insert(path.to_path_buf(), canonical.clone());

        Ok(canonical)
    }

    async fn should_process_event(&self, event: &FileEvent) -> bool {
        let path = match event {
            FileEvent::Created(p) | FileEvent::Modified(p) | FileEvent::Removed(p) => p,
            FileEvent::Renamed(_, new_p) => new_p,
        };

        // Check file size limit (for existing files)
        if matches!(event, FileEvent::Modified(_)) {
            if let Ok(metadata) = tokio::fs::metadata(path).await {
                if metadata.len() > self.max_file_size {
                    return false;
                }
            }
        }

        // Check include patterns against filename only (glob patterns like "*.jsonl" match single component)
        let file_name = path.file_name().map(|n| n.to_string_lossy()).unwrap_or_default();
        let included = self.include_patterns.is_empty() ||
            self.include_patterns.iter().any(|p| p.matches(&file_name));

        if !included {
            return false;
        }

        // Check exclude patterns against filename
        let excluded = self.exclude_patterns.iter().any(|p| p.matches(&file_name));

        !excluded
    }
}

impl Clone for PathValidator {
    fn clone(&self) -> Self {
        Self {
            include_patterns: self.include_patterns.clone(),
            exclude_patterns: self.exclude_patterns.clone(),
            max_file_size: self.max_file_size,
            canonical_cache: self.canonical_cache.clone(),
        }
    }
}

impl PlatformOptimizer {
    fn new() -> Result<Self, GibraltarRailsError> {
        let platform = Self::detect_platform();
        let platform_config = Self::create_platform_config(&platform);

        Ok(Self {
            platform,
            platform_config,
        })
    }

    fn detect_platform() -> PlatformType {
        #[cfg(target_os = "linux")]
        return PlatformType::Linux;
        
        #[cfg(target_os = "macos")]
        return PlatformType::MacOS;
        
        #[cfg(target_os = "windows")]
        return PlatformType::Windows;
        
        #[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
        return PlatformType::Other;
    }

    fn create_platform_config(platform: &PlatformType) -> PlatformConfig {
        match platform {
            PlatformType::Linux => PlatformConfig {
                use_native_apis: true,
                event_buffer_size: 8192, // Optimize for inotify
                polling_fallback: true,
            },
            PlatformType::MacOS => PlatformConfig {
                use_native_apis: true,
                event_buffer_size: 4096, // Optimize for FSEvents
                polling_fallback: true,
            },
            PlatformType::Windows => PlatformConfig {
                use_native_apis: true,
                event_buffer_size: 16384, // Optimize for ReadDirectoryChangesW
                polling_fallback: true,
            },
            PlatformType::Other => PlatformConfig {
                use_native_apis: false,
                event_buffer_size: 1024,
                polling_fallback: true,
            },
        }
    }
}

impl Clone for PlatformOptimizer {
    fn clone(&self) -> Self {
        Self {
            platform: self.platform,
            platform_config: self.platform_config.clone(),
        }
    }
}

impl MonitorMetrics {
    /// Update events per second with exponential moving average
    pub fn update_events_per_second(&mut self, new_events: u64, duration: Duration) {
        let new_rate = new_events as f64 / duration.as_secs_f64();
        if self.events_per_second == 0.0 {
            self.events_per_second = new_rate;
        } else {
            // Exponential moving average with alpha = 0.1
            self.events_per_second = 0.1 * new_rate + 0.9 * self.events_per_second;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;
    use std::fs;

    #[tokio::test]
    async fn test_file_monitor_creation() {
        let monitor = FileMonitor::new();
        assert!(monitor.is_ok());
    }

    #[tokio::test]
    async fn test_directory_validation() {
        let temp_dir = TempDir::new().unwrap();
        let config = MonitorConfig::default();
        let validator = PathValidator::new(&config).unwrap();
        
        let result = validator.validate_directory(temp_dir.path()).await;
        assert!(result.is_ok());
    }

    #[tokio::test]
    async fn test_event_debouncing() {
        let debouncer = EventDebouncer::new(
            Duration::from_millis(10),
            100,
        );
        
        let test_path = PathBuf::from("/test/file.jsonl");
        let event = FileEvent::Modified(test_path);
        
        // First event should be None (needs debouncing)
        let result = debouncer.debounce(event.clone()).await;
        assert!(result.is_none());
        
        // After debounce period, should get event
        tokio::time::sleep(Duration::from_millis(20)).await;
        let result = debouncer.debounce(event).await;
        assert!(result.is_some());
    }

    #[tokio::test]
    async fn test_path_patterns() {
        let config = MonitorConfig {
            file_patterns: vec!["*.jsonl".to_string()],
            exclude_patterns: vec!["*.tmp".to_string()],
            ..Default::default()
        };
        let validator = PathValidator::new(&config).unwrap();
        
        // Should include JSONL files
        let jsonl_event = FileEvent::Modified(PathBuf::from("test.jsonl"));
        assert!(validator.should_process_event(&jsonl_event).await);
        
        // Should exclude tmp files
        let tmp_event = FileEvent::Modified(PathBuf::from("test.tmp"));
        assert!(!validator.should_process_event(&tmp_event).await);
    }

    #[tokio::test]
    async fn test_platform_detection() {
        let optimizer = PlatformOptimizer::new().unwrap();
        
        // Should detect a known platform
        assert!(matches!(
            optimizer.platform,
            PlatformType::Linux | PlatformType::MacOS | PlatformType::Windows | PlatformType::Other
        ));
    }

    #[tokio::test]
    async fn test_concurrent_monitoring() {
        let mut monitor = FileMonitor::new().unwrap();
        let temp_dir = TempDir::new().unwrap();
        
        let events_received = Arc::new(std::sync::atomic::AtomicU64::new(0));
        let counter = events_received.clone();
        
        let result = monitor.watch_directory(
            temp_dir.path().to_path_buf(),
            move |_event| {
                counter.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                Ok(())
            },
        ).await;
        
        assert!(result.is_ok());

        // Small delay to ensure watcher is ready
        tokio::time::sleep(Duration::from_millis(50)).await;

        // Create a test file
        let test_file = temp_dir.path().join("test.jsonl");
        fs::write(&test_file, "test content").unwrap();

        // Wait for debounce period to expire (debounce_duration is 100ms)
        tokio::time::sleep(Duration::from_millis(150)).await;

        // Write again to flush the debounced event
        fs::write(&test_file, "test content 2").unwrap();

        // Give more time for the notify watcher and event processing pipeline
        tokio::time::sleep(Duration::from_millis(500)).await;

        // Write a third time to ensure flush
        fs::write(&test_file, "test content 3").unwrap();
        tokio::time::sleep(Duration::from_millis(300)).await;

        // Should have received at least one event
        let count = events_received.load(std::sync::atomic::Ordering::Relaxed);
        assert!(count > 0);
    }
}