# Gibraltar-Rails v2.0 - Message-Based Pattern Detection

## Navigation
- **Previous**: [JSONL Streaming](jsonl-streaming.md)
- **Current**: Message-Based Detection
- **Next**: [Patterns](patterns.md)
- **Related**: [Architecture](architecture.md) | [Performance Monitoring](performance-monitoring.md)

---

## Overview

Gibraltar-Rails uses **message-based sliding windows** instead of time-based windows for pattern detection. This approach aligns with the conversational nature of Claude Code interactions and provides more consistent, predictable behavior.

## Why Message-Based, Not Time-Based?

### Conversational Context
Hallucination patterns are **conversational phenomena**, not temporal:
- Patterns emerge across message exchanges, not time periods
- User typing speed shouldn't affect detection sensitivity
- Long pauses (coffee breaks) shouldn't reset pattern tracking

### User Experience Alignment
- **Intuitive**: "3 assumptions in last 5 messages" is clearer than "3 in 5 minutes"
- **Consistent**: Same behavior regardless of conversation pace
- **Predictable**: Users can anticipate when warnings will trigger

### Technical Advantages
- **Simpler Logic**: No timezone handling or duration calculations
- **Deterministic**: Message count is unambiguous
- **Efficient**: Integer comparisons vs. timestamp arithmetic
- **Testable**: Easy to simulate message sequences

## Message Sequence Tracking

### Core Concept

Each unique assistant message gets a sequence number:

```rust
pub struct MessageSequenceTracker {
    current_sequence: usize,
    message_ids: HashMap<String, usize>,  // message.id -> sequence
}

impl MessageSequenceTracker {
    pub fn get_or_assign_sequence(&mut self, message_id: &str) -> usize {
        *self.message_ids.entry(message_id.to_string())
            .or_insert_with(|| {
                self.current_sequence += 1;
                self.current_sequence
            })
    }
}
```

### Streaming Updates

Same message ID, same sequence number:
```
msg_001 (seq: 1) - "Let me check..." (initial)
msg_001 (seq: 1) - "Let me check the configuration..." (updated)
msg_001 (seq: 1) - "Let me check the configuration file." (final)
msg_002 (seq: 2) - "The issue is likely..." (new message)
```

## Sliding Window Implementation

### Window Definition

Windows are defined by message count, not time:

```rust
pub struct MessageWindow {
    size: usize,  // Number of messages in window
    threshold: usize,  // Minimum occurrences to trigger
}

// Pattern-specific window configurations
const ASSUMPTION_WINDOWS: &[MessageWindow] = &[
    MessageWindow { size: 5, threshold: 2 },   // Last 5 msgs: 2+ occurrences
    MessageWindow { size: 10, threshold: 3 },  // Last 10 msgs: 3+ occurrences  
    MessageWindow { size: 20, threshold: 5 },  // Last 20 msgs: 5+ occurrences
];

const REPETITIVE_WINDOWS: &[MessageWindow] = &[
    MessageWindow { size: 3, threshold: 2 },   // Immediate loop detection
    MessageWindow { size: 10, threshold: 4 },  // Recent persistence
    MessageWindow { size: 20, threshold: 7 },  // Extended pattern
];
```

### Pattern Counter

Track occurrences by message sequence:

```rust
pub struct MessagePatternCounter {
    pattern_type: String,
    occurrences: VecDeque<MessageOccurrence>,
    windows: Vec<MessageWindow>,
}

#[derive(Debug, Clone)]
pub struct MessageOccurrence {
    message_id: String,
    sequence_number: usize,
    detected_at: Instant,  // For debugging/logging only
}

impl MessagePatternCounter {
    pub fn add_occurrence(&mut self, message_id: String, sequence: usize) {
        // Add new occurrence
        self.occurrences.push_back(MessageOccurrence {
            message_id,
            sequence_number: sequence,
            detected_at: Instant::now(),
        });
        
        // Clean up old occurrences outside largest window
        self.cleanup_old_occurrences(sequence);
    }
    
    pub fn should_trigger_warning(&self, current_sequence: usize) -> Option<MessageWindow> {
        // Check each window configuration
        for window in &self.windows {
            let window_start = current_sequence.saturating_sub(window.size);
            
            let count = self.occurrences
                .iter()
                .filter(|occ| occ.sequence_number > window_start)
                .count();
            
            if count >= window.threshold {
                return Some(window.clone());
            }
        }
        None
    }
    
    fn cleanup_old_occurrences(&mut self, current_sequence: usize) {
        // Find largest window size
        let max_window = self.windows
            .iter()
            .map(|w| w.size)
            .max()
            .unwrap_or(20);
        
        // Remove occurrences outside largest window
        let cutoff = current_sequence.saturating_sub(max_window * 2);
        
        while let Some(front) = self.occurrences.front() {
            if front.sequence_number < cutoff {
                self.occurrences.pop_front();
            } else {
                break;
            }
        }
    }
}
```

## Pattern-Specific Thresholds

### Immediate Patterns (Single Message)

Some patterns trigger immediately:

```rust
const IMMEDIATE_PATTERNS: &[&str] = &[
    "massive_changes",   // Large code deletions
    "literal_newlines",  // Syntax hallucinations
];

// No sliding window needed - trigger on first occurrence
if IMMEDIATE_PATTERNS.contains(&pattern_type) {
    return Some(Warning::immediate(pattern_type, message));
}
```

### Progressive Patterns (Multiple Messages)

Patterns that accumulate over conversation:

