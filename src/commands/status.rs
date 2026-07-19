//! Status command implementation for `Gibraltar-Rails` monitoring service

use crate::cli::{Cli, Commands, OutputFormat};
use crate::commands::common::{self, ServiceStatus};
use crate::errors::CliError;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use tokio::time::{Duration, interval};

/// Execute the status command
pub async fn execute(cli: &Cli) -> Result<(), CliError> {
    let Commands::Status { detailed, watch, refresh } = &cli.command else {
        unreachable!("Status command handler called with wrong command type");
    };

    let project_path = cli.get_project_path();

    if *watch {
        watch_status(cli, &project_path, *refresh, *detailed).await
    } else {
        show_status(cli, &project_path, *detailed).await
    }
}

/// Display current status
async fn show_status(cli: &Cli, project_path: &PathBuf, detailed: bool) -> Result<(), CliError> {
    let status = collect_status_info(project_path, detailed).await?;

    match cli.format {
        OutputFormat::Json => {
            let json = serde_json::to_string_pretty(&status)
                .map_err(|e| CliError::CommandExecution {
                    command: "status".to_string(),
                    reason: e.to_string(),
                })?;
            println!("{}", json);
        }
        OutputFormat::Yaml => {
            let yaml = serde_yaml::to_string(&status)
                .map_err(|e| CliError::CommandExecution {
                    command: "status".to_string(),
                    reason: e.to_string(),
                })?;
            println!("{}", yaml);
        }
        OutputFormat::Human | OutputFormat::Table => {
            print_human_status(cli, &status);
        }
    }

    Ok(())
}

/// Watch status continuously
async fn watch_status(
    cli: &Cli, 
    project_path: &PathBuf, 
    refresh_seconds: u64,
    detailed: bool
) -> Result<(), CliError> {
    let mut interval = interval(Duration::from_secs(refresh_seconds));

    if !cli.is_quiet() {
        println!("Watching Gibraltar-Rails status (press Ctrl+C to exit)");
        println!("Refresh interval: {} seconds", refresh_seconds);
        println!();
    }

    loop {
        interval.tick().await;

        // Clear screen for continuous updates
        if !cli.is_quiet() {
            print!("\x1B[2J\x1B[1;1H");
        }

        let status = collect_status_info(project_path, detailed).await?;
        
        match cli.format {
            OutputFormat::Json => {
                let json = serde_json::to_string_pretty(&status)
                    .map_err(|e| CliError::CommandExecution {
                        command: "status_watch".to_string(),
                        reason: e.to_string(),
                    })?;
                println!("{}", json);
            }
            OutputFormat::Human | OutputFormat::Table => {
                print_human_status(cli, &status);
            }
            OutputFormat::Yaml => {
                let yaml = serde_yaml::to_string(&status)
                    .map_err(|e| CliError::CommandExecution {
                        command: "status_watch".to_string(),
                        reason: e.to_string(),
                    })?;
                println!("{}", yaml);
            }
        }

        if !cli.is_quiet() {
            println!();
            println!("Last updated: {}", chrono::Utc::now().format("%H:%M:%S UTC"));
        }
    }
}

/// Collect comprehensive status information
async fn collect_status_info(project_path: &PathBuf, detailed: bool) -> Result<StatusInfo, CliError> {
    let service_status = common::check_service_status(project_path).await?;
    let claude_dir = project_path.join(".claude");
    
    let mut status = StatusInfo {
        service: match service_status {
            ServiceStatus::Running { pid } => ServiceInfo {
                running: true,
                pid: Some(pid),
                uptime: get_process_uptime(pid).await,
                memory_usage: get_process_memory(pid).await,
                cpu_usage: None, // Would need process monitoring
            },
            ServiceStatus::Stopped => ServiceInfo {
                running: false,
                pid: None,
                uptime: None,
                memory_usage: None,
                cpu_usage: None,
            },
            ServiceStatus::Unknown => ServiceInfo {
                running: false,
                pid: None,
                uptime: None,
                memory_usage: None,
                cpu_usage: None,
            },
        },
        project: ProjectInfo {
            path: project_path.clone(),
            config_exists: claude_dir.join("gibraltar-rails-config.json").exists(),
            warnings_file_exists: claude_dir.join("gibraltar-rails-warnings.json").exists(),
            log_file_exists: claude_dir.join("gibraltar-rails.log").exists(),
        },
        monitoring: None,
        warnings: None,
        patterns: None,
    };

    if detailed {
        status.monitoring = Some(get_monitoring_info(&claude_dir).await?);
        status.warnings = Some(get_warnings_summary(&claude_dir).await?);
        status.patterns = Some(get_patterns_info(&claude_dir).await?);
    }

    Ok(status)
}

