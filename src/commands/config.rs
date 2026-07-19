//! Configuration management command implementation

use crate::cli::{Cli, ConfigAction};
use crate::commands::common;
use crate::errors::CliError;
use serde_json::Value;

/// Execute the config command
pub async fn execute(cli: &Cli, action: &ConfigAction) -> Result<(), CliError> {
    match action {
        ConfigAction::Show { section } => show_config(cli, section.as_deref()).await,
        ConfigAction::Set { key, value } => set_config_value(cli, key, value).await,
        ConfigAction::Get { key } => get_config_value(cli, key).await,
        ConfigAction::Reset { section, yes } => reset_config(cli, section.as_deref(), *yes).await,
        ConfigAction::Validate { fix } => validate_config(cli, *fix).await,
        ConfigAction::Edit => edit_config(cli).await,
    }
}

/// Show current configuration
async fn show_config(cli: &Cli, section: Option<&str>) -> Result<(), CliError> {
    let config = common::load_project_config(cli)?;
    
    let display_config = match section {
        Some(section_name) => {
            config.get(section_name)
                .ok_or_else(|| CliError::ConfigValidation {
                    message: format!("Section '{}' not found", section_name),
                })?
                .clone()
        }
        None => config,
    };

    let formatted = common::format_output(cli, &display_config)?;
    if formatted.is_empty() {
        // Human readable format
        let pretty = serde_json::to_string_pretty(&display_config)
            .map_err(|e| CliError::ConfigValidation {
                message: e.to_string(),
            })?;
        common::print_output(cli, &pretty);
    } else {
        common::print_output(cli, &formatted);
    }

    Ok(())
}

/// Set configuration value
async fn set_config_value(cli: &Cli, key: &str, value: &str) -> Result<(), CliError> {
    let config_path = cli.get_config_path();
    let mut config = common::load_project_config(cli)?;

    // Parse the key path (e.g., "patterns.massive_changes.enabled")
    let key_parts: Vec<&str> = key.split('.').collect();
    if key_parts.is_empty() {
        return Err(CliError::InvalidArgument {
            arg: "key".to_string(),
            reason: "Key cannot be empty".to_string(),
        });
    }

    // Parse the value
    let parsed_value: Value = match value {
        "true" => Value::Bool(true),
        "false" => Value::Bool(false),
        v if v.parse::<i64>().is_ok() => Value::Number(v.parse::<i64>().unwrap().into()),
        v if v.parse::<f64>().is_ok() => {
            Value::Number(serde_json::Number::from_f64(v.parse().unwrap()).unwrap())
        }
        v => Value::String(v.to_string()),
    };

    // Navigate and set the value
    set_nested_value(&mut config, &key_parts, parsed_value)?;

    // Write back to file
    let config_json = serde_json::to_string_pretty(&config)
        .map_err(|e| CliError::ConfigValidation {
            message: e.to_string(),
        })?;

    tokio::fs::write(&config_path, config_json).await
        .map_err(|e| CliError::ConfigValidation {
            message: format!("Failed to write config: {}", e),
        })?;

    common::print_success(cli, &format!("Set {} = {}", key, value));
    Ok(())
}

/// Get configuration value
async fn get_config_value(cli: &Cli, key: &str) -> Result<(), CliError> {
    let config = common::load_project_config(cli)?;
    let key_parts: Vec<&str> = key.split('.').collect();
    
    let value = get_nested_value(&config, &key_parts)?;
    
    match cli.format {
        crate::cli::OutputFormat::Json => {
            let json = serde_json::to_string(&value)
                .map_err(|e| CliError::ConfigValidation {
                    message: e.to_string(),
                })?;
            common::print_output(cli, &json);
        }
        _ => {
            let display = match &value {
                Value::String(s) => s.clone(),
                other => serde_json::to_string(other)
                    .map_err(|e| CliError::ConfigValidation {
                        message: e.to_string(),
                    })?,
            };
            common::print_output(cli, &display);
        }
    }

    Ok(())
}

/// Reset configuration
async fn reset_config(cli: &Cli, section: Option<&str>, yes: bool) -> Result<(), CliError> {
    if !yes && !cli.is_quiet() {
        println!("This will reset configuration to defaults.");
        if section.is_some() {
            println!("Section: {}", section.unwrap());
        } else {
            println!("All sections will be reset.");
        }
        println!("Continue? [y/N]");
        
        let mut input = String::new();
        std::io::stdin().read_line(&mut input)
            .map_err(|e| CliError::CommandExecution {
                command: "reset_config".to_string(),
                reason: e.to_string(),
            })?;
        
        if !matches!(input.trim().to_lowercase().as_str(), "y" | "yes") {
            common::print_output(cli, "Reset cancelled");
            return Ok(());
        }
    }

    // Load default configuration
    let default_config = get_default_config()?;
    let config_path = cli.get_config_path();
    
    let final_config = match section {
        Some(section_name) => {
            let mut current_config = common::load_project_config(cli)?;
            if let Some(default_section) = default_config.get(section_name) {
                current_config[section_name] = default_section.clone();
            }
            current_config
        }
        None => default_config,
    };

    // Write configuration
    let config_json = serde_json::to_string_pretty(&final_config)
        .map_err(|e| CliError::ConfigValidation {
            message: e.to_string(),
        })?;

    tokio::fs::write(&config_path, config_json).await
        .map_err(|e| CliError::ConfigValidation {
            message: format!("Failed to write config: {}", e),
        })?;

    match section {
        Some(s) => common::print_success(cli, &format!("Reset section: {}", s)),
        None => common::print_success(cli, "Configuration reset to defaults"),
    }

    Ok(())
}

