# Gibraltar-Rails v2.0 - JSONL Streaming Implementation

## Navigation
- **Previous**: [Architecture](architecture.md)
- **Current**: JSONL Streaming
- **Next**: [Patterns](patterns.md)
- **Related**: [Message-Based Detection](message-based-detection.md) | [Implementation Phases](implementation-phases.md)

---

## Overview

Claude Code writes session data as JSONL (JSON Lines) format, with each assistant response streamed across multiple entries as it's being generated. This real-time streaming behavior is fundamental to Gibraltar-Rails' pattern detection approach.

## JSONL Structure Discovery

### Actual Message Format

Unlike the simplified format assumed in early planning, Claude Code uses a complex nested structure:

```json
{
  "parentUuid": "64ca3850-7eb9-48a7-9d3f-3d4700a05a66",
  "isSidechain": false,
  "userType": "external",
  "cwd": "/data/git/project",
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
        "text": "The issue is likely in the configuration..."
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

### Critical Differences from Initial Assumptions

1. **Nested Content**: Text is in `message.content[].text`, not a flat `content` field
2. **Content Arrays**: Multiple content blocks possible (text, tool_use, etc.)
3. **Complex Metadata**: Rich context including model, tokens, session info
4. **Message IDs**: Unique `message.id` field essential for tracking streaming updates

## Streaming Behavior

### Real-time Message Updates

The same assistant message appears multiple times in the JSONL file as Claude generates the response:

```
# Evidence from actual session analysis:
msg_018KnyiZgRDhV9YjquH4v58F: 7 entries (same message, different timestamps)
msg_01Efegva4E6XZ26ge6og1rLp: 6 entries  
msg_01Sd8bban2XfueBrjjFTtxHu: 5 entries
```

### Streaming Timeline Example

```
2025-08-12T16:42:53.984Z | Initial text: "Now I'll implement the plan..."
2025-08-12T16:42:59.516Z | Added tool_use block for file read
2025-08-12T16:43:03.510Z | Added another tool_use for file edit
2025-08-12T16:43:07.234Z | Added more text explanation
2025-08-12T16:43:11.892Z | Final content with stop_reason
```

### Implications for Pattern Detection

1. **Real-time Detection**: Patterns detected as Claude generates responses
2. **Message Tracking**: Must deduplicate by `message.id`, not UUID
3. **Content Accumulation**: Build complete text from streaming updates
4. **Incremental Analysis**: Run pattern detection on each update

## Implementation Requirements

### Rust Data Structures

```rust
#[derive(Deserialize)]
struct ConversationEntry {
    #[serde(rename = "type")]
    entry_type: String,
    message: MessageContent,
    timestamp: String,
    #[serde(rename = "sessionId")]
    session_id: String,
    uuid: String,  // Unique per JSONL line
}

#[derive(Deserialize)]
struct MessageContent {
    id: String,  // Same across streaming updates
    role: String,
    content: Option<Vec<ContentBlock>>,
    #[serde(rename = "stop_reason")]
    stop_reason: Option<String>,
}

#[derive(Deserialize)]
struct ContentBlock {
    #[serde(rename = "type")]
    content_type: String,
    text: Option<String>,
    // tool_use blocks have different structure
}
```

### Streaming Message Tracker

```rust
pub struct StreamingMessageTracker {
    // Track messages by their ID for deduplication
    active_messages: HashMap<String, AssistantMessage>,
    // Count unique messages for sequence tracking
    message_sequence: usize,
}

pub struct AssistantMessage {
    id: String,
    accumulated_text: String,
    sequence_number: usize,
    last_updated: DateTime<Utc>,
    is_complete: bool,  // true when stop_reason is present
}

impl StreamingMessageTracker {
    pub fn process_jsonl_line(&mut self, line: &str) -> Result<Vec<Warning>, Error> {
        let entry: ConversationEntry = serde_json::from_str(line)?;
        
        if entry.entry_type == "assistant" {
            let msg_id = &entry.message.id;
            let new_text = self.extract_text_content(&entry.message);
            
            // Check if this is a new message or update
            let is_new = !self.active_messages.contains_key(msg_id);
            if is_new {
                self.message_sequence += 1;
            }
            
            // Update or create message entry
            let message = self.active_messages
                .entry(msg_id.clone())
                .or_insert_with(|| AssistantMessage {
                    id: msg_id.clone(),
                    accumulated_text: String::new(),
                    sequence_number: self.message_sequence,
                    last_updated: parse_timestamp(&entry.timestamp),
                    is_complete: false,
                });
            
            // Update with latest content
            message.accumulated_text = new_text;
            message.is_complete = entry.message.stop_reason.is_some();
            
            // Run incremental pattern detection
            self.detect_patterns_incremental(message)
        } else {
            Ok(vec![])
        }
    }
    
    fn extract_text_content(&self, message: &MessageContent) -> String {
        message.content
            .as_ref()
            .map(|blocks| {
                blocks.iter()
                    .filter_map(|block| {
                        if block.content_type == "text" {
                            block.text.clone()
                        } else {
                            None
                        }
                    })
                    .collect::<Vec<_>>()
                    .join("\n")
            })
            .unwrap_or_default()
    }
}
```

## Content Extraction Strategy

### Handling Multiple Content Blocks

Claude responses can contain multiple content blocks:
- **text**: Regular assistant responses
- **tool_use**: Function calls (Read, Edit, Bash, etc.)
- **thinking**: Internal reasoning (if enabled)

Pattern detection focuses on text blocks:

```rust
fn should_analyze_content(block: &ContentBlock) -> bool {
    // Only analyze text content for patterns
    block.content_type == "text"
}
```

### Incremental vs. Full Analysis

```rust
enum AnalysisMode {
    // Run on each streaming update for immediate patterns
    Incremental,  // Massive changes, literal newlines
    
    // Run only on complete messages for context patterns
    Complete,     // Assumption loops, repetitive fixing
}
```

## Performance Considerations

### Memory Management

- **Message Cache**: Keep only active (incomplete) messages in memory
- **Cleanup**: Remove completed messages older than max sliding window
- **Text Limits**: Cap accumulated text at 100KB per message

### Processing Efficiency

- **Deduplication**: Track processed content to avoid re-analysis
- **Lazy Parsing**: Only parse message.content when entry_type is "assistant"
- **Batch Detection**: Run patterns in parallel for efficiency

## Error Handling

### Malformed JSON
```rust
// Gracefully handle partial or malformed JSON from incomplete writes
match serde_json::from_str::<ConversationEntry>(line) {
    Ok(entry) => process_entry(entry),
    Err(e) if line.is_empty() => continue,  // Skip empty lines
    Err(e) => {
        log_debug!("Skipping malformed JSONL: {}", e);
        continue;  // Don't fail on single bad line
    }
}
```

### Incomplete Streams
- Continue monitoring even if messages don't complete
- Mark messages as stale after 5 minutes without updates
- Clean up incomplete messages on session end

---

**Previous**: [Architecture](architecture.md) | **Next**: [Patterns](patterns.md)