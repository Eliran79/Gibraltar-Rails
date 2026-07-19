//! Hook integration command implementation

use crate::cli::{Cli, HookAction, HookType};
use crate::commands::common;
use crate::errors::CliError;
use crate::types::warnings::WarningsOutput;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use tokio::fs;

/// Execute the hook command
pub async fn execute(cli: &Cli, action: &HookAction) -> Result<(), CliError> {
    match action {
        HookAction::Install { hooks, claude_path } => {
            install_hooks(cli, hooks.as_ref(), claude_path.as_ref()).await
        }
        HookAction::Remove { all, hooks } => {
            remove_hooks(cli, *all, hooks.as_ref()).await
        }
        HookAction::Status => {
            show_hook_status(cli).await
        }
        HookAction::Test { hook_type } => {
            test_hook(cli, hook_type).await
        }
    }
}

/// Install Claude Code hooks
async fn install_hooks(
    cli: &Cli,
    hooks: Option<&Vec<HookType>>,
    claude_path: Option<&std::path::PathBuf>,
) -> Result<(), CliError> {
    common::print_output(cli, "Installing Gibraltar-Rails hooks...");
    
    let project_path = cli.get_project_path();
    let claude_dir = common::ensure_claude_directory(&project_path)?;
    
    // Determine which hooks to install
    let hooks_to_install = if let Some(provided_hooks) = hooks {
        provided_hooks.clone()
    } else {
        vec![
            HookType::SessionStart,
            HookType::Notification,
        ]
    };
    
    // Create or update settings files
    let mut installed_count = 0;
    
    for hook_type in &hooks_to_install {
        match install_single_hook(cli, hook_type, &claude_dir, claude_path).await {
            Ok(()) => {
                installed_count += 1;
                common::print_output(cli, &format!("  ✓ {:?} hook configured", hook_type));
            }
            Err(e) => {
                common::print_error(cli, &format!("Failed to install {:?} hook: {}", hook_type, e));
            }
        }
    }
    
    if installed_count == hooks_to_install.len() {
        common::print_success(cli, &format!("Successfully installed {} hooks", installed_count));
    } else {
        return Err(CliError::ServiceManagement {
            operation: "hook_installation".to_string(),
            reason: format!("Only {}/{} hooks installed successfully", installed_count, hooks_to_install.len()),
        });
    }
    
    Ok(())
}

/// Remove installed hooks
async fn remove_hooks(
    cli: &Cli,
    all: bool,
    hooks: Option<&Vec<HookType>>,
) -> Result<(), CliError> {
    common::print_output(cli, "Removing Gibraltar-Rails hooks...");
    
    let project_path = cli.get_project_path();
    let claude_dir = project_path.join(".claude");
    
    if !claude_dir.exists() {
        common::print_warning(cli, "No .claude directory found - hooks may not be installed");
        return Ok(());
    }
    
    let hooks_to_remove = if all {
        vec![HookType::SessionStart, HookType::SessionEnd, HookType::Notification, HookType::FileChange]
    } else if let Some(provided_hooks) = hooks {
        provided_hooks.clone()
    } else {
        vec![HookType::SessionStart, HookType::Notification]
    };
    
    let mut removed_count = 0;
    
    for hook_type in &hooks_to_remove {
        match remove_single_hook(cli, hook_type, &claude_dir).await {
            Ok(()) => {
                removed_count += 1;
                common::print_output(cli, &format!("  ✓ {:?} hook removed", hook_type));
            }
            Err(e) => {
                common::print_error(cli, &format!("Failed to remove {:?} hook: {}", hook_type, e));
            }
        }
    }
    
    common::print_success(cli, &format!("Successfully removed {} hooks", removed_count));
    Ok(())
}

