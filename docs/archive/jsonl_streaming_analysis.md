# JSONL Streaming Analysis & Pattern Detection Gaps

## Overview

Analysis of Claude Code's JSONL session files reveals critical gaps between the implementation plan and actual file format. This document outlines the findings and required adjustments for Gibraltar-Rails v2.0 pattern detection.

## JSONL File Structure Analysis

### Actual File Format (vs. Plan Assumptions)

**Current Implementation Plan Assumption:**
```json
{"type": "assistant", "content": "The issue is likely in the Pydantic response model...", "timestamp": "2025-01-15T10:30:15Z"}
```

**Actual Claude Code JSONL Structure:**
```json
{
  "parentUuid": "64ca3850-7eb9-48a7-9d3f-3d4700a05a66",
  "isSidechain": false,
  "userType": "external",
  "cwd": "/data/git/FortuitaSolutions",
  "sessionId": "d8984104-2b6e-4ead-8946-d2aa7e5fe369",
  "version": "1.0.70",
  "gitBranch": "",
  "message": {
    "id": "msg_015LJwGjozUBBufem6TthoYN",
    "type": "message",
    "role": "assistant",
    "model": "claude-sonnet-4-20250514",
    "content": [
      {
        "type": "text",
        "text": "I'll help you implement the plan using tasks with subagents..."
      }
    ],
    "stop_reason": null,
    "stop_sequence": null,
    "usage": {
      "input_tokens": 3,
      "cache_creation_input_tokens": 18059,
      "cache_read_input_tokens": 0,
      "output_tokens": 8,
      "service_tier": "standard"
    }
  },
  "requestId": "req_011CS49eWZyZu5J2b9p3i5zk",
  "type": "assistant",
  "uuid": "c567e10d-cc07-4487-ad7f-61da3a58d31a",
  "timestamp": "2025-08-12T16:42:39.445Z"
}
```

### Critical Differences

1. **Nested Content Structure**: Text content is in `message.content[].text`, not flat `content` field
2. **Complex Message Objects**: Multiple metadata fields and nested structures
3. **Content Arrays**: Assistant responses can have multiple content blocks (text, tool_use)
4. **Message IDs**: Unique `message.id` field for tracking streaming updates

## Streaming Message Discovery

### Key Finding: Real-time Message Updates

Claude Code writes the same assistant message multiple times with identical `message.id` but different timestamps as the response streams in real-time.

**Evidence:**
```bash
# Same message ID appears multiple times (7 occurrences)
msg_018KnyiZgRDhV9YjquH4v58F: 7 entries
msg_01Efegva4E6XZ26ge6og1rLp: 6 entries  
msg_01Sd8bban2XfueBrjjFTtxHu: 5 entries
```

**Streaming Sequence Example:**
```
2025-08-12T16:42:53.984Z | "Now I'll implement the plan using multiple..."
2025-08-12T16:42:59.516Z | [tool_use content added]
2025-08-12T16:43:03.510Z | [additional tool_use content]
```

### Implications for Pattern Detection

1. **Real-time Detection**: Patterns can be detected as Claude generates responses
2. **Message Tracking**: Must track by `message.id`, not UUID or timestamp  
3. **Content Accumulation**: Build up complete text from streaming updates
4. **Incremental Analysis**: Run pattern detection on each content update

## Message-Based Threshold Requirements

### Gap: Time-Based vs. Message-Based Detection

**Current Plan (Time-Based):**
```rust
const ASSUMPTION_THRESHOLDS: &[(Duration, usize)] = &[
    (Duration::from_secs(60), 2),   // 1min: 2 occurrences
    (Duration::from_secs(300), 3),  // 5min: 3 occurrences
    (Duration::from_secs(900), 5),  // 15min: 5 occurrences
];
```

**Required (Message-Based):**
```rust
const ASSUMPTION_THRESHOLDS: &[(usize, usize)] = &[
    (5, 2),   // Last 5 messages: 2 occurrences
    (10, 3),  // Last 10 messages: 3 occurrences  
    (20, 5),  // Last 20 messages: 5 occurrences
];
```

### Rationale for Message-Based Thresholds

1. **Conversation Context**: Hallucination patterns are conversational, not temporal
2. **User Experience**: Warnings correlate with conversation flow, not arbitrary time
3. **Consistent Behavior**: Works regardless of typing speed or response delays
4. **Simpler Logic**: No timezone handling, duration calculations, or time-based cleanup

## Required Implementation Updates

### 1. Updated Rust Data Structures

```rust
#[derive(Deserialize)]
struct ConversationEntry {
    #[serde(rename = "type")]
    entry_type: String,
    message: MessageContent,
    timestamp: String,
    #[serde(rename = "sessionId")]
    session_id: String,
}

#[derive(Deserialize)]
struct MessageContent {
    id: String,
    role: String,
    content: Option<Vec<ContentBlock>>,
}

#[derive(Deserialize)]
struct ContentBlock {
    #[serde(rename = "type")]
    content_type: String,
    text: Option<String>,
}
```

### 2. Streaming Message Tracker

