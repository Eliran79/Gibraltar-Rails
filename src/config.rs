//! Configuration management for `Gibraltar-Rails`
//!
//! This module handles loading, validation, and management of `Gibraltar-Rails`
//! configuration files.

use crate::errors::CliError;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// Main configuration structure
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Config {
    pub patterns: PatternConfig,
    pub monitoring: MonitoringConfig,
    pub logging: Option<LoggingConfig>,
    pub notifications: Option<NotificationConfig>,
}

/// Pattern detection configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PatternConfig {
    pub massive_changes: Option<MassiveChangesConfig>,
    pub literal_newlines: Option<LiteralNewlinesConfig>,
    pub assumption_loops: Option<AssumptionLoopsConfig>,
    pub code_duplication: Option<CodeDuplicationConfig>,
    pub repetitive_fixing: Option<RepetitiveFixingConfig>,
}

/// Massive changes pattern configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MassiveChangesConfig {
    pub enabled: bool,
    pub threshold: u32,
    pub severity: Option<String>,
}

/// Literal newlines pattern configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LiteralNewlinesConfig {
    pub enabled: bool,
    pub severity: Option<String>,
}

/// Assumption loops pattern configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AssumptionLoopsConfig {
    pub enabled: bool,
    pub count_threshold: u32,
    pub severity: Option<String>,
}

/// Code duplication pattern configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CodeDuplicationConfig {
    pub enabled: bool,
    pub severity: Option<String>,
}

/// Repetitive fixing pattern configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RepetitiveFixingConfig {
    pub enabled: bool,
    pub severity: Option<String>,
}

/// Monitoring configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MonitoringConfig {
    pub interval: u64,
    pub enable_notifications: bool,
    pub max_memory_mb: Option<u64>,
}

/// Logging configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LoggingConfig {
    pub level: String,
    pub file: Option<PathBuf>,
}

/// Notification configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NotificationConfig {
    pub desktop_notifications: bool,
    pub warning_aggregation: bool,
    pub sound_enabled: Option<bool>,
}

impl Config {
    /// Load configuration from file
    pub async fn load_from_file(path: &PathBuf) -> Result<Self, CliError> {
        let content = tokio::fs::read_to_string(path).await
            .map_err(|e| CliError::ConfigValidation {
                message: format!("Failed to read config file: {}", e),
            })?;

        serde_json::from_str(&content)
            .map_err(|e| CliError::ConfigValidation {
                message: format!("Invalid JSON in config file: {}", e),
            })
    }

    /// Save configuration to file
    pub async fn save_to_file(&self, path: &PathBuf) -> Result<(), CliError> {
        let content = serde_json::to_string_pretty(self)
            .map_err(|e| CliError::ConfigValidation {
                message: format!("Failed to serialize config: {}", e),
            })?;

        // Ensure parent directory exists
        if let Some(parent) = path.parent() {
            tokio::fs::create_dir_all(parent).await
                .map_err(|e| CliError::ConfigValidation {
                    message: format!("Failed to create config directory: {}", e),
                })?;
        }

        tokio::fs::write(path, content).await
            .map_err(|e| CliError::ConfigValidation {
                message: format!("Failed to write config file: {}", e),
            })
    }

    /// Validate configuration structure and values
    pub fn validate(&self) -> Result<(), CliError> {
        // Validate monitoring interval
        if self.monitoring.interval == 0 {
            return Err(CliError::ConfigValidation {
                message: "Monitoring interval must be greater than 0".to_string(),
            });
        }

        if self.monitoring.interval > 3600 {
            return Err(CliError::ConfigValidation {
                message: "Monitoring interval cannot exceed 1 hour (3600 seconds)".to_string(),
            });
        }

        // Validate memory limit
        if let Some(max_memory) = self.monitoring.max_memory_mb {
            if max_memory == 0 {
                return Err(CliError::ConfigValidation {
                    message: "Memory limit must be greater than 0".to_string(),
                });
            }

            if max_memory > 1024 {
                return Err(CliError::ConfigValidation {
                    message: "Memory limit cannot exceed 1024 MB".to_string(),
                });
            }
        }

        // Validate pattern thresholds
        if let Some(ref massive_changes) = self.patterns.massive_changes {
            if massive_changes.enabled && massive_changes.threshold == 0 {
                return Err(CliError::ConfigValidation {
                    message: "Massive changes threshold must be greater than 0".to_string(),
                });
            }
        }

        if let Some(ref assumption_loops) = self.patterns.assumption_loops {
            if assumption_loops.enabled && assumption_loops.count_threshold == 0 {
                return Err(CliError::ConfigValidation {
                    message: "Assumption loops count threshold must be greater than 0".to_string(),
                });
            }
        }

        // Validate logging level
        if let Some(ref logging) = self.logging {
            match logging.level.to_lowercase().as_str() {
                "error" | "warn" | "info" | "debug" | "trace" => {}
                _ => return Err(CliError::ConfigValidation {
                    message: format!("Invalid log level: {}", logging.level),
                }),
            }
        }

        Ok(())
    }