/// Show hook installation status
async fn show_hook_status(cli: &Cli) -> Result<(), CliError> {
    common::print_output(cli, "Hook Status:");
    
    let project_path = cli.get_project_path();
    let claude_dir = project_path.join(".claude");
    
    // Check each hook type and display status
    let hook_types = [
        HookType::SessionStart,
        HookType::SessionEnd,
        HookType::Notification,
        HookType::FileChange,
    ];

    for hook_type in &hook_types {
        let status = check_hook_installed(hook_type, &claude_dir).await;
        let status_str = if status { "✓ Installed" } else { "✗ Not installed" };
        common::print_output(cli, &format!("  {:?}: {}", hook_type, status_str));
    }
    
    // Show settings file locations
    let settings_files = [
        ("Project settings", claude_dir.join("settings.json")),
        ("Local settings", claude_dir.join("settings.local.json")),
    ];
    
    common::print_output(cli, "\nConfiguration Files:");
    for (name, path) in &settings_files {
        let exists = path.exists();
        let status_str = if exists { "✓ Exists" } else { "✗ Missing" };
        common::print_output(cli, &format!("  {}: {} ({})", name, path.display(), status_str));
    }

    Ok(())
}

/// Test hook functionality
async fn test_hook(cli: &Cli, hook_type: &HookType) -> Result<(), CliError> {
    common::print_output(cli, &format!("Testing {:?} hook...", hook_type));
    
    let project_path = cli.get_project_path();
    let claude_dir = project_path.join(".claude");
    
    // Check if hook is installed first
    if !check_hook_installed(hook_type, &claude_dir).await {
        return Err(CliError::ServiceManagement {
            operation: "hook_test".to_string(),
            reason: format!("{:?} hook is not installed", hook_type),
        });
    }
    
    match hook_type {
        HookType::SessionStart => {
            common::print_output(cli, "  Simulating SessionStart event...");
            test_session_start_hook(cli, &claude_dir).await?;
        }
        HookType::Notification => {
            common::print_output(cli, "  Testing notification display...");
            test_notification_hook(cli, &claude_dir).await?;
        }
        HookType::SessionEnd => {
            common::print_output(cli, "  Simulating SessionEnd event...");
            // SessionEnd hook would clean up any running monitoring
        }
        HookType::FileChange => {
            common::print_output(cli, "  FileChange hook not implemented yet");
        }
    }
    
    common::print_success(cli, "Hook test completed successfully");
    Ok(())
}

/// Check if a specific hook is installed
async fn check_hook_installed(hook_type: &HookType, claude_dir: &Path) -> bool {
    let settings_files = [
        claude_dir.join("settings.json"),
        claude_dir.join("settings.local.json"),
    ];
    
    for settings_file in &settings_files {
        if let Ok(content) = fs::read_to_string(settings_file).await {
            if let Ok(settings) = serde_json::from_str::<Value>(&content) {
                if let Some(hooks) = settings.get("hooks") {
                    let event_name = match hook_type {
                        HookType::SessionStart => "SessionStart",
                        HookType::SessionEnd => "SessionEnd",
                        HookType::Notification => "Notification",
                        HookType::FileChange => "FileChange",
                    };
                    
                    if hooks.get(event_name).is_some() {
                        return true;
                    }
                }
            }
        }
    }
    
    false
}

/// Install a single hook type
async fn install_single_hook(
    _cli: &Cli,
    hook_type: &HookType,
    claude_dir: &Path,
    claude_path: Option<&PathBuf>,
) -> Result<(), CliError> {
    let gibraltar_rails_binary = get_gibraltar_rails_binary_path(claude_path)?;
    
    match hook_type {
        HookType::SessionStart => {
            install_session_start_hook(claude_dir, &gibraltar_rails_binary).await
        }
        HookType::Notification => {
            install_notification_hook(claude_dir, &gibraltar_rails_binary).await
        }
        HookType::SessionEnd => {
            install_session_end_hook(claude_dir, &gibraltar_rails_binary).await
        }
        HookType::FileChange => {
            Err(CliError::CommandExecution {
                command: "install_hook".to_string(),
                reason: "FileChange hook is not yet implemented".to_string(),
            })
        }
    }
}

