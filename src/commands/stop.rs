//! Stop command implementation for `Gibraltar-Rails` monitoring service

use crate::cli::{Cli, Commands};
use crate::commands::common::{self, ServiceStatus};
use crate::errors::CliError;

/// Execute the stop command
pub async fn execute(cli: &Cli) -> Result<(), CliError> {
    let Commands::Stop { session_id: _, force } = &cli.command else {
        unreachable!("Stop command handler called with wrong command type");
    };

    let project_path = cli.get_project_path();
    
    // Check current service status
    match common::check_service_status(&project_path).await? {
        ServiceStatus::Running { pid } => {
            if *force {
                force_stop_service(cli, pid).await?;
            } else {
                graceful_stop_service(cli, pid).await?;
            }
            common::print_success(cli, "Gibraltar-Rails service stopped");
        }
        ServiceStatus::Stopped => {
            if !cli.is_quiet() {
                println!("Gibraltar-Rails is not running");
            }
        }
        ServiceStatus::Unknown => {
            common::print_warning(cli, "Cannot determine service status");
        }
    }

    Ok(())
}

/// Gracefully stop the service
async fn graceful_stop_service(cli: &Cli, pid: u32) -> Result<(), CliError> {
    if !cli.is_quiet() {
        println!("Stopping Gibraltar-Rails service (PID: {})...", pid);
    }

    // Send SIGTERM for graceful shutdown
    #[cfg(unix)]
    {
        unsafe {
            libc::kill(pid as i32, libc::SIGTERM);
        }
    }

    #[cfg(windows)]
    {
        use std::process::Command;
        let _ = Command::new("taskkill")
            .args(&["/PID", &pid.to_string(), "/T"])
            .output();
    }

    // Wait for graceful shutdown with timeout
    let timeout = tokio::time::Duration::from_secs(10);
    let start = tokio::time::Instant::now();
    
    while start.elapsed() < timeout {
        if !is_process_running(pid) {
            return Ok(());
        }
        tokio::time::sleep(tokio::time::Duration::from_millis(100)).await;
    }

    // If still running after timeout, force kill
    common::print_warning(cli, "Graceful shutdown timeout, forcing stop");
    force_stop_service(cli, pid).await
}

/// Force stop the service
async fn force_stop_service(_cli: &Cli, pid: u32) -> Result<(), CliError> {
    #[cfg(unix)]
    {
        unsafe {
            libc::kill(pid as i32, libc::SIGKILL);
        }
    }

    #[cfg(windows)]
    {
        use std::process::Command;
        let _ = Command::new("taskkill")
            .args(&["/PID", &pid.to_string(), "/F", "/T"])
            .output();
    }

    Ok(())
}

/// Check if process is running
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