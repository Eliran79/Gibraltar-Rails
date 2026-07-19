//! High-performance streaming message processing module for `Gibraltar-Rails`
//! 
//! This module implements the streaming algorithms specified in the design document,
//! providing real-time JSONL parsing, pattern detection, and warning generation
//! with strict performance constraints (<50MB RAM, <5% CPU, <30s latency).

pub mod parser;
pub mod detector;
pub mod session;
pub mod monitor;
pub mod warning;
pub mod metrics;
pub mod file_handler;
pub mod async_io;

use std::sync::Arc;
use tokio::sync::{Semaphore, Mutex};
use crate::types::warnings::{PatternType, Severity};

/// Core streaming processor coordinating all components
pub struct StreamingProcessor {
    /// JSONL parser with zero-copy optimizations
    parser: parser::StreamingJsonlParser,
    /// Pattern detection engine with sliding windows (wrapped in Mutex for interior mutability)
    detector: Arc<Mutex<detector::PatternDetector>>,
    /// Session state manager with memory bounds
    sessions: Arc<session::SessionManager>,
    /// File system monitor with debouncing
    monitor: monitor::FileMonitor,
    /// Non-blocking warning writer
    warnings: Arc<warning::WarningWriter>,
    /// Performance metrics collector
    metrics: Arc<metrics::MetricsCollector>,
    /// Concurrency limiter
    semaphore: Arc<Semaphore>,
}

impl StreamingProcessor {
    /// Maximum concurrent sessions to process
    const MAX_CONCURRENT_SESSIONS: usize = 10;
    
    /// Create new streaming processor with project configuration
    pub fn new(project_path: std::path::PathBuf, session_id: Option<String>) -> Result<Self, crate::errors::GibraltarRailsError> {
        Ok(Self {
            parser: parser::StreamingJsonlParser::new()?,
            detector: Arc::new(Mutex::new(detector::PatternDetector::new()?)),
            sessions: Arc::new(session::SessionManager::new()?),
            monitor: monitor::FileMonitor::new()?,
            warnings: Arc::new(warning::WarningWriter::new(project_path, session_id)?),
            metrics: Arc::new(metrics::MetricsCollector::new()),
            semaphore: Arc::new(Semaphore::new(Self::MAX_CONCURRENT_SESSIONS)),
        })
    }
    
    /// Process a JSONL session file with streaming
    pub async fn process_session(
        &self,
        session_path: std::path::PathBuf,
    ) -> Result<(), crate::errors::GibraltarRailsError> {
        // Acquire semaphore permit for concurrency control
        let _permit = self.semaphore.acquire().await
            .map_err(|e| crate::errors::GibraltarRailsError::Streaming(
                format!("Failed to acquire semaphore: {}", e)
            ))?;
        
        // Start metrics collection
        let start = std::time::Instant::now();
        
        // Process file with streaming parser
        let session_id = self.extract_session_id(&session_path)?;
        let message_count = 0;
        
        // Clone references for the closure
        let _detector = self.detector.clone();
        let _warnings_writer = self.warnings.clone();
        let sessions = self.sessions.clone();
        let metrics = self.metrics.clone();
        let session_id_clone = session_id.clone();
        
        // Process file synchronously but spawn async tasks for I/O
        self.parser.process_file(&session_path, move |entry| {
            let _message_count = message_count + 1;
            
            // Convert SessionEntry to serde_json::Value for session manager
            let entry_value = serde_json::to_value(&entry)
                .map_err(|e| crate::errors::GibraltarRailsError::Streaming(
                    format!("Failed to serialize session entry: {}", e)
                ))?;
            
            // Update session state
            sessions.update_session(&session_id_clone, &entry_value)?;
            
            // For pattern detection, we'll collect entries and process them later to avoid async issues
            // For now, just update metrics
            metrics.record_message_processed();
            
            Ok(())
        }).await?;
        
        // TODO: Add pattern detection in a separate pass or refactor to handle async properly
        
        // Record completion metrics
        self.metrics.record_session_processed(
            session_id,
            message_count,
            start.elapsed(),
        );
        
        Ok(())
    }
    