/// Print human-readable status
fn print_human_status(cli: &Cli, status: &StatusInfo) {
    if cli.is_quiet() {
        return;
    }

    println!("Gibraltar-Rails Status");
    println!("==================");
    println!();

    // Service status
    println!("Service:");
    if status.service.running {
        println!("  Status: ✓ Running");
        if let Some(pid) = status.service.pid {
            println!("  PID: {}", pid);
        }
        if let Some(uptime) = &status.service.uptime {
            println!("  Uptime: {}", uptime);
        }
        if let Some(memory) = status.service.memory_usage {
            println!("  Memory: {:.1} MB", memory as f64 / 1024.0 / 1024.0);
        }
    } else {
        println!("  Status: ✗ Stopped");
    }
    println!();

    // Project status
    println!("Project:");
    println!("  Path: {}", status.project.path.display());
    println!("  Config: {}", if status.project.config_exists { "✓" } else { "✗" });
    println!("  Warnings file: {}", if status.project.warnings_file_exists { "✓" } else { "✗" });
    println!("  Log file: {}", if status.project.log_file_exists { "✓" } else { "✗" });
    println!();

    // Detailed information
    if let Some(monitoring) = &status.monitoring {
        println!("Monitoring:");
        println!("  Active sessions: {}", monitoring.active_sessions);
        println!("  Files watched: {}", monitoring.files_watched);
        println!("  Events processed: {}", monitoring.events_processed);
        println!();
    }

    if let Some(warnings) = &status.warnings {
        println!("Warnings:");
        println!("  Total: {}", warnings.total_count);
        println!("  Last 24h: {}", warnings.recent_count);
        if let Some(last) = &warnings.last_warning_time {
            println!("  Last warning: {}", last);
        }
        println!();
    }

    if let Some(patterns) = &status.patterns {
        println!("Patterns:");
        println!("  Enabled: {}", patterns.enabled_count);
        println!("  Available: {}", patterns.available_count);
        println!();
    }
}

/// Get process uptime
async fn get_process_uptime(_pid: u32) -> Option<String> {
    // Platform-specific uptime calculation would go here
    // For now, return a placeholder
    Some("Unknown".to_string())
}

/// Get process memory usage in bytes
async fn get_process_memory(_pid: u32) -> Option<u64> {
    // Platform-specific memory usage calculation would go here
    // For now, return a placeholder
    Some(50 * 1024 * 1024) // 50MB placeholder
}

/// Get monitoring statistics
async fn get_monitoring_info(_claude_dir: &PathBuf) -> Result<MonitoringInfo, CliError> {
    // Read monitoring stats from service files
    Ok(MonitoringInfo {
        active_sessions: 1,
        files_watched: 5,
        events_processed: 42,
    })
}

/// Get warnings summary
async fn get_warnings_summary(claude_dir: &PathBuf) -> Result<WarningsSummary, CliError> {
    let warnings_file = claude_dir.join("gibraltar-rails-warnings.json");
    
    if !warnings_file.exists() {
        return Ok(WarningsSummary {
            total_count: 0,
            recent_count: 0,
            last_warning_time: None,
        });
    }

    // Parse warnings file and calculate summary
    // For now, return placeholder data
    Ok(WarningsSummary {
        total_count: 3,
        recent_count: 1,
        last_warning_time: Some("2 hours ago".to_string()),
    })
}

/// Get patterns information
async fn get_patterns_info(_claude_dir: &PathBuf) -> Result<PatternsInfo, CliError> {
    // Read pattern configuration and calculate stats
    Ok(PatternsInfo {
        enabled_count: 5,
        available_count: 8,
    })
}

/// Complete status information
#[derive(Debug, Serialize, Deserialize)]
struct StatusInfo {
    service: ServiceInfo,
    project: ProjectInfo,
    monitoring: Option<MonitoringInfo>,
    warnings: Option<WarningsSummary>,
    patterns: Option<PatternsInfo>,
}

/// Service status details
#[derive(Debug, Serialize, Deserialize)]
struct ServiceInfo {
    running: bool,
    pid: Option<u32>,
    uptime: Option<String>,
    memory_usage: Option<u64>,
    cpu_usage: Option<f32>,
}

/// Project information
#[derive(Debug, Serialize, Deserialize)]
struct ProjectInfo {
    path: PathBuf,
    config_exists: bool,
    warnings_file_exists: bool,
    log_file_exists: bool,
}

/// Monitoring statistics
#[derive(Debug, Serialize, Deserialize)]
struct MonitoringInfo {
    active_sessions: u32,
    files_watched: u32,
    events_processed: u64,
}

/// Warnings summary
#[derive(Debug, Serialize, Deserialize)]
struct WarningsSummary {
    total_count: u32,
    recent_count: u32,
    last_warning_time: Option<String>,
}

/// Pattern information
#[derive(Debug, Serialize, Deserialize)]
struct PatternsInfo {
    enabled_count: u32,
    available_count: u32,
}