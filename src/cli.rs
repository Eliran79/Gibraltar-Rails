use clap::{Parser, Subcommand, ValueEnum};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// `Gibraltar-Rails` - Real-time hallucination pattern detection for Claude Code
#[derive(Parser, Debug)]
#[command(
    name = "gibraltar-rails",
    version,
    about = "Real-time hallucination pattern detection for Claude Code",
    long_about = "Gibraltar-Rails monitors Claude Code sessions in real-time, detecting common hallucination patterns and providing non-intrusive warnings to improve development experience.",
    arg_required_else_help = true
)]
pub struct Cli {
    /// Global command to execute
    #[command(subcommand)]
    pub command: Commands,

    /// Enable verbose logging output
    #[arg(short, long, global = true)]
    pub verbose: bool,

    /// Quiet mode - suppress non-error output
    #[arg(short, long, global = true, conflicts_with = "verbose")]
    pub quiet: bool,

    /// Configuration file path
    #[arg(
        short,
        long,
        global = true,
        value_name = "PATH",
        help = "Path to configuration file (defaults to .claude/gibraltar-rails-config.json)"
    )]
    pub config: Option<PathBuf>,

    /// Project root directory path
    #[arg(
        short,
        long,
        global = true,
        value_name = "PATH",
        help = "Project root directory (defaults to current directory)"
    )]
    pub project: Option<PathBuf>,

    /// Output format for structured data
    #[arg(
        long,
        global = true,
        value_enum,
        default_value = "human",
        help = "Output format"
    )]
    pub format: OutputFormat,
}

/// Available CLI commands
#[derive(Subcommand, Debug)]
pub enum Commands {
    /// Start monitoring a Claude Code session
    Start {
        /// Background/daemon mode
        #[arg(short, long, help = "Run monitoring service in background")]
        daemon: bool,

        /// Session ID to monitor
        #[arg(
            short,
            long,
            value_name = "ID",
            help = "Specific session ID to monitor"
        )]
        session_id: Option<String>,

        /// Watch interval in seconds
        #[arg(
            short,
            long,
            default_value = "2",
            value_name = "SECONDS",
            help = "File watching poll interval"
        )]
        interval: u64,

        /// Enable real-time notifications
        #[arg(
            short,
            long,
            help = "Enable desktop notifications for warnings"
        )]
        notify: bool,

        /// Patterns to enable for this session
        #[arg(
            long,
            value_delimiter = ',',
            value_name = "PATTERN",
            help = "Comma-separated list of patterns to enable"
        )]
        patterns: Option<Vec<String>>,
    },

    /// Stop running monitoring service
    Stop {
        /// Session ID to stop
        #[arg(
            short,
            long,
            value_name = "ID",
            help = "Specific session ID to stop (defaults to all)"
        )]
        session_id: Option<String>,

        /// Force stop without graceful shutdown
        #[arg(short, long, help = "Force immediate shutdown")]
        force: bool,
    },

    /// Show monitoring service status
    Status {
        /// Show detailed status information
        #[arg(short, long, help = "Show detailed status information")]
        detailed: bool,

        /// Watch status continuously
        #[arg(short, long, help = "Continuously watch status")]
        watch: bool,

        /// Refresh interval for watch mode
        #[arg(
            long,
            default_value = "3",
            value_name = "SECONDS",
            help = "Status refresh interval for watch mode"
        )]
        refresh: u64,
    },

    /// Configure `Gibraltar-Rails` settings
    Config {
        #[command(subcommand)]
        action: ConfigAction,
    },

    /// Watch and display warnings in real-time
    Watch {
        /// Follow warnings as they appear
        #[arg(short, long, help = "Follow new warnings as they appear")]
        follow: bool,

        /// Number of recent warnings to show
        #[arg(
            short,
            long,
            default_value = "10",
            value_name = "COUNT",
            help = "Number of recent warnings to display"
        )]
        tail: usize,

        /// Filter warnings by pattern type
        #[arg(
            long,
            value_name = "PATTERN",
            help = "Filter warnings by pattern name"
        )]
        pattern: Option<String>,

        /// Filter warnings by severity level
        #[arg(
            long,
            value_enum,
            help = "Filter warnings by severity level"
        )]
        severity: Option<Severity>,
    },

    /// Test pattern detection against sample data
    TestPatterns {
        /// Input file or directory to test against
        #[arg(
            value_name = "INPUT",
            help = "Input JSONL file or directory to test patterns against"
        )]
        input: PathBuf,

        /// Specific patterns to test
        #[arg(
            long,
            value_delimiter = ',',
            value_name = "PATTERN",
            help = "Comma-separated list of patterns to test"
        )]
        patterns: Option<Vec<String>>,

        /// Generate sample test data
        #[arg(long, help = "Generate sample test data instead of running tests")]
        generate_samples: bool,

        /// Show pattern match details
        #[arg(long, help = "Show detailed pattern matching information")]
        verbose_matches: bool,
    },

    /// Manage hook integration with Claude Code
    Hook {
        #[command(subcommand)]
        action: HookAction,
    },

    /// Generate shell completions
    Completion {
        /// Shell to generate completions for
        #[arg(value_enum, help = "Shell to generate completions for")]
        shell: Shell,
    },

    /// Initialize `Gibraltar-Rails` in current project
    Init {
        /// Skip interactive configuration
        #[arg(short, long, help = "Use default configuration without prompts")]
        yes: bool,

        /// Template to use for initialization
        #[arg(
            short,
            long,
            value_enum,
            default_value = "standard",
            help = "Configuration template to use"
        )]
        template: InitTemplate,

        /// Overwrite existing configuration
        #[arg(long, help = "Overwrite existing configuration files")]
        force: bool,
    },
}

