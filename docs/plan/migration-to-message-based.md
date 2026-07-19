# Gibraltar-Rails v2.0 - Migration to Message-Based Detection

## Navigation
- **Previous**: [Streaming Tracker](streaming-tracker.md)
- **Current**: Migration Guide
- **Next**: [Implementation Phases](implementation-phases.md)
- **Related**: [Message-Based Detection](message-based-detection.md) | [JSONL Streaming](jsonl-streaming.md)

---

## Overview

This document outlines the critical migration from time-based to message-based pattern detection, driven by discoveries about Claude Code's JSONL streaming behavior and the conversational nature of hallucination patterns.

## Key Discoveries Requiring Migration

### 1. JSONL Streaming Reality

**Initial Assumption:**
```json
{"type": "assistant", "content": "simple flat content", "timestamp": "2025-01-15T10:30:15Z"}
```

**Actual Structure:**
```json
{
  "message": {
    "id": "msg_001",
    "content": [{"type": "text", "text": "actual content here"}]
  }
}
```

**Impact:** Complete restructuring of parsing logic and content extraction.

### 2. Message Streaming Behavior

**Discovery:** Same `message.id` appears 5-10+ times as Claude streams responses
- Not separate messages, but progressive updates
- Content accumulates across updates
- Pattern detection must handle incremental content

**Impact:** Need deduplication by `message.id` and incremental detection.

### 3. Conversation Flow Alignment

**Realization:** Hallucination patterns are conversational, not temporal
- "3 assumptions in 5 messages" is meaningful
- "3 assumptions in 5 minutes" depends on typing speed
- Coffee breaks shouldn't reset pattern tracking

**Impact:** Complete redesign of sliding window system.

## Migration Changes

### Before: Time-Based Windows

```rust
// OLD: Time-based thresholds
const ASSUMPTION_THRESHOLDS: &[(Duration, usize)] = &[
    (Duration::from_secs(60), 2),   // 1 minute window
    (Duration::from_secs(300), 3),  // 5 minute window
    (Duration::from_secs(900), 5),  // 15 minute window
];

struct TimeBasedCounter {
    occurrences: Vec<(Instant, String)>,
    window_durations: Vec<Duration>,
}

impl TimeBasedCounter {
    fn should_trigger(&self) -> bool {
        let now = Instant::now();
        for duration in &self.window_durations {
            let window_start = now - *duration;
            let count = self.occurrences.iter()
                .filter(|(time, _)| *time > window_start)
                .count();
            // Complex time arithmetic...
        }
    }
}
```

### After: Message-Based Windows

```rust
// NEW: Message-based thresholds
const ASSUMPTION_THRESHOLDS: &[(usize, usize)] = &[
    (5, 2),   // Last 5 messages
    (10, 3),  // Last 10 messages
    (20, 5),  // Last 20 messages
];

struct MessageBasedCounter {
    occurrences: VecDeque<MessageOccurrence>,
    windows: Vec<MessageWindow>,
}

impl MessageBasedCounter {
    fn should_trigger(&self, current_seq: usize) -> bool {
        for window in &self.windows {
            let window_start = current_seq.saturating_sub(window.size);
            let count = self.occurrences.iter()
                .filter(|occ| occ.sequence > window_start)
                .count();
            // Simple integer comparison
        }
    }
}
```

## Implementation Checklist

### Phase 1: Data Structure Updates

- [x] Update `ConversationEntry` struct for nested JSON
- [x] Add `MessageContent` with content array support
- [x] Create `ContentBlock` for text/tool_use handling
- [ ] Implement `StreamingMessageTracker` for deduplication
- [ ] Add message sequence counter

### Phase 2: Pattern Detection Refactor

- [ ] Replace `Duration` with `usize` in thresholds
- [ ] Convert `TimeBasedCounter` to `MessageBasedCounter`
- [ ] Update all pattern threshold constants
- [ ] Modify sliding window cleanup logic
- [ ] Update warning messages to reference messages, not time

### Phase 3: Streaming Integration

- [ ] Implement incremental pattern detection
- [ ] Add content accumulation logic
- [ ] Handle streaming message updates
- [ ] Track pattern detection per message ID
- [ ] Prevent duplicate warnings for same message

### Phase 4: Configuration Updates

- [ ] Update config file format for message windows
- [ ] Migrate user preferences from time to messages
- [ ] Update slash command syntax
- [ ] Document new threshold format

