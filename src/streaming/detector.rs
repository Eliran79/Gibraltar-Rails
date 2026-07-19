//! High-performance pattern detection engine integration for streaming JSONL processing
//!
//! This module provides integration between the comprehensive pattern detection engine
//! and the streaming JSONL processor, enabling real-time hallucination detection.

use crate::errors::GibraltarRailsError;
use crate::patterns::{PatternEngine, PatternWarning};
use crate::streaming::parser::SessionEntry;
use serde_json::Value;

/// High-performance pattern detector for streaming JSONL analysis  
#[derive(Debug)]
pub struct PatternDetector {
    engine: PatternEngine,
}

impl Clone for PatternDetector {
    fn clone(&self) -> Self {
        // Create a new detector with fresh state
        Self::new().expect("Failed to clone PatternDetector")
    }
}

impl PatternDetector {
    /// Create new pattern detector with comprehensive hallucination detection
    pub fn new() -> Result<Self, GibraltarRailsError> {
        let engine = PatternEngine::new()
            .map_err(|e| GibraltarRailsError::Streaming(format!("Pattern engine initialization failed: {}", e)))?;
            
        Ok(Self { engine })
    }

    /// Detect hallucination patterns in a JSONL session entry
    pub fn detect(&mut self, entry: &SessionEntry) -> Result<Vec<PatternWarning>, GibraltarRailsError> {
        // Extract text content from the message
        let content = self.extract_message_content(entry);
        if content.is_empty() {
            return Ok(vec![]);
        }
        
        // Extract tool usage information
        let tool_uses = self.extract_tool_uses(entry);
        
        // Perform comprehensive pattern detection
        let warnings = self.engine.detect_patterns_in_message(
            &entry.session_id,
            &entry.uuid,
            entry.parent_uuid.as_deref(),
            &content,
            &tool_uses,
        );
        
        Ok(warnings)
    }
    
    /// Legacy API compatibility for simple pattern detection
    pub fn detect_simple(&mut self, entry: &Value) -> Option<Vec<String>> {
        // Try to parse as SessionEntry for proper analysis
        if let Ok(session_entry) = serde_json::from_value::<SessionEntry>(entry.clone()) {
            if let Ok(warnings) = self.detect(&session_entry) {
                if !warnings.is_empty() {
                    let pattern_names: Vec<String> = warnings.iter()
                        .map(|w| format!("{:?}", w.pattern_type))
                        .collect();
                    return Some(pattern_names);
                }
            }
        }
        None
    }
    
    /// Extract text content from various message formats
    fn extract_message_content(&self, entry: &SessionEntry) -> String {
        match &entry.message.content {
            Value::String(s) => s.clone(),
            Value::Array(blocks) => {
                let mut content_parts = Vec::new();
                
                for block in blocks {
                    // Handle content blocks with type and text
                    if let Some(block_type) = block.get("type").and_then(|t| t.as_str()) {
                        if block_type == "text" {
                            if let Some(text) = block.get("text").and_then(|text| text.as_str()) {
                                content_parts.push(text.to_string());
                            }
                        } else if block_type == "tool_use" {
                            // Extract tool use content for analysis
                            if let Some(input) = block.get("input") {
                                content_parts.push(format!("Tool use: {}", input));
                            }
                        }
                    } else if let Some(text) = block.as_str() {
                        // Fallback: try to extract any text content
                        content_parts.push(text.to_string());
                    }
                }
                
                content_parts.join("\n")
            }
            _ => String::new(),
        }
    }
    
    /// Extract tool usage patterns from session entry
    fn extract_tool_uses(&self, entry: &SessionEntry) -> Vec<String> {
        let mut tools = Vec::new();
        
        // Check tool_use_result for completed tool usage
        if let Some(tool_result) = &entry.tool_use_result {
            if let Some(filenames) = &tool_result.filenames {
                // Infer tool types from file operations
                for filename in filenames {
                    if filename.ends_with(".rs") || filename.ends_with(".py") || filename.ends_with(".js") {
                        tools.push("Edit".to_string());
                    } else if filename.ends_with(".md") || filename.ends_with(".txt") {
                        tools.push("Read".to_string());
                    }
                }
            }
        }
        
        // Check message content for tool use blocks
        if let Value::Array(blocks) = &entry.message.content {
            for block in blocks {
                if let Some(block_type) = block.get("type").and_then(|t| t.as_str()) {
                    if block_type == "tool_use" {
                        if let Some(name) = block.get("name").and_then(|n| n.as_str()) {
                            tools.push(name.to_string());
                        }
                    }
                }
            }
        }
        
        tools
    }
    
    /// Get current detection performance metrics
    pub fn get_performance_metrics(&self) -> std::collections::HashMap<String, u64> {
        let metrics = self.engine.get_metrics();
        let mut result = std::collections::HashMap::new();
        
        result.insert("total_messages_processed".to_string(), metrics.total_messages_processed as u64);
        result.insert("cache_hits".to_string(), metrics.cache_hits as u64);
        result.insert("cache_misses".to_string(), metrics.cache_misses as u64);
        result.insert("avg_processing_time_micros".to_string(), metrics.average_processing_time_micros);
        
        result
    }
    
    /// Get session statistics for monitoring
    pub fn get_session_stats(&self) -> std::collections::HashMap<String, usize> {
        self.engine.get_session_stats()
    }
    
    /// Clear caches for memory management
    pub fn clear_cache(&mut self) {
        self.engine.clear_cache();
    }
    
    /// Clean up old session data
    pub fn cleanup_sessions(&mut self) {
        self.engine.cleanup_sessions();
    }
}

impl Default for PatternDetector {
    fn default() -> Self {
        Self::new().expect("Failed to create default pattern detector")
    }
}