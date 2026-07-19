//! Command execution modules for `Gibraltar-Rails` CLI
//!
//! This module contains the implementation of all CLI commands, organized
//! into separate submodules for maintainability and clarity.

pub mod start;
pub mod stop;
pub mod status;
pub mod config;
pub mod watch;
pub mod test_patterns;
pub mod hook;
pub mod completion;
pub mod init;

use crate::cli::Cli;
use crate::errors::CliError;

/// Common utilities shared across commands
pub mod common {
    use super::{Cli, CliError};
    use std::path::PathBuf;
    use serde_json::Value;

    /// Load and validate project configuration
    pub fn load_project_config(cli: &Cli) -> Result<Value, CliError> {
        let config_path = cli.get_config_path();
        
        if !config_path.exists() {
            return Err(CliError::InvalidConfigPath {
                path: config_path,
                reason: "Configuration file does not exist. Run 'gibraltar-rails init' first.".to_string(),
            });
        }

        let content = std::fs::read_to_string(&config_path)
            .map_err(|e| CliError::ConfigValidation {
                message: format!("Failed to read config file: {}", e),
            })?;

        serde_json::from_str(&content)
            .map_err(|e| CliError::ConfigValidation {
                message: format!("Invalid JSON in config file: {}", e),
            })
    }

    /// Ensure Claude directory exists in project
    pub fn ensure_claude_directory(project_path: &PathBuf) -> Result<PathBuf, CliError> {
        let claude_dir = project_path.join(".claude");
        
        if !claude_dir.exists() {
            std::fs::create_dir_all(&claude_dir)
                .map_err(|e| CliError::InvalidProjectPath {
                    path: claude_dir.clone(),
                    reason: format!("Cannot create .claude directory: {}", e),
                })?;
        }

        Ok(claude_dir)
    }

    /// Check if `Gibraltar-Rails` service is running
    pub async fn check_service_status(project_path: &PathBuf) -> Result<ServiceStatus, CliError> {
        let claude_dir = project_path.join(".claude");
        let pid_file = claude_dir.join("gibraltar-rails.pid");
        
        if !pid_file.exists() {
            return Ok(ServiceStatus::Stopped);
        }

        let pid_content = tokio::fs::read_to_string(&pid_file).await
            .map_err(|e| CliError::ServiceManagement {
                operation: "status_check".to_string(),
                reason: format!("Cannot read PID file: {}", e),
            })?;

        let pid: u32 = pid_content.trim().parse()
            .map_err(|e| CliError::ServiceManagement {
                operation: "status_check".to_string(),
                reason: format!("Invalid PID in file: {}", e),
            })?;

        // Check if process is actually running
        if is_process_running(pid) {
            Ok(ServiceStatus::Running { pid })
        } else {
            // Clean up stale PID file
            let _ = tokio::fs::remove_file(&pid_file).await;
            Ok(ServiceStatus::Stopped)
        }
    }

    /// Check if a process with given PID is running
    fn is_process_running(pid: u32) -> bool {
        #[cfg(unix)]
        {
            unsafe {
                libc::kill(pid as i32, 0) == 0
            }
        }
        
        #[cfg(windows)]
        {
            use std::process::Command;
            Command::new("tasklist")
                .args(&["/FI", &format!("PID eq {}", pid)])
                .output()
                .map(|output| {
                    String::from_utf8_lossy(&output.stdout)
                        .contains(&pid.to_string())
                })
                .unwrap_or(false)
        }
    }

    /// Service status information
    #[derive(Debug, Clone)]
    pub enum ServiceStatus {
        Running { pid: u32 },
        Stopped,
        Unknown,
    }

    /// Format output based on CLI format preference
    pub fn format_output<T>(cli: &Cli, data: &T) -> Result<String, CliError>
    where
        T: serde::Serialize,
    {
        match cli.format {
            crate::cli::OutputFormat::Json => {
                serde_json::to_string_pretty(data)
                    .map_err(|e| CliError::CommandExecution {
                        command: "format_json".to_string(),
                        reason: e.to_string(),
                    })
            }
            crate::cli::OutputFormat::Yaml => {
                serde_yaml::to_string(data)
                    .map_err(|e| CliError::CommandExecution {
                        command: "format_yaml".to_string(),
                        reason: e.to_string(),
                    })
            }
            crate::cli::OutputFormat::Human | crate::cli::OutputFormat::Table => {
                // Human-readable format is handled by each command individually
                Ok(String::new())
            }
        }
    }

    /// Print formatted output to stdout
    pub fn print_output(cli: &Cli, output: &str) {
        if !cli.is_quiet() && !output.is_empty() {
            println!("{}", output);
        }
    }

    /// Print error message to stderr
    pub fn print_error(cli: &Cli, message: &str) {
        if !cli.is_quiet() {
            eprintln!("Error: {}", message);
        }
    }

    /// Print warning message to stderr
    pub fn print_warning(cli: &Cli, message: &str) {
        if !cli.is_quiet() {
            eprintln!("Warning: {}", message);
        }
    }

    /// Print success message to stdout
    pub fn print_success(cli: &Cli, message: &str) {
        if !cli.is_quiet() {
            println!("✓ {}", message);
        }
    }
}