## Configuration Migration

### Old Configuration Format
```json
{
  "patterns": {
    "assumption_loops": {
      "enabled": true,
      "thresholds": {
        "1min": 2,
        "5min": 3,
        "15min": 5
      }
    }
  }
}
```

### New Configuration Format
```json
{
  "patterns": {
    "assumption_loops": {
      "enabled": true,
      "thresholds": {
        "5msg": 2,
        "10msg": 3,
        "20msg": 5
      }
    }
  }
}
```

### Migration Script
```rust
fn migrate_config(old_config: OldConfig) -> NewConfig {
    NewConfig {
        patterns: old_config.patterns.into_iter()
            .map(|(name, pattern)| {
                let new_thresholds = migrate_thresholds(pattern.thresholds);
                (name, PatternConfig {
                    enabled: pattern.enabled,
                    thresholds: new_thresholds,
                })
            })
            .collect()
    }
}

fn migrate_thresholds(old: HashMap<String, usize>) -> HashMap<String, usize> {
    old.into_iter()
        .map(|(window, count)| {
            let new_window = match window.as_str() {
                "1min" => "5msg",
                "5min" => "10msg",
                "15min" => "20msg",
                _ => "10msg",  // Default
            };
            (new_window.to_string(), count)
        })
        .collect()
}
```

## Testing Migration

### Test Scenarios

1. **Streaming Deduplication**
   - Same message ID with multiple updates
   - Verify single sequence number assigned
   - Confirm content accumulation

2. **Message Window Accuracy**
   - Create 20 messages with patterns
   - Verify 5-message window triggers correctly
   - Confirm 10 and 20 message windows

3. **Pattern Migration**
   - Test each pattern type with new thresholds
   - Verify immediate patterns still work
   - Check progressive pattern accumulation

### Regression Tests

```rust
#[test]
fn test_message_based_matches_expected_behavior() {
    let mut detector = MessageBasedDetector::new();
    
    // Simulate conversation
    let messages = vec![
        ("msg_01", "Starting implementation"),
        ("msg_02", "The issue is likely in the config"),
        ("msg_03", "Checking the database"),
        ("msg_04", "This might be a caching problem"),
        ("msg_05", "The issue is likely network related"),
    ];
    
    // Should trigger after msg_04 (2 in last 5)
    for (i, (id, content)) in messages.iter().enumerate() {
        let warnings = detector.process(id, content);
        
        if i >= 3 {  // After msg_04
            assert!(!warnings.is_empty(), 
                "Should trigger warning at message {}", i);
        }
    }
}
```

## Rollback Plan

If message-based detection causes issues:

1. **Feature Flag**: Add `use_message_based_detection` config
2. **Parallel Implementation**: Keep time-based code available
3. **Gradual Rollout**: Test with subset of patterns first
4. **Monitoring**: Track false positive/negative rates

```rust
impl PatternDetector {
    fn should_trigger(&self, pattern: &Pattern) -> bool {
        if self.config.use_message_based_detection {
            self.check_message_windows(pattern)
        } else {
            self.check_time_windows(pattern)  // Legacy
        }
    }
}
```

## Benefits After Migration

### User Experience
- **Predictable**: Warnings based on conversation flow
- **Consistent**: Independent of typing/thinking speed  
- **Intuitive**: "Last 5 messages" is clearer than "Last 5 minutes"

### Technical Benefits
- **Simpler**: No timezone/duration complexity
- **Faster**: Integer comparisons vs. time arithmetic
- **Testable**: Deterministic message sequences
- **Maintainable**: Less code, fewer edge cases

### Accuracy Improvements
- **Context-Aware**: Patterns detected in conversation context
- **No False Resets**: Coffee breaks don't clear counters
- **Better Grouping**: Related messages stay in same window

## Documentation Updates Required

1. Update all threshold documentation to message-based
2. Revise user guide with new warning descriptions
3. Update configuration examples
4. Modify API documentation for new structures
5. Create migration guide for users

## Timeline

- **Week 1**: Implement streaming tracker and message deduplication
- **Week 2**: Migrate pattern detection to message-based
- **Week 3**: Update configuration and user interfaces
- **Week 4**: Testing, documentation, and rollout

---

**Previous**: [Streaming Tracker](streaming-tracker.md) | **Next**: [Implementation Phases](implementation-phases.md)