    /// Start monitoring a directory for JSONL files
    pub async fn monitor_directory(
        &mut self,
        dir_path: std::path::PathBuf,
    ) -> Result<(), crate::errors::GibraltarRailsError> {
        let processor_clone = self.clone();
        self.monitor.watch_directory(dir_path, move |event| {
            match event {
                monitor::FileEvent::Created(path) | 
                monitor::FileEvent::Modified(path) => {
                    // Process new or modified JSONL files
                    if path.extension().and_then(|e| e.to_str()) == Some("jsonl") {
                        tokio::spawn({
                            let processor = processor_clone.clone();
                            async move {
                                if let Err(e) = processor.process_session(path).await {
                                    log::error!("Failed to process session: {}", e);
                                }
                            }
                        });
                    }
                }
                monitor::FileEvent::Removed(_) => {
                    // Clean up session state if needed
                }
                monitor::FileEvent::Renamed(old_path, new_path) => {
                    // Handle file rename events
                    log::debug!("File renamed from {:?} to {:?}", old_path, new_path);
                    // Process new path if it's a JSONL file
                    if new_path.extension().and_then(|e| e.to_str()) == Some("jsonl") {
                        tokio::spawn({
                            let processor = processor_clone.clone();
                            async move {
                                if let Err(e) = processor.process_session(new_path).await {
                                    log::error!("Failed to process renamed session: {}", e);
                                }
                            }
                        });
                    }
                }
            }
            Ok(())
        }).await
    }
    
    /// Extract session ID from file path
    fn extract_session_id(
        &self,
        path: &std::path::Path,
    ) -> Result<String, crate::errors::GibraltarRailsError> {
        path.file_stem()
            .and_then(|s| s.to_str())
            .map(std::string::ToString::to_string)
            .ok_or_else(|| crate::errors::GibraltarRailsError::Streaming(
                format!("Invalid session file path: {:?}", path)
            ))
    }
    
    /// Convert pattern engine `PatternType` to warnings `PatternType`
    fn convert_pattern_type(&self, pattern_type: &crate::patterns::PatternType) -> PatternType {
        match pattern_type {
            crate::patterns::PatternType::MassiveChanges => PatternType::MassiveChanges,
            crate::patterns::PatternType::LiteralNewlines => PatternType::LiteralNewlines,
            crate::patterns::PatternType::AssumptionLoop => PatternType::AssumptionLoops,
            crate::patterns::PatternType::CodeDuplication => PatternType::CodeDuplication,
            crate::patterns::PatternType::RepetitiveFix => PatternType::RepetitiveFixing,
            crate::patterns::PatternType::CustomPattern(_) => PatternType::FileRecreation,
        }
    }
    
    /// Convert pattern engine `WarningSeverity` to warnings Severity
    fn convert_severity(&self, severity: &crate::patterns::WarningSeverity) -> Severity {
        convert_severity_static(severity)
    }
}

/// Static helper function for pattern type conversion
fn convert_pattern_type_static(pattern_type: &crate::patterns::PatternType) -> PatternType {
    match pattern_type {
        crate::patterns::PatternType::MassiveChanges => PatternType::MassiveChanges,
        crate::patterns::PatternType::LiteralNewlines => PatternType::LiteralNewlines,
        crate::patterns::PatternType::AssumptionLoop => PatternType::AssumptionLoops,
        crate::patterns::PatternType::CodeDuplication => PatternType::CodeDuplication,
        crate::patterns::PatternType::RepetitiveFix => PatternType::RepetitiveFixing,
        crate::patterns::PatternType::CustomPattern(_) => PatternType::FileRecreation,
    }
}

/// Static helper function for severity conversion
fn convert_severity_static(severity: &crate::patterns::WarningSeverity) -> Severity {
    match severity {
        crate::patterns::WarningSeverity::Info => Severity::Low,
        crate::patterns::WarningSeverity::Warning => Severity::Medium,
        crate::patterns::WarningSeverity::Critical => Severity::Critical,
    }
}

impl Clone for StreamingProcessor {
    fn clone(&self) -> Self {
        Self {
            parser: self.parser.clone(),
            detector: self.detector.clone(),
            sessions: self.sessions.clone(),
            monitor: self.monitor.clone(),
            warnings: self.warnings.clone(),
            metrics: self.metrics.clone(),
            semaphore: self.semaphore.clone(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    
    #[tokio::test]
    async fn test_streaming_processor_creation() {
        let temp_dir = std::env::temp_dir();
        let processor = StreamingProcessor::new(temp_dir, None);
        assert!(processor.is_ok());
    }
    
    #[tokio::test]
    async fn test_concurrent_session_limit() {
        let temp_dir = std::env::temp_dir();
        let processor = StreamingProcessor::new(temp_dir, None).unwrap();
        
        // Try to acquire more permits than allowed
        let mut permits = Vec::new();
        for _ in 0..StreamingProcessor::MAX_CONCURRENT_SESSIONS {
            let permit = processor.semaphore.acquire().await;
            assert!(permit.is_ok());
            permits.push(permit.unwrap());
        }
        
        // Next acquire should block (test with try_acquire)
        assert!(processor.semaphore.try_acquire().is_err());
    }
}