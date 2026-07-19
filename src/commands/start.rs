//! Start command implementation for `Gibraltar-Rails` monitoring service

use crate::cli::{Cli, Commands};
use crate::commands::common::{self, ServiceStatus};
use crate::errors::CliError;
use notify::{Config, Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use tokio::process::Command;
use tokio::sync::mpsc;

/// Execute the start command
pub async fn execute(cli: &Cli) -> Result<(), CliError> {
    let Commands::Start { 
        daemon, 
        session_id, 
        interval, 
        notify, 
        patterns 
    } = &cli.command else {
        unreachable!("Start command handler called with wrong command type");
    };

    let project_path = cli.get_project_path();
    
    // Ensure .claude directory exists
    let claude_dir = common::ensure_claude_directory(&project_path)?;
    
    // Check if service is already running
    match common::check_service_status(&project_path).await? {
        ServiceStatus::Running { pid } => {
            if !cli.is_quiet() {
                println!("Gibraltar-Rails is already running (PID: {})", pid);
                println!("Use 'gibraltar-rails stop' to stop the service first");
            }
            return Ok(());
        }
        ServiceStatus::Stopped => {
            log::info!("Starting Gibraltar-Rails monitoring service");
        }
        ServiceStatus::Unknown => {
            common::print_warning(cli, "Cannot determine service status, proceeding with start");
        }
    }

    // Load configuration
    let _config = common::load_project_config(cli)?;
    
    // Create service configuration
    let service_config = ServiceConfig {
        project_path: project_path.clone(),
        session_id: session_id.clone(),
        interval: *interval,
        enable_notifications: *notify,
        enabled_patterns: patterns.clone(),
        daemon_mode: *daemon,
    };

    // Start the monitoring service
    if *daemon {
        start_daemon(&claude_dir, &service_config).await?;
        common::print_success(cli, "Gibraltar-Rails started in daemon mode");
        
        if !cli.is_quiet() {
            println!("Monitor status with: gibraltar-rails status");
            println!("View warnings with: gibraltar-rails watch");
        }
    } else {
        start_foreground(cli, &service_config).await?;
    }

    Ok(())
}

/// Configuration for the monitoring service
#[derive(Debug, Serialize, Deserialize)]
struct ServiceConfig {
    project_path: PathBuf,
    session_id: Option<String>,
    interval: u64,
    enable_notifications: bool,
    enabled_patterns: Option<Vec<String>>,
    daemon_mode: bool,
}

/// Start monitoring service in daemon mode
async fn start_daemon(claude_dir: &PathBuf, config: &ServiceConfig) -> Result<(), CliError> {
    let config_file = claude_dir.join("service-config.json");
    let pid_file = claude_dir.join("gibraltar-rails.pid");
    let log_file = claude_dir.join("gibraltar-rails.log");

    // Write service configuration
    let config_json = serde_json::to_string_pretty(config)
        .map_err(|e| CliError::ServiceManagement {
            operation: "write_config".to_string(),
            reason: e.to_string(),
        })?;

    tokio::fs::write(&config_file, config_json).await
        .map_err(|e| CliError::ServiceManagement {
            operation: "write_config".to_string(),
            reason: e.to_string(),
        })?;

    // Get current executable path
    let current_exe = std::env::current_exe()
        .map_err(|e| CliError::ServiceManagement {
            operation: "get_executable".to_string(),
            reason: e.to_string(),
        })?;

    // Start daemon process
    let child = Command::new(current_exe)
        .args([
            "_internal_daemon", 
            &config_file.to_string_lossy(),
            &pid_file.to_string_lossy(),
            &log_file.to_string_lossy()
        ])
        .spawn()
        .map_err(|e| CliError::ServiceManagement {
            operation: "start_daemon".to_string(),
            reason: e.to_string(),
        })?;

    // Write PID file
    tokio::fs::write(&pid_file, child.id().unwrap_or(0).to_string()).await
        .map_err(|e| CliError::ServiceManagement {
            operation: "write_pid".to_string(),
            reason: e.to_string(),
        })?;

    log::info!("Daemon process started with PID: {}", child.id().unwrap_or(0));
    Ok(())
}

/// Start monitoring service in foreground mode
async fn start_foreground(cli: &Cli, config: &ServiceConfig) -> Result<(), CliError> {
    if !cli.is_quiet() {
        println!("Starting Gibraltar-Rails in foreground mode...");
        println!("Press Ctrl+C to stop");
        println!();
    }

    // Initialize monitoring components
    let mut file_watcher = init_file_watcher(&config.project_path, config.interval).await?;
    let pattern_engine = init_pattern_engine(&config.enabled_patterns).await?;
    
    // Set up signal handling
    let mut sigterm = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
        .map_err(|e| CliError::ServiceManagement {
            operation: "setup_signals".to_string(),
            reason: e.to_string(),
        })?;

    let mut sigint = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::interrupt())
        .map_err(|e| CliError::ServiceManagement {
            operation: "setup_signals".to_string(),
            reason: e.to_string(),
        })?;

    // Main monitoring loop
    loop {
        tokio::select! {
            // Handle file system events
            event = file_watcher.recv() => {
                match event {
                    Some(file_event) => {
                        if let Err(e) = handle_file_event(&pattern_engine, file_event).await {
                            log::warn!("Error handling file event: {}", e);
                        }
                    }
                    None => {
                        log::error!("File watcher channel closed");
                        break;
                    }
                }
            }
            
            // Handle shutdown signals
            _ = sigterm.recv() => {
                log::info!("Received SIGTERM, shutting down gracefully");
                break;
            }
            
            _ = sigint.recv() => {
                log::info!("Received SIGINT, shutting down gracefully");
                break;
            }
        }
    }

    common::print_success(cli, "Gibraltar-Rails stopped");
    Ok(())
}

