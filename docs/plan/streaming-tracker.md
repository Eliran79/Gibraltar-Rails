# Gibraltar-Rails v2.0 - Streaming Message Tracker

## Navigation
- **Previous**: [Message-Based Detection](message-based-detection.md)
- **Current**: Streaming Tracker
- **Next**: [Patterns](patterns.md)
- **Related**: [JSONL Streaming](jsonl-streaming.md) | [Architecture](architecture.md)

---

## Overview

The Streaming Message Tracker is the core component that manages real-time JSONL processing, message deduplication, content accumulation, and incremental pattern detection as Claude Code streams responses.

## Component Responsibilities

### 1. Message Deduplication
- Track messages by `message.id` to handle streaming updates
- Maintain sequence numbers for unique messages only
- Preserve complete message content across updates

### 2. Content Accumulation
- Extract text from complex nested JSON structure
- Build complete message text from streaming fragments
- Handle multiple content blocks (text, tool_use)

### 3. Incremental Detection
- Run pattern matching on each update
- Track pattern occurrences per message
- Generate warnings based on message windows

## Implementation Structure

### Core Tracker Module

```rust
use std::collections::HashMap;
use chrono::{DateTime, Utc};
use serde_json::Value;

pub struct StreamingMessageTracker {
    // Message deduplication and tracking
    active_messages: HashMap<String, TrackedMessage>,
    
    // Global message sequence counter
    message_sequence: usize,
    
    // Pattern detection engine
    pattern_detector: MessageBasedDetector,
    
    // Session context
    session_id: String,
    project_path: String,
}

struct TrackedMessage {
    // Unique message identifier
    id: String,
    
    // Sequence number (assigned once, never changes)
    sequence_number: usize,
    
    // Accumulated content from all updates
    accumulated_text: String,
    
    // Tracking metadata
    first_seen: DateTime<Utc>,
    last_updated: DateTime<Utc>,
    update_count: usize,
    
    // Completion status
    is_complete: bool,
    stop_reason: Option<String>,
    
    // Pattern detection state
    patterns_detected: Vec<String>,
}
```

### JSONL Processing Pipeline

```rust
impl StreamingMessageTracker {
    pub fn process_jsonl_line(&mut self, line: &str) -> Result<ProcessingResult, Error> {
        // 1. Parse JSON line
        let entry = self.parse_jsonl_entry(line)?;
        
        // 2. Filter for assistant messages
        if entry.entry_type != "assistant" {
            return Ok(ProcessingResult::Skipped);
        }
        
        // 3. Extract message components
        let message_id = entry.message.id.clone();
        let content = self.extract_content(&entry.message)?;
        
        // 4. Update or create tracked message
        let is_new_message = !self.active_messages.contains_key(&message_id);
        
        let tracked = if is_new_message {
            self.create_new_message(message_id.clone(), content.clone())
        } else {
            self.update_existing_message(&message_id, content.clone())?
        };
        
        // 5. Run incremental pattern detection
        let warnings = self.detect_patterns_incremental(&tracked)?;
        
        // 6. Update message state
        self.active_messages.insert(message_id, tracked);
        
        // 7. Clean up old messages
        self.cleanup_stale_messages();
        
        Ok(ProcessingResult::Processed {
            is_new: is_new_message,
            warnings,
        })
    }
    
    fn create_new_message(&mut self, id: String, content: String) -> TrackedMessage {
        self.message_sequence += 1;
        
        TrackedMessage {
            id: id.clone(),
            sequence_number: self.message_sequence,
            accumulated_text: content,
            first_seen: Utc::now(),
            last_updated: Utc::now(),
            update_count: 1,
            is_complete: false,
            stop_reason: None,
            patterns_detected: Vec::new(),
        }
    }
    
    fn update_existing_message(
        &mut self, 
        id: &str, 
        new_content: String
    ) -> Result<TrackedMessage, Error> {
        let mut message = self.active_messages
            .get(id)
            .ok_or_else(|| Error::MessageNotFound(id.to_string()))?
            .clone();
        
        // Update content if changed
        if message.accumulated_text != new_content {
            message.accumulated_text = new_content;
            message.last_updated = Utc::now();
            message.update_count += 1;
        }
        
        Ok(message)
    }
}
```

### Content Extraction

