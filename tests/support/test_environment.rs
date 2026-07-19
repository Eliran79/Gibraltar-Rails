//! Test Environment Management for Gibraltar-Rails Integration Tests
//!
//! Provides a comprehensive test environment that manages:
//! - Temporary directories and file systems
//! - Mock Claude Code services
//! - Resource monitoring and validation
//! - Cross-platform compatibility testing

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::fs;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::Command as TokioCommand;
use tokio::sync::{Mutex, RwLock};
use tempfile::TempDir;
use serde_json::Value;

use gibraltar_rails::streaming::parser::SessionEntry;
use gibraltar_rails::patterns::{PatternType, PatternWarning};

/// Comprehensive test environment for Gibraltar-Rails integration testing
pub struct TestEnvironment {
    /// Temporary directory for test files
    temp_dir: TempDir,
    /// Path to Gibraltar-Rails binary for CLI testing
    gibraltar_rails_binary: PathBuf,
    /// Mock Claude Code service instance
    mock_claude: Arc<MockClaude>,
    /// Resource monitor for tracking memory and CPU usage
    resource_monitor: Arc<ResourceMonitor>,
    /// Configuration for this test environment
    config: TestEnvironmentConfig,
    /// Running processes (for cleanup)
    processes: Arc<Mutex<Vec<tokio::process::Child>>>,
}

impl TestEnvironment {
    /// Create a new test environment
    pub async fn new() -> Self {
        Self::with_config(TestEnvironmentConfig::default()).await
    }
    
    /// Create test environment with specific configuration
    pub async fn with_config(config: TestEnvironmentConfig) -> Self {
        let temp_dir = TempDir::new().expect("Failed to create temp directory");
        
        // Find Gibraltar-Rails binary
        let gibraltar_rails_binary = Self::find_gibraltar_rails_binary()
            .expect("Gibraltar-Rails binary not found. Run 'cargo build' first.");
        
        // Initialize mock Claude Code service
        let mock_claude = Arc::new(MockClaude::new().await);
        
        // Initialize resource monitor
        let resource_monitor = Arc::new(ResourceMonitor::new());
        
        let env = Self {
            temp_dir,
            gibraltar_rails_binary,
            mock_claude,
            resource_monitor,
            config,
            processes: Arc::new(Mutex::new(Vec::new())),
        };
        
        // Setup test environment
        env.setup().await.expect("Failed to setup test environment");
        
        env
    }
    
    /// Get the project directory path (temp directory for tests)
    pub fn project_dir(&self) -> &Path {
        self.temp_dir.path()
    }
    
    /// Get the temporary directory
    pub fn temp_dir(&self) -> &Path {
        self.temp_dir.path()
    }
    
    /// Run a Gibraltar-Rails CLI command
    pub async fn run_command(&self, args: &[&str]) -> CommandResult {
        let start_time = Instant::now();
        
        let mut cmd = TokioCommand::new(&self.gibraltar_rails_binary);
        cmd.args(&args[1..]) // Skip "gibraltar-rails"
            .current_dir(self.project_dir())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        
        // Set environment variables
        cmd.env("CLAUDERAILS_PROJECT_PATH", self.project_dir());
        cmd.env("CLAUDERAILS_LOG_LEVEL", "debug");
        cmd.env("RUST_LOG", "debug");
        
        let output = cmd.output().await.expect("Failed to execute command");
        
        CommandResult {
            exit_code: output.status.code().unwrap_or(-1),
            stdout: String::from_utf8_lossy(&output.stdout).to_string(),
            stderr: String::from_utf8_lossy(&output.stderr).to_string(),
            execution_time: start_time.elapsed(),
            is_success: output.status.success(),
        }
    }
    
    /// Run a command in the background (non-blocking)
    pub async fn run_command_background(&self, args: &[&str]) -> Result<BackgroundProcess, Box<dyn std::error::Error>> {
        let mut cmd = TokioCommand::new(&self.gibraltar_rails_binary);
        cmd.args(&args[1..])
            .current_dir(self.project_dir())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .stdin(Stdio::null());
        
        cmd.env("CLAUDERAILS_PROJECT_PATH", self.project_dir());
        cmd.env("CLAUDERAILS_LOG_LEVEL", "debug");
        
        let mut child = cmd.spawn()?;
        let pid = child.id();
        
        // Store process for cleanup
        let mut processes = self.processes.lock().await;
        processes.push(child);
        
        Ok(BackgroundProcess {
            pid,
            start_time: Instant::now(),
        })
    }
    