/// Configuration management actions
#[derive(Subcommand, Debug)]
pub enum ConfigAction {
    /// Show current configuration
    Show {
        /// Show only specific configuration section
        #[arg(value_name = "SECTION", help = "Show specific configuration section")]
        section: Option<String>,
    },

    /// Set configuration value
    Set {
        /// Configuration key to set
        #[arg(value_name = "KEY", help = "Configuration key (e.g., patterns.massive_changes.enabled)")]
        key: String,

        /// Configuration value to set
        #[arg(value_name = "VALUE", help = "Configuration value")]
        value: String,
    },

    /// Get configuration value
    Get {
        /// Configuration key to get
        #[arg(value_name = "KEY", help = "Configuration key to retrieve")]
        key: String,
    },

    /// Reset configuration to defaults
    Reset {
        /// Specific section to reset
        #[arg(value_name = "SECTION", help = "Specific section to reset (resets all if not specified)")]
        section: Option<String>,

        /// Skip confirmation prompt
        #[arg(short, long, help = "Skip confirmation prompt")]
        yes: bool,
    },

    /// Validate current configuration
    Validate {
        /// Fix validation errors automatically
        #[arg(short, long, help = "Automatically fix validation errors")]
        fix: bool,
    },

    /// Edit configuration in default editor
    Edit,
}

/// Hook integration actions
#[derive(Subcommand, Debug)]
pub enum HookAction {
    /// Install Claude Code hooks
    Install {
        /// Hook types to install
        #[arg(
            long,
            value_delimiter = ',',
            value_enum,
            help = "Hook types to install"
        )]
        hooks: Option<Vec<HookType>>,

        /// Claude Code installation path
        #[arg(
            long,
            value_name = "PATH",
            help = "Path to Claude Code installation"
        )]
        claude_path: Option<PathBuf>,
    },

    /// Remove installed hooks
    Remove {
        /// Remove all hooks
        #[arg(short, long, help = "Remove all installed hooks")]
        all: bool,

        /// Specific hook types to remove
        #[arg(
            long,
            value_delimiter = ',',
            value_enum,
            help = "Specific hook types to remove"
        )]
        hooks: Option<Vec<HookType>>,
    },

    /// Check hook installation status
    Status,

    /// Test hook functionality
    Test {
        /// Hook type to test
        #[arg(value_enum, help = "Hook type to test")]
        hook_type: HookType,
    },
}

/// Output format options
#[derive(ValueEnum, Clone, Debug, Serialize, Deserialize)]
pub enum OutputFormat {
    /// Human-readable output
    Human,
    /// JSON output
    Json,
    /// YAML output
    Yaml,
    /// Table format
    Table,
}

/// Warning severity levels
#[derive(ValueEnum, Clone, Debug, Serialize, Deserialize)]
pub enum Severity {
    Low,
    Medium,
    High,
    Critical,
}

/// Supported shell types for completions
#[derive(ValueEnum, Clone, Debug)]
pub enum Shell {
    Bash,
    Zsh,
    Fish,
    PowerShell,
    Elvish,
}

/// Hook types for Claude Code integration
#[derive(ValueEnum, Clone, Debug)]
pub enum HookType {
    SessionStart,
    SessionEnd,
    Notification,
    FileChange,
}

/// Initialization templates
#[derive(ValueEnum, Clone, Debug)]
pub enum InitTemplate {
    /// Standard configuration with common patterns
    Standard,
    /// Minimal configuration with essential patterns only
    Minimal,
    /// Comprehensive configuration with all available patterns
    Comprehensive,
    /// Custom template from file
    Custom,
}

/// CLI parsing and validation logic
impl Cli {
    /// Parse CLI arguments and perform validation
    pub fn parse_and_validate() -> Result<Self, crate::errors::CliError> {
        let cli = Self::parse();
        cli.validate()?;
        Ok(cli)
    }