```rust
impl StreamingMessageTracker {
    fn extract_content(&self, message: &MessageContent) -> Result<String, Error> {
        // Handle missing or null content
        let content_blocks = match &message.content {
            Some(blocks) => blocks,
            None => return Ok(String::new()),
        };
        
        // Extract text from content blocks
        let text_parts: Vec<String> = content_blocks
            .iter()
            .filter_map(|block| self.extract_text_from_block(block))
            .collect();
        
        // Join with newlines for multi-block content
        Ok(text_parts.join("\n\n"))
    }
    
    fn extract_text_from_block(&self, block: &ContentBlock) -> Option<String> {
        match block.content_type.as_str() {
            "text" => block.text.clone(),
            "tool_use" => {
                // Optionally include tool use in detection
                if self.should_analyze_tool_use() {
                    Some(format!("[Tool: {}]", block.name.as_ref()?))
                } else {
                    None
                }
            },
            _ => None,
        }
    }
    
    fn should_analyze_tool_use(&self) -> bool {
        // Configuration option for including tool use in pattern detection
        false  // Default: text only
    }
}
```

### Incremental Pattern Detection

```rust
impl StreamingMessageTracker {
    fn detect_patterns_incremental(
        &mut self, 
        message: &TrackedMessage
    ) -> Result<Vec<PatternWarning>, Error> {
        let mut warnings = Vec::new();
        
        // Skip if content hasn't changed
        if message.update_count > 1 {
            let previous_text = self.get_previous_content(&message.id);
            if previous_text == message.accumulated_text {
                return Ok(warnings);
            }
        }
        
        // Check immediate patterns (single occurrence triggers)
        if let Some(warning) = self.check_immediate_patterns(&message.accumulated_text) {
            warnings.push(warning);
        }
        
        // Check progressive patterns (require multiple occurrences)
        for warning in self.check_progressive_patterns(message)? {
            // Avoid duplicate warnings for same pattern in same message
            if !message.patterns_detected.contains(&warning.pattern_type) {
                warnings.push(warning);
            }
        }
        
        Ok(warnings)
    }
    
    fn check_immediate_patterns(&self, content: &str) -> Option<PatternWarning> {
        // Massive changes pattern
        if let Some(captures) = MASSIVE_CHANGES_REGEX.captures(content) {
            let additions: usize = captures[1].parse().ok()?;
            let deletions: usize = captures[2].parse().ok()?;
            
            if deletions > 50 && additions < 10 {
                return Some(PatternWarning::immediate(
                    "massive_changes",
                    format!("Large code removal: +{} -{}", additions, deletions)
                ));
            }
        }
        
        // Literal newlines pattern
        if LITERAL_NEWLINES_REGEX.is_match(content) {
            return Some(PatternWarning::immediate(
                "literal_newlines",
                "Detected literal \\n injection".to_string()
            ));
        }
        
        None
    }
    
    fn check_progressive_patterns(
        &mut self,
        message: &TrackedMessage
    ) -> Result<Vec<PatternWarning>, Error> {
        self.pattern_detector.process_message(message)
    }
}
```

### Memory Management

```rust
impl StreamingMessageTracker {
    fn cleanup_stale_messages(&mut self) {
        let now = Utc::now();
        let stale_threshold = Duration::minutes(10);
        let max_messages = 100;
        
        // Remove messages that haven't updated in 10 minutes
        self.active_messages.retain(|_, msg| {
            let age = now - msg.last_updated;
            age < stale_threshold || !msg.is_complete
        });
        
        // If still too many, keep only most recent
        if self.active_messages.len() > max_messages {
            let mut messages: Vec<_> = self.active_messages.iter().collect();
            messages.sort_by_key(|(_, msg)| msg.sequence_number);
            
            // Keep last max_messages
            let to_remove: Vec<_> = messages
                .iter()
                .take(messages.len() - max_messages)
                .map(|(id, _)| (*id).clone())
                .collect();
            
            for id in to_remove {
                self.active_messages.remove(&id);
            }
        }
    }
}
```

## State Management

### Message Lifecycle

```
1. NEW: First occurrence of message.id
   - Assign sequence number
   - Initialize tracking state
   - Run initial pattern detection

2. UPDATING: Subsequent occurrences (streaming)
   - Accumulate new content
   - Run incremental detection on changes
   - Track update frequency

3. COMPLETE: stop_reason present
   - Mark as complete
   - Run final pattern analysis
   - Eligible for cleanup

4. STALE: No updates for 10+ minutes
   - Remove from active tracking
   - Preserve warnings already generated
```

### Pattern Detection States