    /// Check if Gibraltar-Rails service is running
    pub async fn service_is_running(&self) -> bool {
        let result = self.run_command(&["gibraltar-rails", "status"]).await;
        result.is_success && result.stdout.contains("Status: Running")
    }
    
    /// Check if configuration file exists
    pub fn config_exists(&self) -> bool {
        self.project_dir().join(".claude").join("gibraltar-rails-config.json").exists()
    }
    
    /// Write JSONL data to a temporary file
    pub async fn write_jsonl_data(&self, entries: &[SessionEntry]) -> PathBuf {
        self.write_jsonl_data_with_name(entries, "test_session.jsonl").await
    }
    
    /// Write JSONL data to a file with specific name
    pub async fn write_jsonl_data_with_name(&self, entries: &[SessionEntry], filename: &str) -> PathBuf {
        let file_path = self.temp_dir.path().join(filename);
        
        let mut content = String::new();
        for entry in entries {
            content.push_str(&serde_json::to_string(entry).expect("Failed to serialize entry"));
            content.push('\n');
        }
        
        fs::write(&file_path, content).await.expect("Failed to write JSONL file");
        file_path
    }
    
    /// Write raw string lines to a file
    pub async fn write_raw_lines_to_path(&self, lines: &[String], path: &Path) {
        let mut content = String::new();
        for line in lines {
            content.push_str(line);
            content.push('\n');
        }
        
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).await.expect("Failed to create parent directories");
        }
        
        fs::write(path, content).await.expect("Failed to write raw lines");
    }
    
    /// Append JSONL data to existing file
    pub async fn append_jsonl_to_path(&self, lines: &[&str], path: &Path) {
        let mut content = String::new();
        for line in lines {
            content.push_str(line);
            content.push('\n');
        }
        
        let mut file = fs::OpenOptions::new()
            .append(true)
            .create(true)
            .open(path)
            .await
            .expect("Failed to open file for append");
        
        file.write_all(content.as_bytes()).await.expect("Failed to append data");
        file.sync_all().await.expect("Failed to sync file");
    }
    
    /// Create a test file at specific path
    pub async fn create_test_file_at_path(&self, path: &Path) -> Result<PathBuf, std::io::Error> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).await?;
        }
        
        fs::write(path, "test content").await?;
        Ok(path.to_path_buf())
    }
    
    /// Create a test file in temp directory
    pub async fn create_test_file(&self, filename: &str) -> PathBuf {
        let path = self.temp_dir.path().join(filename);
        self.create_test_file_at_path(&path).await.expect("Failed to create test file");
        path
    }
    
    /// Simulate slow file operations (for network filesystem testing)
    pub async fn create_slow_file(&self, filename: &str) -> PathBuf {
        let path = self.temp_dir.path().join(filename);
        fs::write(&path, "slow file content").await.expect("Failed to create slow file");
        path
    }
    
    /// Simulate slow file append operations
    pub async fn slow_append_to_file(&self, path: &Path, content: &str) {
        tokio::time::sleep(Duration::from_millis(50)).await; // Simulate network delay
        
        let mut file = fs::OpenOptions::new()
            .append(true)
            .create(true)
            .open(path)
            .await
            .expect("Failed to open file for slow append");
        
        file.write_all(content.as_bytes()).await.expect("Failed to append data");
        file.write_all(b"\n").await.expect("Failed to append newline");
        file.sync_all().await.expect("Failed to sync file");
        
        tokio::time::sleep(Duration::from_millis(50)).await; // Simulate sync delay
    }
    
    /// Get current memory usage of the test process
    pub fn get_memory_usage(&self) -> u64 {
        self.resource_monitor.get_current_memory_usage()
    }
    
    /// Start resource monitoring
    pub async fn start_resource_monitoring(&self) -> ResourceMonitorHandle {
        self.resource_monitor.start_monitoring().await
    }
    
    /// Get mock Claude Code service
    pub fn mock_claude(&self) -> Arc<MockClaude> {
        self.mock_claude.clone()
    }
    
    async fn setup(&self) -> Result<(), Box<dyn std::error::Error>> {
        // Create .claude directory
        let claude_dir = self.project_dir().join(".claude");
        fs::create_dir_all(&claude_dir).await?;
        
        // Create sessions directory
        let sessions_dir = claude_dir.join("sessions");
        fs::create_dir_all(&sessions_dir).await?;
        
        Ok(())
    }
    
    fn find_gibraltar_rails_binary() -> Option<PathBuf> {
        // Try debug build first
        let debug_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join("debug")
            .join("gibraltar-rails");
        
        if debug_path.exists() {
            return Some(debug_path);
        }
        
        // Try release build
        let release_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join("release")
            .join("gibraltar-rails");
        
        if release_path.exists() {
            return Some(release_path);
        }
        
        // Try PATH
        if let Ok(output) = Command::new("which").arg("gibraltar-rails").output() {
            if output.status.success() {
                let path_str = String::from_utf8_lossy(&output.stdout).trim().to_string();
                let path = PathBuf::from(path_str);
                if path.exists() {
                    return Some(path);
                }
            }
        }
        
        None
    }
}