    /// Validate CLI arguments for consistency and correctness
    pub fn validate(&self) -> Result<(), crate::errors::CliError> {
        // Validate project path exists if specified
        if let Some(project_path) = &self.project {
            if !project_path.exists() {
                return Err(crate::errors::CliError::InvalidProjectPath {
                    path: project_path.clone(),
                    reason: "Path does not exist".to_string(),
                });
            }
        }

        // Validate config path if specified
        if let Some(config_path) = &self.config {
            if let Some(parent) = config_path.parent() {
                if !parent.exists() {
                    return Err(crate::errors::CliError::InvalidConfigPath {
                        path: config_path.clone(),
                        reason: "Parent directory does not exist".to_string(),
                    });
                }
            }
        }

        // Command-specific validation
        match &self.command {
            Commands::Start { interval, patterns, .. } => {
                if *interval == 0 {
                    return Err(crate::errors::CliError::InvalidArgument {
                        arg: "interval".to_string(),
                        reason: "Interval must be greater than 0".to_string(),
                    });
                }

                if let Some(patterns) = patterns {
                    for pattern in patterns {
                        if pattern.trim().is_empty() {
                            return Err(crate::errors::CliError::InvalidArgument {
                                arg: "patterns".to_string(),
                                reason: "Pattern names cannot be empty".to_string(),
                            });
                        }
                    }
                }
            }
            Commands::Watch { tail, .. } => {
                if *tail == 0 {
                    return Err(crate::errors::CliError::InvalidArgument {
                        arg: "tail".to_string(),
                        reason: "Tail count must be greater than 0".to_string(),
                    });
                }
            }
            Commands::TestPatterns { input, .. } => {
                if !input.exists() {
                    return Err(crate::errors::CliError::InvalidArgument {
                        arg: "input".to_string(),
                        reason: "Input path does not exist".to_string(),
                    });
                }
            }
            _ => {}
        }

        Ok(())
    }

    /// Get effective project path (specified or current directory)
    pub fn get_project_path(&self) -> PathBuf {
        self.project
            .clone()
            .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")))
    }

    /// Get effective config path with proper defaults
    pub fn get_config_path(&self) -> PathBuf {
        if let Some(config_path) = &self.config {
            config_path.clone()
        } else {
            let project_path = self.get_project_path();
            project_path.join(".claude").join("gibraltar-rails-config.json")
        }
    }

    /// Check if running in quiet mode
    pub fn is_quiet(&self) -> bool {
        self.quiet && !self.verbose
    }

    /// Get log level based on verbose/quiet flags
    pub fn get_log_level(&self) -> log::LevelFilter {
        match (self.verbose, self.quiet) {
            (true, _) => log::LevelFilter::Debug,
            (false, true) => log::LevelFilter::Warn,
            (false, false) => log::LevelFilter::Info,
        }
    }
}

/// Environment variable configuration
pub struct EnvConfig;

impl EnvConfig {
    pub const PROJECT_PATH: &'static str = "CLAUDERAILS_PROJECT_PATH";
    pub const CONFIG_PATH: &'static str = "CLAUDERAILS_CONFIG_PATH";
    pub const LOG_LEVEL: &'static str = "CLAUDERAILS_LOG_LEVEL";
    pub const ENABLE_NOTIFICATIONS: &'static str = "CLAUDERAILS_ENABLE_NOTIFICATIONS";
    pub const DEFAULT_PATTERNS: &'static str = "CLAUDERAILS_DEFAULT_PATTERNS";

    /// Load environment variables into CLI defaults
    pub fn load_defaults() -> (Option<PathBuf>, Option<PathBuf>) {
        let project_path = std::env::var(Self::PROJECT_PATH)
            .ok()
            .map(PathBuf::from);

        let config_path = std::env::var(Self::CONFIG_PATH)
            .ok()
            .map(PathBuf::from);

        (project_path, config_path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::CommandFactory;

    #[test]
    fn verify_cli_structure() {
        // Verify CLI can be constructed
        Cli::command().debug_assert();
    }

    #[test]
    fn test_cli_parsing() {
        // Test basic command parsing
        let args = vec!["gibraltar-rails", "status"];
        let cli = Cli::try_parse_from(args).unwrap();
        
        assert!(matches!(cli.command, Commands::Status { .. }));
        assert!(!cli.verbose);
        assert!(!cli.quiet);
    }

    #[test]
    fn test_global_flags() {
        let args = vec!["gibraltar-rails", "--verbose", "--project", "/tmp", "status"];
        let cli = Cli::try_parse_from(args).unwrap();
        
        assert!(cli.verbose);
        assert_eq!(cli.project, Some(PathBuf::from("/tmp")));
    }

    #[test]
    fn test_validation() {
        let mut cli = Cli {
            command: Commands::Start {
                daemon: false,
                session_id: None,
                interval: 0, // Invalid - should fail validation
                notify: false,
                patterns: None,
            },
            verbose: false,
            quiet: false,
            config: None,
            project: None,
            format: OutputFormat::Human,
        };

        assert!(cli.validate().is_err());

        // Fix the interval
        if let Commands::Start { ref mut interval, .. } = cli.command {
            *interval = 2;
        }

        assert!(cli.validate().is_ok());
    }
}