// use clap::Parser; // Unused import - Parser functionality handled in cli.rs
use std::process;

mod cli;
mod commands;
mod config;
mod errors;
mod patterns;
mod logging;
mod health;
mod resources;
mod streaming;
mod platform;
mod types;

use cli::Cli;
use errors::CliError;

/// Main entry point for `Gibraltar-Rails` CLI
#[tokio::main]
async fn main() {
    // Parse CLI arguments with validation
    let cli = match Cli::parse_and_validate() {
        Ok(cli) => cli,
        Err(err) => {
            eprintln!("Error: {}", err);
            if let Some(suggestion) = get_error_suggestion(&err) {
                eprintln!("Suggestion: {}", suggestion);
            }
            process::exit(1);
        }
    };

    // Initialize logging
    if let Err(err) = logging::init(cli.get_log_level()) {
        eprintln!("Failed to initialize logging: {}", err);
        process::exit(1);
    }

    // Execute the command
    if let Err(err) = execute_command(&cli).await {
        log::error!("Command execution failed: {}", err);
        if !cli.is_quiet() {
            eprintln!("Error: {}", err);
            if let Some(suggestion) = get_error_suggestion(&err) {
                eprintln!("Suggestion: {}", suggestion);
            }
        }
        
        let exit_code = get_exit_code(&err);
        process::exit(exit_code);
    }
}

/// Execute the parsed CLI command
async fn execute_command(cli: &Cli) -> Result<(), CliError> {
    match &cli.command {
        cli::Commands::Start { .. } => commands::start::execute(cli).await,
        cli::Commands::Stop { .. } => commands::stop::execute(cli).await,
        cli::Commands::Status { .. } => commands::status::execute(cli).await,
        cli::Commands::Config { action } => commands::config::execute(cli, action).await,
        cli::Commands::Watch { .. } => commands::watch::execute(cli).await,
        cli::Commands::TestPatterns { .. } => commands::test_patterns::execute(cli).await,
        cli::Commands::Hook { action } => commands::hook::execute(cli, action).await,
        cli::Commands::Completion { shell } => commands::completion::execute(cli, shell),
        cli::Commands::Init { .. } => commands::init::execute(cli).await,
    }
}

/// Get helpful error suggestions for common issues
fn get_error_suggestion(err: &CliError) -> Option<String> {
    match err {
        CliError::InvalidProjectPath { path, .. } => {
            Some(format!(
                "Try creating the directory first: mkdir -p '{}'", 
                path.display()
            ))
        }
        CliError::InvalidConfigPath { path, .. } => {
            Some(format!(
                "Initialize the project first: gibraltar-rails init --project '{}'", 
                path.parent().unwrap_or(path).display()
            ))
        }
        CliError::ConfigValidation { .. } => {
            Some("Run 'gibraltar-rails config validate --fix' to automatically fix issues".to_string())
        }
        CliError::HookIntegration { .. } => {
            Some("Check Claude Code installation path with 'gibraltar-rails hook status'".to_string())
        }
        CliError::ServiceManagement { operation, .. } if operation.contains("stop") => {
            Some("Check service status with 'gibraltar-rails status' first".to_string())
        }
        _ => None,
    }
}

/// Map CLI errors to appropriate exit codes
fn get_exit_code(err: &CliError) -> i32 {
    match err {
        CliError::InvalidArgument { .. } => 2,
        CliError::InvalidProjectPath { .. } => 3,
        CliError::InvalidConfigPath { .. } => 4,
        CliError::ConfigValidation { .. } => 5,
        CliError::CommandExecution { .. } => 6,
        CliError::HookIntegration { .. } => 7,
        CliError::PatternTesting { .. } => 8,
        CliError::ServiceManagement { .. } => 9,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_exit_code_mapping() {
        let err = CliError::InvalidArgument {
            arg: "test".to_string(),
            reason: "invalid".to_string(),
        };
        assert_eq!(get_exit_code(&err), 2);
    }

    #[test]
    fn test_error_suggestions() {
        let err = CliError::ConfigValidation {
            message: "test".to_string(),
        };
        let suggestion = get_error_suggestion(&err);
        assert!(suggestion.is_some());
        assert!(suggestion.unwrap().contains("validate --fix"));
    }
}