impl Drop for TestEnvironment {
    fn drop(&mut self) {
        // Clean up any background processes
        let processes = self.processes.clone();
        tokio::spawn(async move {
            let mut procs = processes.lock().await;
            for mut process in procs.drain(..) {
                let _ = process.kill().await;
            }
        });
    }
}

/// Result of running a CLI command
#[derive(Debug, Clone)]
pub struct CommandResult {
    pub exit_code: i32,
    pub stdout: String,
    pub stderr: String,
    pub execution_time: Duration,
    pub is_success: bool,
}

impl CommandResult {
    pub fn assert_success(&self) {
        assert!(self.is_success, 
            "Command failed with exit code {}\nStdout: {}\nStderr: {}", 
            self.exit_code, self.stdout, self.stderr);
    }
    
    pub fn assert_failure(&self) {
        assert!(!self.is_success,
            "Command unexpectedly succeeded\nStdout: {}\nStderr: {}", 
            self.stdout, self.stderr);
    }
}

/// Handle to a background process
#[derive(Debug)]
pub struct BackgroundProcess {
    pub pid: Option<u32>,
    pub start_time: Instant,
}

/// Configuration for test environment
#[derive(Debug, Clone)]
pub struct TestEnvironmentConfig {
    pub max_memory_mb: u64,
    pub max_cpu_percent: u8,
    pub timeout_seconds: u64,
    pub platform_specific: bool,
    pub enable_resource_monitoring: bool,
}

impl Default for TestEnvironmentConfig {
    fn default() -> Self {
        Self {
            max_memory_mb: 100,
            max_cpu_percent: 20,
            timeout_seconds: 300,
            platform_specific: true,
            enable_resource_monitoring: true,
        }
    }
}

/// Mock Claude Code service for testing hook integration
pub struct MockClaude {
    /// Installation directory (temporary)
    installation_dir: TempDir,
    /// Active sessions
    sessions: Arc<RwLock<HashMap<String, MockSession>>>,
    /// Received notifications
    notifications: Arc<Mutex<Vec<PatternWarning>>>,
    /// Hook files installed
    installed_hooks: Arc<Mutex<HashMap<String, PathBuf>>>,
}

impl MockClaude {
    pub async fn new() -> Self {
        let installation_dir = TempDir::new().expect("Failed to create mock Claude installation dir");
        
        Self {
            installation_dir,
            sessions: Arc::new(RwLock::new(HashMap::new())),
            notifications: Arc::new(Mutex::new(Vec::new())),
            installed_hooks: Arc::new(Mutex::new(HashMap::new())),
        }
    }
    
    /// Get the mock Claude Code installation path
    pub fn installation_path(&self) -> String {
        self.installation_dir.path().to_string_lossy().to_string()
    }
    