/// Remove a single hook type
async fn remove_single_hook(
    _cli: &Cli,
    hook_type: &HookType,
    claude_dir: &Path,
) -> Result<(), CliError> {
    let settings_file = claude_dir.join("settings.json");
    
    if !settings_file.exists() {
        return Ok(()); // Nothing to remove
    }
    
    let content = fs::read_to_string(&settings_file).await
        .map_err(|e| CliError::ConfigValidation {
            message: format!("Failed to read settings file: {}", e),
        })?;
    
    let mut settings: Value = serde_json::from_str(&content)
        .map_err(|e| CliError::ConfigValidation {
            message: format!("Invalid JSON in settings file: {}", e),
        })?;
    
    let event_name = match hook_type {
        HookType::SessionStart => "SessionStart",
        HookType::SessionEnd => "SessionEnd",
        HookType::Notification => "Notification",
        HookType::FileChange => "FileChange",
    };
    
    // Remove the hook from settings
    if let Some(hooks) = settings.get_mut("hooks") {
        if let Some(hooks_obj) = hooks.as_object_mut() {
            hooks_obj.remove(event_name);
        }
    }
    
    // Write updated settings back
    let updated_content = serde_json::to_string_pretty(&settings)
        .map_err(|e| CliError::ConfigValidation {
            message: format!("Failed to serialize settings: {}", e),
        })?;
    
    fs::write(&settings_file, updated_content).await
        .map_err(|e| CliError::ConfigValidation {
            message: format!("Failed to write settings file: {}", e),
        })?;
    
    Ok(())
}

/// Install `SessionStart` hook
async fn install_session_start_hook(
    claude_dir: &Path,
    gibraltar_rails_binary: &str,
) -> Result<(), CliError> {
    let settings_file = claude_dir.join("settings.json");
    let mut settings = load_or_create_settings(&settings_file).await?;
    
    let session_start_hook = json!({
        "SessionStart": [{
            "matcher": "startup",
            "hooks": [{
                "type": "command",
                "command": format!("{} start --daemon --notify", gibraltar_rails_binary),
                "timeout": 10
            }]
        }, {
            "matcher": "resume",
            "hooks": [{
                "type": "command",
                "command": format!("{} start --daemon --notify", gibraltar_rails_binary),
                "timeout": 10
            }]
        }]
    });
    
    let session_start_obj = session_start_hook.as_object().unwrap();
    merge_hooks(&mut settings, session_start_obj);
    save_settings(&settings_file, &settings).await
}

/// Install Notification hook
async fn install_notification_hook(
    claude_dir: &Path,
    gibraltar_rails_binary: &str,
) -> Result<(), CliError> {
    let settings_file = claude_dir.join("settings.json");
    let mut settings = load_or_create_settings(&settings_file).await?;
    
    let notification_hook = json!({
        "Notification": [{
            "matcher": "*",
            "hooks": [{
                "type": "command",
                "command": format!("{} watch --follow --tail 5", gibraltar_rails_binary),
                "timeout": 5
            }]
        }]
    });
    
    let notification_obj = notification_hook.as_object().unwrap();
    merge_hooks(&mut settings, notification_obj);
    save_settings(&settings_file, &settings).await
}

/// Install `SessionEnd` hook
async fn install_session_end_hook(
    claude_dir: &Path,
    gibraltar_rails_binary: &str,
) -> Result<(), CliError> {
    let settings_file = claude_dir.join("settings.json");
    let mut settings = load_or_create_settings(&settings_file).await?;
    
    let session_end_hook = json!({
        "SessionEnd": [{
            "matcher": "*",
            "hooks": [{
                "type": "command",
                "command": format!("{} stop", gibraltar_rails_binary),
                "timeout": 5
            }]
        }]
    });
    
    let session_end_obj = session_end_hook.as_object().unwrap();
    merge_hooks(&mut settings, session_end_obj);
    save_settings(&settings_file, &settings).await
}

/// Load existing settings or create new ones
async fn load_or_create_settings(settings_file: &Path) -> Result<Value, CliError> {
    if settings_file.exists() {
        let content = fs::read_to_string(settings_file).await
            .map_err(|e| CliError::ConfigValidation {
                message: format!("Failed to read settings file: {}", e),
            })?;
        
        serde_json::from_str(&content)
            .map_err(|e| CliError::ConfigValidation {
                message: format!("Invalid JSON in settings file: {}", e),
            })
    } else {
        Ok(json!({
            "hooks": {}
        }))
    }
}