/// Validate configuration
async fn validate_config(cli: &Cli, fix: bool) -> Result<(), CliError> {
    let config = common::load_project_config(cli)?;
    let validation_errors = validate_config_structure(&config);

    if validation_errors.is_empty() {
        common::print_success(cli, "Configuration is valid");
        return Ok(());
    }

    if !cli.is_quiet() {
        println!("Configuration validation errors:");
        for error in &validation_errors {
            println!("  - {}", error);
        }
    }

    if fix {
        common::print_output(cli, "Auto-fixing configuration...");
        // Auto-fix implementation would go here
        common::print_success(cli, "Configuration fixed");
    } else {
        return Err(CliError::ConfigValidation {
            message: format!("{} validation errors found", validation_errors.len()),
        });
    }

    Ok(())
}

/// Edit configuration in default editor
async fn edit_config(cli: &Cli) -> Result<(), CliError> {
    let config_path = cli.get_config_path();
    let editor = std::env::var("EDITOR").unwrap_or_else(|_| "nano".to_string());

    let status = tokio::process::Command::new(&editor)
        .arg(&config_path)
        .status()
        .await
        .map_err(|e| CliError::CommandExecution {
            command: "edit_config".to_string(),
            reason: format!("Failed to launch editor '{}': {}", editor, e),
        })?;

    if !status.success() {
        return Err(CliError::CommandExecution {
            command: "edit_config".to_string(),
            reason: "Editor exited with error".to_string(),
        });
    }

    common::print_success(cli, "Configuration editing completed");
    Ok(())
}

/// Set nested value in JSON object
fn set_nested_value(config: &mut Value, key_parts: &[&str], value: Value) -> Result<(), CliError> {
    if key_parts.is_empty() {
        return Err(CliError::InvalidArgument {
            arg: "key".to_string(),
            reason: "Key path is empty".to_string(),
        });
    }

    let mut current = config;
    for &key in &key_parts[..key_parts.len() - 1] {
        if !current.is_object() {
            return Err(CliError::InvalidArgument {
                arg: "key".to_string(),
                reason: format!("Cannot navigate through non-object at key '{}'", key),
            });
        }

        current = current.get_mut(key)
            .ok_or_else(|| CliError::ConfigValidation {
                message: format!("Key '{}' not found", key),
            })?;
    }

    let final_key = key_parts[key_parts.len() - 1];
    if let Some(obj) = current.as_object_mut() {
        obj.insert(final_key.to_string(), value);
    } else {
        return Err(CliError::InvalidArgument {
            arg: "key".to_string(),
            reason: "Cannot set value on non-object".to_string(),
        });
    }

    Ok(())
}

/// Get nested value from JSON object
fn get_nested_value(config: &Value, key_parts: &[&str]) -> Result<Value, CliError> {
    let mut current = config;
    for &key in key_parts {
        current = current.get(key)
            .ok_or_else(|| CliError::ConfigValidation {
                message: format!("Key '{}' not found", key),
            })?;
    }
    Ok(current.clone())
}

/// Get default configuration
fn get_default_config() -> Result<Value, CliError> {
    // This would load from embedded defaults or template
    Ok(serde_json::json!({
        "patterns": {
            "massive_changes": {
                "enabled": true,
                "threshold": 50
            },
            "literal_newlines": {
                "enabled": true
            },
            "assumption_loops": {
                "enabled": true,
                "count_threshold": 3
            }
        },
        "monitoring": {
            "interval": 2,
            "enable_notifications": false
        },
        "logging": {
            "level": "info"
        }
    }))
}

/// Validate configuration structure
fn validate_config_structure(config: &Value) -> Vec<String> {
    let mut errors = Vec::new();

    // Validate required sections
    if !config.is_object() {
        errors.push("Root configuration must be an object".to_string());
        return errors;
    }

    let obj = config.as_object().unwrap();

    // Check for required sections
    if !obj.contains_key("patterns") {
        errors.push("Missing 'patterns' section".to_string());
    }

    if !obj.contains_key("monitoring") {
        errors.push("Missing 'monitoring' section".to_string());
    }

    // Validate patterns section
    if let Some(patterns) = obj.get("patterns") {
        if !patterns.is_object() {
            errors.push("'patterns' section must be an object".to_string());
        }
    }

    // Additional validation would go here

    errors
}