    /// Simulate session start
    pub async fn start_session(&self, session_id: &str) {
        let session = MockSession {
            id: session_id.to_string(),
            start_time: Instant::now(),
            entries: Vec::new(),
            session_file: self.installation_dir.path()
                .join("sessions")
                .join(format!("{}.jsonl", session_id)),
        };
        
        // Create sessions directory
        fs::create_dir_all(self.installation_dir.path().join("sessions")).await
            .expect("Failed to create sessions directory");
        
        // Create session file
        fs::write(&session.session_file, "").await
            .expect("Failed to create session file");
        
        let mut sessions = self.sessions.write().await;
        sessions.insert(session_id.to_string(), session);
        
        // Trigger session start hook if installed
        self.trigger_hook("session_start", &format!("session_id={}", session_id)).await;
    }
    
    /// Simulate session end
    pub async fn end_session(&self, session_id: &str) {
        let mut sessions = self.sessions.write().await;
        if sessions.remove(session_id).is_some() {
            // Trigger session end hook if installed
            self.trigger_hook("session_end", &format!("session_id={}", session_id)).await;
        }
    }
    
    /// Write a session entry to the session file
    pub async fn write_session_entry(&self, entry: &SessionEntry) {
        let sessions = self.sessions.read().await;
        if let Some(session) = sessions.get(&entry.session_id) {
            let entry_json = serde_json::to_string(entry).expect("Failed to serialize entry");
            
            let mut file = fs::OpenOptions::new()
                .append(true)
                .create(true)
                .open(&session.session_file)
                .await
                .expect("Failed to open session file");
            
            file.write_all(entry_json.as_bytes()).await.expect("Failed to write entry");
            file.write_all(b"\n").await.expect("Failed to write newline");
            file.sync_all().await.expect("Failed to sync session file");
        }
    }
    
    /// Check if a hook is installed
    pub async fn hook_exists(&self, hook_name: &str) -> bool {
        let hooks = self.installed_hooks.lock().await;
        hooks.contains_key(hook_name)
    }
    
    /// Simulate pattern detection notification
    pub async fn simulate_pattern_detection(&self, warning: PatternWarning) {
        let mut notifications = self.notifications.lock().await;
        notifications.push(warning);
        
        // Trigger notification hook
        self.trigger_hook("notification", "pattern_detected").await;
    }
    
    /// Check if notifications were received
    pub async fn notification_received(&self) -> bool {
        let notifications = self.notifications.lock().await;
        !notifications.is_empty()
    }
    
    /// Get count of received notifications
    pub async fn notifications_received(&self) -> usize {
        let notifications = self.notifications.lock().await;
        notifications.len()
    }
    
    /// Manually trigger a hook
    pub async fn trigger_hook(&self, hook_name: &str, data: &str) {
        let hooks = self.installed_hooks.lock().await;
        if let Some(hook_path) = hooks.get(hook_name) {
            // Execute hook script
            let _output = TokioCommand::new(hook_path)
                .arg(data)
                .output()
                .await
                .expect("Failed to execute hook");
        }
    }
    
    /// Simulate hook installation
    pub async fn install_hook(&self, hook_name: &str, hook_content: &str) {
        let hook_path = self.installation_dir.path().join(format!("{}_hook.sh", hook_name));
        
        fs::write(&hook_path, hook_content).await
            .expect("Failed to write hook file");
        
        // Make executable on Unix systems
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mut perms = fs::metadata(&hook_path).await
                .expect("Failed to get hook permissions")
                .permissions();
            perms.set_mode(0o755);
            fs::set_permissions(&hook_path, perms).await
                .expect("Failed to set hook permissions");
        }
        
        let mut hooks = self.installed_hooks.lock().await;
        hooks.insert(hook_name.to_string(), hook_path);
    }
}

/// Mock session representation
#[derive(Debug)]
struct MockSession {
    id: String,
    start_time: Instant,
    entries: Vec<SessionEntry>,
    session_file: PathBuf,
}

/// Resource monitoring for test validation
pub struct ResourceMonitor {
    monitoring: AtomicBool,
    peak_memory: AtomicU64,
    current_memory: AtomicU64,
    peak_cpu: AtomicU64, // As percentage * 100 for atomic storage
    samples: Arc<Mutex<Vec<ResourceSample>>>,
}

impl ResourceMonitor {
    pub fn new() -> Self {
        Self {
            monitoring: AtomicBool::new(false),
            peak_memory: AtomicU64::new(0),
            current_memory: AtomicU64::new(0),
            peak_cpu: AtomicU64::new(0),
            samples: Arc::new(Mutex::new(Vec::new())),
        }
    }
    
