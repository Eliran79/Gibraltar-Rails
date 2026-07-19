//! Project initialization command implementation

use crate::cli::{Cli, Commands, InitTemplate};
use crate::commands::common;
use crate::errors::CliError;
use serde_json::json;

/// Execute the init command
pub async fn execute(cli: &Cli) -> Result<(), CliError> {
    let Commands::Init { yes, template, force } = &cli.command else {
        unreachable!("Init command handler called with wrong command type");
    };

    let project_path = cli.get_project_path();
    let claude_dir = project_path.join(".claude");

    // Check if already initialized
    let config_file = claude_dir.join("gibraltar-rails-config.json");
    if config_file.exists() && !force {
        return Err(CliError::CommandExecution {
            command: "init".to_string(),
            reason: "Project already initialized. Use --force to reinitialize".to_string(),
        });
    }

    // Create .claude directory
    common::ensure_claude_directory(&project_path)?;

    // Interactive or automatic configuration
    let config = if *yes {
        get_template_config(template)?
    } else {
        interactive_config(cli, template).await?
    };

    // Write configuration file
    let config_json = serde_json::to_string_pretty(&config)
        .map_err(|e| CliError::CommandExecution {
            command: "init".to_string(),
            reason: format!("Failed to serialize config: {}", e),
        })?;

    tokio::fs::write(&config_file, config_json).await
        .map_err(|e| CliError::CommandExecution {
            command: "init".to_string(),
            reason: format!("Failed to write config: {}", e),
        })?;

    // Create additional files
    create_initial_files(&claude_dir).await?;

    common::print_success(cli, "Gibraltar-Rails initialized successfully!");
    
    if !cli.is_quiet() {
        println!();
        println!("Next steps:");
        println!("  1. Start monitoring: gibraltar-rails start");
        println!("  2. View status: gibraltar-rails status");
        println!("  3. Configure patterns: gibraltar-rails config show");
    }

    Ok(())
}

/// Get configuration based on template
fn get_template_config(template: &InitTemplate) -> Result<serde_json::Value, CliError> {
    let config = match template {
        InitTemplate::Minimal => json!({
            "patterns": {
                "massive_changes": {
                    "enabled": true,
                    "threshold": 50
                },
                "literal_newlines": {
                    "enabled": true
                }
            },
            "monitoring": {
                "interval": 2,
                "enable_notifications": false
            }
        }),
        InitTemplate::Standard => json!({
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
                },
                "code_duplication": {
                    "enabled": true
                }
            },
            "monitoring": {
                "interval": 2,
                "enable_notifications": false
            },
            "logging": {
                "level": "info"
            }
        }),
        InitTemplate::Comprehensive => json!({
            "patterns": {
                "massive_changes": {
                    "enabled": true,
                    "threshold": 50,
                    "severity": "high"
                },
                "literal_newlines": {
                    "enabled": true,
                    "severity": "medium"
                },
                "assumption_loops": {
                    "enabled": true,
                    "count_threshold": 3,
                    "severity": "high"
                },
                "code_duplication": {
                    "enabled": true,
                    "severity": "medium"
                },
                "repetitive_fixing": {
                    "enabled": true,
                    "severity": "low"
                }
            },
            "monitoring": {
                "interval": 1,
                "enable_notifications": true,
                "max_memory_mb": 100
            },
            "logging": {
                "level": "debug"
            },
            "notifications": {
                "desktop_notifications": true,
                "warning_aggregation": true
            }
        }),
        InitTemplate::Custom => {
            return Err(CliError::CommandExecution {
                command: "init".to_string(),
                reason: "Custom templates not yet implemented".to_string(),
            });
        }
    };

    Ok(config)
}

/// Interactive configuration setup
async fn interactive_config(
    cli: &Cli, 
    template: &InitTemplate
) -> Result<serde_json::Value, CliError> {
    if cli.is_quiet() {
        // Fall back to template config if in quiet mode
        return get_template_config(template);
    }

    println!("Gibraltar-Rails Project Initialization");
    println!("==================================");
    println!();

    let mut config = get_template_config(template)?;

    // Ask about notifications
    println!("Enable desktop notifications? [y/N]");
    let mut input = String::new();
    std::io::stdin().read_line(&mut input)
        .map_err(|e| CliError::CommandExecution {
            command: "init".to_string(),
            reason: e.to_string(),
        })?;

    let enable_notifications = matches!(input.trim().to_lowercase().as_str(), "y" | "yes");
    config["monitoring"]["enable_notifications"] = json!(enable_notifications);

    // Ask about monitoring interval
    println!("Monitoring interval in seconds [2]:");
    input.clear();
    std::io::stdin().read_line(&mut input)
        .map_err(|e| CliError::CommandExecution {
            command: "init".to_string(),
            reason: e.to_string(),
        })?;

    if let Ok(interval) = input.trim().parse::<u64>() {
        if interval > 0 && interval <= 60 {
            config["monitoring"]["interval"] = json!(interval);
        }
    }

    Ok(config)
}

/// Create initial project files
async fn create_initial_files(claude_dir: &std::path::Path) -> Result<(), CliError> {
    // Create empty warnings file
    let warnings_file = claude_dir.join("gibraltar-rails-warnings.json");
    let initial_warnings = json!({
        "version": "1.0",
        "warnings": [],
        "metadata": {
            "created": chrono::Utc::now().to_rfc3339(),
            "total_count": 0
        }
    });

    let warnings_json = serde_json::to_string_pretty(&initial_warnings)
        .map_err(|e| CliError::CommandExecution {
            command: "create_warnings_file".to_string(),
            reason: e.to_string(),
        })?;

    tokio::fs::write(&warnings_file, warnings_json).await
        .map_err(|e| CliError::CommandExecution {
            command: "create_warnings_file".to_string(),
            reason: e.to_string(),
        })?;

    // Create .gitignore entry if git repo
    let gitignore_path = claude_dir.parent().unwrap().join(".gitignore");
    if gitignore_path.exists() {
        let current_gitignore = tokio::fs::read_to_string(&gitignore_path).await
            .unwrap_or_default();

        if !current_gitignore.contains("gibraltar-rails") {
            let gitignore_entry = "\n# Gibraltar-Rails monitoring files\n.claude/gibraltar-rails-warnings.json\n.claude/gibraltar-rails.log\n.claude/gibraltar-rails.pid\n";
            
            tokio::fs::write(&gitignore_path, current_gitignore + gitignore_entry).await
                .map_err(|e| CliError::CommandExecution {
                    command: "update_gitignore".to_string(),
                    reason: e.to_string(),
                })?;
        }
    }

    Ok(())
}