```rust
pub struct StreamingMessageTracker {
    active_messages: HashMap<String, AssistantMessage>, // message.id -> content
    session_sequence: usize, // Message sequence counter
}

pub struct AssistantMessage {
    id: String,
    accumulated_text: String,
    sequence_number: usize,
    last_updated: DateTime<Utc>,
}

impl StreamingMessageTracker {
    pub fn process_jsonl_line(&mut self, line: &str) -> Vec<Warning> {
        let entry: ConversationEntry = serde_json::from_str(line)?;
        
        if entry.entry_type == "assistant" {
            let msg_id = &entry.message.id;
            
            // Extract text content from content blocks
            let new_text = self.extract_text_content(&entry.message);
            
            // Update or create message tracker
            let is_new_message = !self.active_messages.contains_key(msg_id);
            if is_new_message {
                self.session_sequence += 1;
            }
            
            let message = self.active_messages
                .entry(msg_id.clone())
                .or_insert_with(|| AssistantMessage {
                    id: msg_id.clone(),
                    accumulated_text: String::new(),
                    sequence_number: self.session_sequence,
                    last_updated: Utc::now(),
                });
                
            message.accumulated_text = new_text;
            message.last_updated = entry.timestamp.parse().unwrap_or(Utc::now());
            
            // Run pattern detection on accumulated content
            self.detect_patterns_incremental(message)
        }
    }
}
```

### 3. Message-Based Pattern Counters

```rust
pub struct MessagePatternCounter {
    pub pattern_type: String,
    pub message_occurrences: VecDeque<MessageOccurrence>,
    pub thresholds: HashMap<usize, usize>, // window_size: min_count
}

#[derive(Debug, Clone)]
pub struct MessageOccurrence {
    pub message_id: String,
    pub message_sequence: usize,
    pub session_id: String,
}

impl MessagePatternCounter {
    pub fn should_trigger_warning(&mut self, current_sequence: usize) -> bool {
        // Clean up occurrences outside largest window
        let max_window = self.thresholds.keys().max().unwrap_or(&0);
        self.cleanup_old_occurrences(current_sequence, *max_window);
        
        // Check each threshold window
        for (window_size, threshold) in &self.thresholds {
            let window_start = current_sequence.saturating_sub(*window_size);
            let count = self.message_occurrences.iter()
                .filter(|occ| occ.message_sequence > window_start)
                .count();
                
            if count >= *threshold {
                return true;
            }
        }
        false
    }
}
```

## Updated Pattern Detection Thresholds

### Assumption Loops
```rust
const ASSUMPTION_THRESHOLDS: &[(usize, usize)] = &[
    (5, 2),   // Last 5 messages: 2 occurrences
    (10, 3),  // Last 10 messages: 3 occurrences  
    (20, 5),  // Last 20 messages: 5 occurrences
];
```

### Repetitive Fixing Attempts  
```rust
const REPETITIVE_THRESHOLDS: &[(usize, usize)] = &[
    (3, 2),   // Last 3 messages: 2 occurrences (immediate loop)
    (10, 4),  // Last 10 messages: 4 occurrences
    (20, 7),  // Last 20 messages: 7 occurrences
];
```

### Code Duplication Patterns
```rust
const DUPLICATION_THRESHOLDS: &[(usize, usize)] = &[
    (10, 2),  // Last 10 messages: 2 occurrences
    (20, 3),  // Last 20 messages: 3 occurrences
];
```

### Massive Changes (Immediate)
```rust
const MASSIVE_CHANGES_THRESHOLDS: &[(usize, usize)] = &[
    (1, 1),   // Immediate trigger on single occurrence
];
```

### Literal Newlines (Immediate)
```rust
const LITERAL_NEWLINES_THRESHOLDS: &[(usize, usize)] = &[
    (1, 1),   // Immediate trigger on single occurrence
];
```

## Implementation Priority Updates

### Phase 1 Updates (Core Monitoring Service)
- [x] ~~Basic JSONL parsing~~ → **Complex nested JSON parsing**
- [x] ~~Simple content extraction~~ → **Multi-block content aggregation**  
- [x] ~~Time-based sliding windows~~ → **Message-based sliding windows**
- [ ] **NEW:** Streaming message tracker implementation
- [ ] **NEW:** Message sequence management

### Phase 2 Updates (Pattern Detection)
- [ ] **Updated:** Message-based pattern counters (not time-based)
- [ ] **Updated:** Real-time incremental detection (not batch processing)
- [ ] **NEW:** Content accumulation logic for streaming updates

## File Locations

**JSONL Session Files**: `~/.claude/projects/[project-hash]/[session-id].jsonl`
**Structure**: One JSON object per line, streaming updates for same `message.id`
**Size Range**: 3-15MB for active development sessions
**Update Frequency**: Real-time streaming during Claude responses

## Testing Approach

1. **Monitor Live Sessions**: Test against active development sessions
2. **Streaming Validation**: Verify real-time pattern detection during Claude responses  
3. **Message Counting**: Validate message-based threshold accuracy
4. **Performance**: Ensure <50MB RAM usage during streaming analysis

## Next Steps

1. Update implementation plan with streaming message tracker
2. Replace all time-based thresholds with message-based equivalents
3. Implement content accumulation logic for streaming updates
4. Add message sequence tracking to session monitoring
5. Test real-time pattern detection during active Claude Code sessions