    /// Start continuous resource monitoring
    pub async fn start_monitoring(&self) -> ResourceMonitorHandle {
        self.monitoring.store(true, Ordering::Relaxed);
        
        let monitor = Arc::new(self);
        let monitor_clone = monitor.clone();
        
        let handle = tokio::spawn(async move {
            while monitor_clone.monitoring.load(Ordering::Relaxed) {
                let memory = Self::get_process_memory_usage();
                let cpu = Self::get_process_cpu_usage();
                
                monitor_clone.current_memory.store(memory, Ordering::Relaxed);
                
                // Update peaks
                let current_peak_memory = monitor_clone.peak_memory.load(Ordering::Relaxed);
                if memory > current_peak_memory {
                    monitor_clone.peak_memory.store(memory, Ordering::Relaxed);
                }
                
                let cpu_int = (cpu * 100.0) as u64;
                let current_peak_cpu = monitor_clone.peak_cpu.load(Ordering::Relaxed);
                if cpu_int > current_peak_cpu {
                    monitor_clone.peak_cpu.store(cpu_int, Ordering::Relaxed);
                }
                
                // Store sample
                let sample = ResourceSample {
                    timestamp: Instant::now(),
                    memory_mb: memory / 1024 / 1024,
                    cpu_percent: cpu,
                };
                
                let mut samples = monitor_clone.samples.lock().await;
                samples.push(sample);
                
                // Keep only last 1000 samples to avoid memory growth
                if samples.len() > 1000 {
                    samples.remove(0);
                }
                
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
        });
        
        ResourceMonitorHandle {
            handle: Some(handle),
            start_time: Instant::now(),
        }
    }
    
    /// Get current memory usage
    pub fn get_current_memory_usage(&self) -> u64 {
        if self.monitoring.load(Ordering::Relaxed) {
            self.current_memory.load(Ordering::Relaxed)
        } else {
            Self::get_process_memory_usage()
        }
    }
    
    /// Get peak memory usage during monitoring
    pub fn get_peak_memory_usage(&self) -> u64 {
        self.peak_memory.load(Ordering::Relaxed)
    }
    
    /// Get peak CPU usage during monitoring
    pub fn get_peak_cpu_usage(&self) -> f64 {
        self.peak_cpu.load(Ordering::Relaxed) as f64 / 100.0
    }
    
    fn get_process_memory_usage() -> u64 {
        #[cfg(target_os = "linux")]
        {
            use std::fs;
            if let Ok(status) = fs::read_to_string("/proc/self/status") {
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
        
        #[cfg(target_os = "windows")]
        {
            // Windows implementation would use Windows API
            // For now, return a placeholder
            return 0;
        }
        
        0 // Default fallback
    }
    
    fn get_process_cpu_usage() -> f64 {
        // Simplified CPU usage calculation
        // In a real implementation, this would track CPU time over intervals
        0.0
    }
}

/// Handle to resource monitoring session
pub struct ResourceMonitorHandle {
    handle: Option<tokio::task::JoinHandle<()>>,
    start_time: Instant,
}

impl ResourceMonitorHandle {
    /// Stop monitoring and get statistics
    pub async fn stop(mut self) -> ResourceStats {
        if let Some(handle) = self.handle.take() {
            handle.abort();
        }
        
        ResourceStats {
            duration: self.start_time.elapsed(),
            peak_memory_mb: 0, // Would be populated from monitor
            avg_cpu_percent: 0.0, // Would be calculated from samples
            peak_cpu_percent: 0.0, // Would be populated from monitor
            total_memory_usage: 0,
            processing_time: self.start_time.elapsed(),
        }
    }
}

/// Resource usage statistics
#[derive(Debug, Clone)]
pub struct ResourceStats {
    pub duration: Duration,
    pub peak_memory_mb: u64,
    pub avg_cpu_percent: f64,
    pub peak_cpu_percent: f64,
    pub total_memory_usage: u64,
    pub processing_time: Duration,
}

/// Single resource usage sample
#[derive(Debug, Clone)]
struct ResourceSample {
    timestamp: Instant,
    memory_mb: u64,
    cpu_percent: f64,
}