```rust
// Assumption Loops - Progressive thresholds
const ASSUMPTION_THRESHOLDS: &[(usize, usize)] = &[
    (5, 2),   // Tight loop: 2 in last 5 messages
    (10, 3),  // Recent trend: 3 in last 10 messages
    (20, 5),  // Persistent pattern: 5 in last 20 messages
];

// Repetitive Fixing - More aggressive thresholds
const REPETITIVE_THRESHOLDS: &[(usize, usize)] = &[
    (3, 2),   // Immediate loop: 2 in last 3 messages
    (10, 4),  // Sustained attempts: 4 in last 10 messages
    (20, 7),  // Chronic issue: 7 in last 20 messages
];

// Code Duplication - Moderate thresholds
const DUPLICATION_THRESHOLDS: &[(usize, usize)] = &[
    (10, 2),  // Recent duplication: 2 in last 10 messages
    (20, 3),  // Pattern of recreation: 3 in last 20 messages
];
```

## Warning Generation

### Message-Based Warning Format

```rust
pub struct PatternWarning {
    pub id: String,
    pub pattern_type: String,
    pub severity: Severity,
    pub message: String,
    pub details: MessageWindowDetails,
}

pub struct MessageWindowDetails {
    pub window_size: usize,
    pub occurrence_count: usize,
    pub message_range: (usize, usize),  // (start_seq, end_seq)
    pub trigger_description: String,
}

impl PatternWarning {
    pub fn from_window_trigger(
        pattern_type: &str,
        window: &MessageWindow,
        occurrences: usize,
        current_seq: usize,
    ) -> Self {
        let message = match pattern_type {
            "assumption_loop" => format!(
                "Detected assumption-based debugging: {} occurrences in last {} messages",
                occurrences, window.size
            ),
            "repetitive_fixing" => format!(
                "Repetitive fixing attempts: {} similar attempts in last {} messages",
                occurrences, window.size
            ),
            _ => format!(
                "Pattern '{}': {} occurrences in last {} messages",
                pattern_type, occurrences, window.size
            ),
        };
        
        PatternWarning {
            id: generate_warning_id(),
            pattern_type: pattern_type.to_string(),
            severity: determine_severity(pattern_type, window),
            message,
            details: MessageWindowDetails {
                window_size: window.size,
                occurrence_count: occurrences,
                message_range: (
                    current_seq.saturating_sub(window.size),
                    current_seq
                ),
                trigger_description: format!(
                    "Triggered by {} occurrences in {} message window",
                    occurrences, window.size
                ),
            },
        }
    }
}
```

## Implementation Example

### Complete Detection Flow

```rust
pub struct MessageBasedDetector {
    sequence_tracker: MessageSequenceTracker,
    pattern_counters: HashMap<String, MessagePatternCounter>,
    pattern_matchers: HashMap<String, Vec<Regex>>,
}

impl MessageBasedDetector {
    pub fn process_message(&mut self, message: &AssistantMessage) -> Vec<PatternWarning> {
        let mut warnings = Vec::new();
        let sequence = self.sequence_tracker.get_or_assign_sequence(&message.id);
        
        // Check each pattern type
        for (pattern_type, patterns) in &self.pattern_matchers {
            // Check if content matches any pattern
            let matched = patterns.iter().any(|regex| {
                regex.is_match(&message.accumulated_text)
            });
            
            if matched {
                // Get or create counter for this pattern type
                let counter = self.pattern_counters
                    .entry(pattern_type.clone())
                    .or_insert_with(|| {
                        MessagePatternCounter::new(
                            pattern_type,
                            get_windows_for_pattern(pattern_type)
                        )
                    });
                
                // Add occurrence
                counter.add_occurrence(message.id.clone(), sequence);
                
                // Check if warning should trigger
                if let Some(triggered_window) = counter.should_trigger_warning(sequence) {
                    warnings.push(PatternWarning::from_window_trigger(
                        pattern_type,
                        &triggered_window,
                        counter.count_in_window(&triggered_window, sequence),
                        sequence
                    ));
                }
            }
        }
        
        warnings
    }
}
```

## Testing Message-Based Detection

### Unit Test Example

```rust
#[cfg(test)]
mod tests {
    use super::*;
    
    #[test]
    fn test_message_window_detection() {
        let mut detector = MessageBasedDetector::new();
        
        // Simulate message sequence with assumption pattern
        let messages = vec![
            ("msg_001", "Working on the implementation"),
            ("msg_002", "The issue is likely in the configuration"),
            ("msg_003", "Checking the database connection"),
            ("msg_004", "This might be a caching problem"),
            ("msg_005", "Let me try a different approach"),
        ];
        
        let mut warnings_triggered = false;
        
        for (msg_id, content) in messages {
            let message = AssistantMessage {
                id: msg_id.to_string(),
                accumulated_text: content.to_string(),
                sequence_number: 0,  // Will be assigned
                last_updated: Utc::now(),
                is_complete: true,
            };
            
            let warnings = detector.process_message(&message);
            
            // Should trigger after msg_004 (2 assumptions in 5 messages)
            if msg_id == "msg_004" || msg_id == "msg_005" {
                assert!(!warnings.is_empty(), 
                    "Should trigger warning at message {}", msg_id);
                warnings_triggered = true;
            }
        }
        
        assert!(warnings_triggered, "Pattern should have triggered warning");
    }
}
```

## Performance Characteristics

### Memory Usage
- **O(n)** where n = max window size (typically 20)
- Bounded collections with automatic cleanup
- ~1KB per active pattern counter

### CPU Usage
- **O(p × r)** where p = patterns, r = regex checks
- Regex compilation cached at startup
- Integer comparisons for window checks

### Scalability
- Handles 100+ messages/minute easily
- Memory bounded regardless of session length
- No performance degradation over time

---

**Previous**: [JSONL Streaming](jsonl-streaming.md) | **Next**: [Patterns](patterns.md)