/// Merge new hooks into existing settings
fn merge_hooks(settings: &mut Value, new_hooks: &serde_json::Map<String, Value>) {
    if let Some(hooks_section) = settings.get_mut("hooks") {
        if let Some(existing) = hooks_section.as_object_mut() {
            for (key, value) in new_hooks {
                existing.insert(key.clone(), value.clone());
            }
        }
    } else {
        settings["hooks"] = Value::Object(new_hooks.clone());
    }
}

/// Save settings to file
async fn save_settings(settings_file: &Path, settings: &Value) -> Result<(), CliError> {
    let content = serde_json::to_string_pretty(settings)
        .map_err(|e| CliError::ConfigValidation {
            message: format!("Failed to serialize settings: {}", e),
        })?;
    
    // Ensure parent directory exists
    if let Some(parent) = settings_file.parent() {
        fs::create_dir_all(parent).await
            .map_err(|e| CliError::InvalidProjectPath {
                path: parent.to_path_buf(),
                reason: format!("Cannot create directory: {}", e),
            })?;
    }
    
    fs::write(settings_file, content).await
        .map_err(|e| CliError::ConfigValidation {
            message: format!("Failed to write settings file: {}", e),
        })?;
    
    Ok(())
}

/// Get `Gibraltar-Rails` binary path
fn get_gibraltar_rails_binary_path(claude_path: Option<&PathBuf>) -> Result<String, CliError> {
    // Try to find the gibraltar-rails binary
    if let Some(path) = claude_path {
        let binary_path = path.join("gibraltar-rails");
        if binary_path.exists() {
            return Ok(binary_path.to_string_lossy().to_string());
        }
    }
    
    // Try current executable path
    if let Ok(current_exe) = std::env::current_exe() {
        return Ok(current_exe.to_string_lossy().to_string());
    }
    
    // Fallback to just "gibraltar-rails" and hope it's in PATH
    Ok("gibraltar-rails".to_string())
}

/// Test `SessionStart` hook functionality
async fn test_session_start_hook(cli: &Cli, claude_dir: &Path) -> Result<(), CliError> {
    common::print_output(cli, "  Checking if Gibraltar-Rails service would start...");
    
    let project_path = claude_dir.parent().unwrap_or(Path::new("."));
    let status = common::check_service_status(&project_path.to_path_buf()).await?;
    
    match status {
        common::ServiceStatus::Running { pid } => {
            common::print_output(cli, &format!("  Service already running with PID {}", pid));
        }
        common::ServiceStatus::Stopped => {
            common::print_output(cli, "  Service not running - hook would start monitoring");
        }
        common::ServiceStatus::Unknown => {
            common::print_output(cli, "  Service status unknown");
        }
    }
    
    Ok(())
}

/// Test Notification hook functionality
async fn test_notification_hook(cli: &Cli, claude_dir: &Path) -> Result<(), CliError> {
    let warnings_file = claude_dir.join("gibraltar-rails-warnings.json");
    
    if warnings_file.exists() {
        common::print_output(cli, "  Warnings file exists - checking content...");
        
        if let Ok(content) = fs::read_to_string(&warnings_file).await {
            if let Ok(warnings) = serde_json::from_str::<WarningsOutput>(&content) {
                common::print_output(cli, &format!("  Found {} warnings in file", warnings.warnings.len()));
                
                if !warnings.warnings.is_empty() {
                    let latest = &warnings.warnings[warnings.warnings.len() - 1];
                    common::print_output(cli, &format!("  Latest warning: {} ({:?})", latest.message, latest.pattern_type));
                }
            } else {
                common::print_warning(cli, "  Warnings file exists but contains invalid JSON");
            }
        }
    } else {
        common::print_output(cli, "  No warnings file found - hook would display when warnings are generated");
    }
    
    Ok(())
}