    /// Get default configuration
    pub fn default() -> Self {
        Config {
            patterns: PatternConfig {
                massive_changes: Some(MassiveChangesConfig {
                    enabled: true,
                    threshold: 50,
                    severity: Some("high".to_string()),
                }),
                literal_newlines: Some(LiteralNewlinesConfig {
                    enabled: true,
                    severity: Some("medium".to_string()),
                }),
                assumption_loops: Some(AssumptionLoopsConfig {
                    enabled: true,
                    count_threshold: 3,
                    severity: Some("high".to_string()),
                }),
                code_duplication: Some(CodeDuplicationConfig {
                    enabled: true,
                    severity: Some("medium".to_string()),
                }),
                repetitive_fixing: Some(RepetitiveFixingConfig {
                    enabled: false,
                    severity: Some("low".to_string()),
                }),
            },
            monitoring: MonitoringConfig {
                interval: 2,
                enable_notifications: false,
                max_memory_mb: Some(100),
            },
            logging: Some(LoggingConfig {
                level: "info".to_string(),
                file: None,
            }),
            notifications: Some(NotificationConfig {
                desktop_notifications: false,
                warning_aggregation: true,
                sound_enabled: Some(false),
            }),
        }
    }

    /// Merge with another configuration (other takes precedence)
    pub fn merge_with(&mut self, other: &Config) {
        // Merge patterns
        if other.patterns.massive_changes.is_some() {
            self.patterns.massive_changes = other.patterns.massive_changes.clone();
        }
        if other.patterns.literal_newlines.is_some() {
            self.patterns.literal_newlines = other.patterns.literal_newlines.clone();
        }
        if other.patterns.assumption_loops.is_some() {
            self.patterns.assumption_loops = other.patterns.assumption_loops.clone();
        }
        if other.patterns.code_duplication.is_some() {
            self.patterns.code_duplication = other.patterns.code_duplication.clone();
        }
        if other.patterns.repetitive_fixing.is_some() {
            self.patterns.repetitive_fixing = other.patterns.repetitive_fixing.clone();
        }

        // Merge monitoring (always replace)
        self.monitoring = other.monitoring.clone();

        // Merge optional sections
        if other.logging.is_some() {
            self.logging = other.logging.clone();
        }
        if other.notifications.is_some() {
            self.notifications = other.notifications.clone();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::NamedTempFile;

    #[tokio::test]
    async fn test_config_serialization() {
        let config = Config::default();
        let json = serde_json::to_string(&config).unwrap();
        let deserialized: Config = serde_json::from_str(&json).unwrap();
        
        assert_eq!(config.monitoring.interval, deserialized.monitoring.interval);
        assert!(deserialized.patterns.massive_changes.is_some());
    }

    #[tokio::test]
    async fn test_config_validation() {
        let mut config = Config::default();
        
        // Valid config should pass
        assert!(config.validate().is_ok());
        
        // Invalid interval should fail
        config.monitoring.interval = 0;
        assert!(config.validate().is_err());
    }

    #[tokio::test]
    async fn test_config_file_operations() {
        let temp_file = NamedTempFile::new().unwrap();
        let config_path = temp_file.path().to_path_buf();
        
        let config = Config::default();
        
        // Test save
        assert!(config.save_to_file(&config_path).await.is_ok());
        
        // Test load
        let loaded_config = Config::load_from_file(&config_path).await.unwrap();
        assert_eq!(config.monitoring.interval, loaded_config.monitoring.interval);
    }
}