/// Initialize file watcher for JSONL files in ~/.claude/projects/
async fn init_file_watcher(
    project_path: &PathBuf, 
    _interval: u64
) -> Result<tokio::sync::mpsc::Receiver<FileEvent>, CliError> {
    let (tx, rx) = tokio::sync::mpsc::channel(100);
    
    // Get the Claude projects directory - ~/.claude/projects/
    let home_dir = dirs::home_dir().ok_or_else(|| CliError::ServiceManagement {
        operation: "get_home_dir".to_string(),
        reason: "Could not determine home directory".to_string(),
    })?;
    
    let claude_projects_dir = home_dir.join(".claude").join("projects");
    
    // Extract project name from project path
    let project_name = project_path.file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("unknown")
        .to_string();
    
    let project_session_dir = claude_projects_dir.join(&project_name);
    
    log::info!("Monitoring Claude sessions in: {:?}", project_session_dir);
    
    // Create the directory if it doesn't exist (for testing)
    if !project_session_dir.exists() {
        log::warn!("Claude session directory does not exist: {:?}", project_session_dir);
    }
    
    tokio::spawn(async move {
        // Create async watcher channel
        let (notify_tx, mut notify_rx) = mpsc::unbounded_channel();
        
        // Create watcher
        let mut watcher = match RecommendedWatcher::new(
            move |result: Result<Event, notify::Error>| {
                if let Err(e) = notify_tx.send(result) {
                    log::error!("Failed to send file system event: {}", e);
                }
            },
            Config::default(),
        ) {
            Ok(watcher) => watcher,
            Err(e) => {
                log::error!("Failed to create file watcher: {}", e);
                return;
            }
        };
        
        // Watch the entire Claude projects directory
        if let Err(e) = watcher.watch(&claude_projects_dir, RecursiveMode::Recursive) {
            log::error!("Failed to start watching {:?}: {}", claude_projects_dir, e);
            return;
        }
        
        log::info!("Started file watcher for {:?}", claude_projects_dir);
        
        // Process file system events
        while let Some(result) = notify_rx.recv().await {
            match result {
                Ok(event) => {
                    // Filter for JSONL files and MODIFY events
                    if should_process_event(&event, &project_name) {
                        let file_event = match event.kind {
                            EventKind::Modify(_) => {
                                log::debug!("File modified: {:?}", event.paths);
                                FileEvent::JsonlModified(event.paths)
                            }
                            EventKind::Create(_) => {
                                log::debug!("File created: {:?}", event.paths);
                                FileEvent::JsonlCreated(event.paths)
                            }
                            _ => continue, // Ignore other event types
                        };
                        
                        if tx.send(file_event).await.is_err() {
                            log::warn!("File event receiver closed, stopping watcher");
                            break;
                        }
                    }
                }
                Err(e) => {
                    log::error!("File system error: {}", e);
                }
            }
        }
        
        log::info!("File watcher stopped");
    });
    
    Ok(rx)
}

/// Check if a file system event should be processed
fn should_process_event(event: &Event, project_name: &str) -> bool {
    // Only process events for our project and JSONL files
    event.paths.iter().any(|path| {
        path.extension().is_some_and(|ext| ext == "jsonl")
            && path.to_string_lossy().contains(project_name)
    })
}