```rust
enum PatternDetectionState {
    // No patterns detected yet
    Clean,
    
    // Patterns detected but below threshold
    Monitoring { 
        patterns: Vec<String>,
        occurrences: HashMap<String, usize>,
    },
    
    // Warning threshold reached
    WarningTriggered {
        pattern_type: String,
        trigger_window: MessageWindow,
        warning_id: String,
    },
}
```

## Error Recovery

### Resilient Processing

```rust
impl StreamingMessageTracker {
    pub fn process_with_recovery(&mut self, line: &str) -> ProcessingResult {
        match self.process_jsonl_line(line) {
            Ok(result) => result,
            Err(e) => {
                match e {
                    Error::JsonParse(_) => {
                        // Malformed JSON - skip line
                        log_debug!("Skipping malformed JSON: {}", line);
                        ProcessingResult::Skipped
                    },
                    Error::MissingField(field) => {
                        // Missing expected field - log and continue
                        log_warn!("Missing field '{}' in JSONL", field);
                        ProcessingResult::Skipped
                    },
                    Error::MessageTracking(msg) => {
                        // Tracking error - log but don't fail
                        log_error!("Message tracking error: {}", msg);
                        ProcessingResult::Error(msg)
                    },
                    _ => {
                        // Unexpected error - log and continue
                        log_error!("Unexpected error: {:?}", e);
                        ProcessingResult::Error(e.to_string())
                    }
                }
            }
        }
    }
}
```

## Performance Optimizations

### Efficient Updates

```rust
impl TrackedMessage {
    // Only recompute if content actually changed
    fn needs_reanalysis(&self, new_content: &str) -> bool {
        self.accumulated_text != new_content
    }
    
    // Cache pattern match results to avoid re-checking
    fn cache_pattern_result(&mut self, pattern: String) {
        if !self.patterns_detected.contains(&pattern) {
            self.patterns_detected.push(pattern);
        }
    }
}
```

### Bounded Resources

```rust
const MAX_MESSAGE_SIZE: usize = 100_000;  // 100KB per message
const MAX_ACTIVE_MESSAGES: usize = 100;   // Track last 100 messages
const MAX_PATTERN_CACHE: usize = 1000;    // Cache 1000 pattern results

impl StreamingMessageTracker {
    fn enforce_limits(&mut self) {
        // Truncate oversized messages
        for (_, msg) in &mut self.active_messages {
            if msg.accumulated_text.len() > MAX_MESSAGE_SIZE {
                msg.accumulated_text.truncate(MAX_MESSAGE_SIZE);
                log_warn!("Truncated oversized message {}", msg.id);
            }
        }
    }
}
```

## Testing Strategy

### Unit Tests

```rust
#[cfg(test)]
mod tests {
    use super::*;
    
    #[test]
    fn test_message_deduplication() {
        let mut tracker = StreamingMessageTracker::new();
        
        // Process same message ID twice
        let line1 = r#"{"message": {"id": "msg_001", "content": [{"type": "text", "text": "Hello"}]}}"#;
        let line2 = r#"{"message": {"id": "msg_001", "content": [{"type": "text", "text": "Hello, world!"}]}}"#;
        
        let result1 = tracker.process_jsonl_line(line1).unwrap();
        assert!(result1.is_new);
        
        let result2 = tracker.process_jsonl_line(line2).unwrap();
        assert!(!result2.is_new);
        
        // Verify sequence number didn't change
        let msg = &tracker.active_messages["msg_001"];
        assert_eq!(msg.sequence_number, 1);
        assert_eq!(msg.update_count, 2);
        assert_eq!(msg.accumulated_text, "Hello, world!");
    }
    
    #[test]
    fn test_incremental_pattern_detection() {
        let mut tracker = StreamingMessageTracker::new();
        
        // First update - partial content
        let line1 = r#"{"message": {"id": "msg_001", "content": [{"type": "text", "text": "The issue is"}]}}"#;
        let warnings1 = tracker.process_jsonl_line(line1).unwrap().warnings;
        assert!(warnings1.is_empty());
        
        // Second update - complete pattern
        let line2 = r#"{"message": {"id": "msg_001", "content": [{"type": "text", "text": "The issue is likely in the database"}]}}"#;
        let warnings2 = tracker.process_jsonl_line(line2).unwrap().warnings;
        // Should detect assumption pattern now
        assert!(!warnings2.is_empty());
    }
}
```

---

**Previous**: [Message-Based Detection](message-based-detection.md) | **Next**: [Patterns](patterns.md)