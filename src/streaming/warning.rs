//! Non-blocking warning writer
//!
//! Writes warning messages to `.claude/gibraltar-rails-warnings.json` for Claude Code hook integration.

use crate::errors::GibraltarRailsError;
use crate::types::warnings::{Warning, WarningsOutput, Platform};
use chrono::Utc;
use std::path::{Path, PathBuf};
use tokio::fs;
use tokio::sync::Mutex;
use std::sync::Arc;

/// Warning writer for Claude Code integration
#[derive(Debug, Clone)]
pub struct WarningWriter {
    warnings_file: PathBuf,
    project_path: PathBuf,
    session_id: Option<String>,
    buffer: Arc<Mutex<Vec<Warning>>>,
}

impl WarningWriter {
    /// Create new warning writer
    pub fn new(project_path: PathBuf, session_id: Option<String>) -> Result<Self, GibraltarRailsError> {
        let claude_dir = project_path.join(".claude");
        let warnings_file = claude_dir.join("gibraltar-rails-warnings.json");
        
        Ok(Self {
            warnings_file,
            project_path,
            session_id,
            buffer: Arc::new(Mutex::new(Vec::new())),
        })
    }

    /// Add a warning to the buffer
    pub async fn add_warning(&self, warning: Warning) -> Result<(), GibraltarRailsError> {
        let mut buffer = self.buffer.lock().await;
        buffer.push(warning);
        Ok(())
    }

    /// Flush buffered warnings to file
    pub async fn flush(&self) -> Result<(), GibraltarRailsError> {
        let buffer = self.buffer.lock().await;
        
        if buffer.is_empty() {
            return Ok(());
        }
        
        // Load existing warnings or create new structure
        let mut warnings_output = self.load_existing_warnings().await
            .unwrap_or_else(|_| WarningsOutput::default());
        
        // Add new warnings
        for warning in buffer.iter() {
            warnings_output.warnings.push(warning.clone());
            warnings_output.summary.add_warning(warning);
        }
        
        // Update metadata
        warnings_output.generated_at = Utc::now();
        warnings_output.project_path = Some(self.project_path.to_string_lossy().to_string());
        warnings_output.session_id = self.session_id.clone();
        warnings_output.metadata.gibraltar_rails_version = Some(env!("CARGO_PKG_VERSION").to_string());
        warnings_output.metadata.platform = Some(self.get_current_platform());
        
        // Write to file
        self.write_warnings_file(&warnings_output).await?;
        
        // Clear buffer after successful write
        drop(buffer);
        let mut buffer = self.buffer.lock().await;
        buffer.clear();
        
        Ok(())
    }

    /// Write a single warning immediately (non-buffered)
    pub async fn write_immediate(&self, warning: Warning) -> Result<(), GibraltarRailsError> {
        self.add_warning(warning).await?;
        self.flush().await
    }

    /// Load existing warnings from file
    async fn load_existing_warnings(&self) -> Result<WarningsOutput, GibraltarRailsError> {
        if !self.warnings_file.exists() {
            return Ok(WarningsOutput::default());
        }
        
        let content = fs::read_to_string(&self.warnings_file).await
            .map_err(|e| GibraltarRailsError::FileOperation {
                path: self.warnings_file.clone(),
                source: e,
            })?;
        
        serde_json::from_str(&content)
            .map_err(|e| GibraltarRailsError::WarningFile {
                operation: "parse_existing_warnings".to_string(),
                source: Box::new(e),
            })
    }

    /// Write warnings output to file
    async fn write_warnings_file(&self, warnings: &WarningsOutput) -> Result<(), GibraltarRailsError> {
        // Ensure .claude directory exists
        if let Some(parent) = self.warnings_file.parent() {
            fs::create_dir_all(parent).await
                .map_err(|e| GibraltarRailsError::FileOperation {
                    path: parent.to_path_buf(),
                    source: e,
                })?;
        }
        
        let content = serde_json::to_string_pretty(warnings)
            .map_err(|e| GibraltarRailsError::WarningFile {
                operation: "serialize_warnings".to_string(),
                source: Box::new(e),
            })?;
        
        fs::write(&self.warnings_file, content).await
            .map_err(|e| GibraltarRailsError::FileOperation {
                path: self.warnings_file.clone(),
                source: e,
            })?;
        
        Ok(())
    }

    /// Get current platform
    fn get_current_platform(&self) -> Platform {
        #[cfg(target_os = "linux")]
        {
            Platform::Linux
        }
        
        #[cfg(target_os = "macos")]
        {
            Platform::Macos
        }
        
        #[cfg(target_os = "windows")]
        {
            Platform::Windows
        }
        
        #[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
        {
            Platform::Linux // Default fallback
        }
    }

    /// Get warnings file path
    pub fn warnings_file_path(&self) -> &Path {
        &self.warnings_file
    }

    /// Check if warnings file exists
    pub fn warnings_file_exists(&self) -> bool {
        self.warnings_file.exists()
    }

    /// Clear all warnings from file
    pub async fn clear_warnings(&self) -> Result<(), GibraltarRailsError> {
        if self.warnings_file.exists() {
            fs::remove_file(&self.warnings_file).await
                .map_err(|e| GibraltarRailsError::FileOperation {
                    path: self.warnings_file.clone(),
                    source: e,
                })?;
        }
        
        // Also clear buffer
        let mut buffer = self.buffer.lock().await;
        buffer.clear();
        
        Ok(())
    }

    /// Get warning count from file
    pub async fn get_warning_count(&self) -> Result<usize, GibraltarRailsError> {
        match self.load_existing_warnings().await {
            Ok(warnings) => Ok(warnings.warnings.len()),
            Err(_) => Ok(0),
        }
    }
}