/// Initialize pattern detection engine
async fn init_pattern_engine(
    _enabled_patterns: &Option<Vec<String>>
) -> Result<PatternEngine, CliError> {
    // Pattern engine initialization would go here
    Ok(PatternEngine {})
}

/// Handle file system events
async fn handle_file_event(
    engine: &PatternEngine, 
    event: FileEvent
) -> Result<(), CliError> {
    match event {
        FileEvent::JsonlModified(paths) | FileEvent::JsonlCreated(paths) => {
            for path in paths {
                if path.extension().is_some_and(|ext| ext == "jsonl") {
                    log::info!("Processing Claude session file: {:?}", path);
                    
                    // Read the entire file (Claude Code overwrites files)
                    match tokio::fs::read_to_string(&path).await {
                        Ok(content) => {
                            // Process the file content for pattern detection
                            if let Err(e) = process_session_file(engine, &path, &content).await {
                                log::error!("Error processing session file {:?}: {}", path, e);
                            }
                        }
                        Err(e) => {
                            log::warn!("Failed to read session file {:?}: {}", path, e);
                        }
                    }
                }
            }
        }
    }
    Ok(())
}

/// Process a Claude Code session file for pattern detection
async fn process_session_file(
    _engine: &PatternEngine,
    file_path: &PathBuf,
    content: &str,
) -> Result<(), CliError> {
    log::debug!("Processing session file: {:?} ({} bytes)", file_path, content.len());
    
    // Parse JSONL content line by line
    let mut line_count = 0;
    let mut duplicate_messages = std::collections::HashSet::new();
    
    for line in content.lines() {
        if line.trim().is_empty() {
            continue;
        }
        
        line_count += 1;
        
        // Parse JSONL line
        match serde_json::from_str::<serde_json::Value>(line) {
            Ok(json) => {
                // Check for duplicate messages (Claude Code bug)
                if let Some(message_id) = json.get("uuid").and_then(|v| v.as_str()) {
                    if !duplicate_messages.insert(message_id.to_string()) {
                        log::debug!("Detected duplicate message UUID: {}", message_id);
                        continue; // Skip duplicate
                    }
                }
                
                // Extract message content for pattern analysis
                if let Some(message) = json.get("message") {
                    if let Some(content) = message.get("content") {
                        // TODO: Run pattern detection on content
                        let content_str = content.to_string();
                        log::trace!("Analyzing content: {} chars", content_str.len());
                        
                        // Placeholder for pattern detection
                        analyze_message_content(&content_str);
                    }
                }
            }
            Err(e) => {
                log::warn!("Failed to parse JSONL line {}: {}", line_count, e);
            }
        }
    }
    
    log::debug!("Processed {} lines from {:?}", line_count, file_path);
    Ok(())
}

/// Analyze message content for hallucination patterns
fn analyze_message_content(content: &str) {
    // Basic pattern detection (placeholder implementation)
    
    // Detect literal newlines pattern
    if content.contains("\\n") && !content.contains("\\\\n") {
        log::warn!("Detected potential literal newlines pattern");
    }
    
    // Detect massive changes pattern (simplified)
    if content.contains("deleted") && content.contains("added") {
        log::warn!("Detected potential massive changes pattern");
    }
    
    // Detect assumption loops
    if content.contains("the issue is likely") || content.contains("issue is caused by") {
        log::warn!("Detected potential assumption loop pattern");
    }
    
    // TODO: Implement full regex-based pattern detection
}

/// File system event types
#[derive(Debug)]
enum FileEvent {
    /// JSONL file was modified (Claude Code overwrites files)
    JsonlModified(Vec<PathBuf>),
    /// New JSONL file was created
    JsonlCreated(Vec<PathBuf>),
}

/// Pattern detection engine placeholder
#[derive(Debug)]
struct PatternEngine {
    // Pattern engine fields would go here
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_service_config_serialization() {
        let config = ServiceConfig {
            project_path: PathBuf::from("/test"),
            session_id: Some("test-session".to_string()),
            interval: 2,
            enable_notifications: true,
            enabled_patterns: Some(vec!["massive_changes".to_string()]),
            daemon_mode: true,
        };

        let json = serde_json::to_string(&config).unwrap();
        let deserialized: ServiceConfig = serde_json::from_str(&json).unwrap();
        
        assert_eq!(config.project_path, deserialized.project_path);
        assert_eq!(config.session_id, deserialized.session_id);
    }
}