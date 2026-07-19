# Claude Code Session JSONL Schema Specification

## Overview
This specification documents the detailed schema for Claude Code session data, designed to support hallucination pattern detection in the Gibraltar-Rails monitoring system.

## Top-Level Session Object Structure

```typescript
interface ClaudeSessionEntry {
  // Unique identifier for the current message
  uuid: string;
  
  // Identifier of the parent message (creates message tree)
  parentUuid: string | null;
  
  // Session-level metadata
  sessionId: string;
  version: string;
  timestamp: string; // ISO 8601 format
  
  // Execution context
  cwd: string;
  gitBranch: string;
  userType: 'external' | 'internal';
  
  // Message classification
  type: 'user' | 'assistant';
  isSidechain: boolean;
  isMeta?: boolean;
  
  // Message payload
  message: {
    role: 'user' | 'assistant';
    content: string | MessageContent[];
    
    // For assistant messages
    id?: string;
    model?: string;
    stop_reason?: string | null;
    
    // Tool usage metadata
    usage?: {
      input_tokens: number;
      output_tokens: number;
      cache_creation_input_tokens?: number;
      cache_read_input_tokens?: number;
      service_tier: string;
    };
  };
  
  // Tool interaction metadata
  requestId?: string;
  toolUseResult?: {
    filenames?: string[];
    durationMs?: number;
    numFiles?: number;
    truncated?: boolean;
  };
}

// Complex message content structure
interface MessageContent {
  type: 'text' | 'tool_use' | 'tool_result';
  text?: string;
  id?: string;
  name?: string;
  input?: Record<string, any>;
}
```

## Hallucination Detection Key Fields

### Pattern Detection Indicators
- `parentUuid`: Tracks message lineage and flow
- `message.content`: Primary source for pattern matching
- `message.usage`: Token consumption analysis
- `timestamp`: Temporal analysis of message sequences

### Massive Changes Detection
- Look for large discrepancies in token counts
- Analyze `message.usage.input_tokens` vs `message.usage.output_tokens`
- Track consecutive messages with significant content shifts

### Assumption Loop Detection
- Monitor repetitive patterns in `message.content`
- Track messages with similar language structures
- Detect recursive problem-solving attempts

### Code Duplication Indicators
- Analyze tool use patterns
- Compare consecutive message contents
- Check for repeated code block generations

## Edge Cases and Variations
1. Metadata-only entries (`isMeta: true`)
2. Tool interaction sequences
3. Command-line and system messages
4. Multi-part message contents
5. Varying message depths via `parentUuid`

## Processing Recommendations
- Use streaming parser for large files (15MB+ sample files)
- Implement robust error handling
- Support partial/incomplete session logs
- Normalize timestamp and content parsing
- Implement sliding window analysis
- Handle nested content types (text, tool_use, tool_result)
- Support multi-model session tracking

## Performance Considerations
- Minimize memory footprint
- Use efficient regex for pattern matching
- Implement incremental processing
- Support concurrent message tree reconstruction
- Optimize for high-volume sessions with complex tool interactions
- Implement caching for token usage and repeated patterns

## Additional Insights
- Sessions span multiple models (e.g., claude-sonnet-4-20250514)
- Tool interactions are first-class citizens in the log
- Extensive metadata tracking beyond simple message content
- Support for ephemeral token tracking
- Comprehensive usage statistics per message

## Token Usage Analysis
Recommended token consumption tracking:
- Input tokens
- Output tokens
- Cache creation tokens
- Ephemeral token windows (5m, 1h)

## Model and Service Tier Tracking
- Track model versions dynamically
- Monitor service tier variations
- Support multi-tier session analysis

## Sample Parsing Rust Pseudocode
```rust
#[derive(Deserialize)]
struct ClaudeSessionEntry {
    uuid: String,
    parent_uuid: Option<String>,
    // ... other fields as defined in TypeScript interface
}

fn parse_session_log(log_path: &str) -> Result<Vec<ClaudeSessionEntry>> {
    let file = File::open(log_path)?;
    let reader = BufReader::new(file);
    
    reader.lines()
        .filter_map(|line| serde_json::from_str(line.ok()?.as_str()).ok())
        .collect()
}
```

## Versioning
- Current Schema Version: 1.0
- Last Updated: 2025-09-05
- Compatibility: Claude Code v1.0.70+