# Gibraltar-Rails v2.0 - Pattern Detection Engine

## Navigation
- **Previous**: [Architecture](architecture.md)
- **Current**: Patterns
- **Next**: [Integration](integration.md)
- **Related**: [JSONL Streaming](jsonl-streaming.md) | [Message-Based Detection](message-based-detection.md) | [Performance Monitoring](performance-monitoring.md) | [User Experience](user-experience.md)

---

## Pattern Detection Philosophy

Gibraltar-Rails uses **deterministic, regex-based pattern detection** with **message-based sliding windows** to identify Claude Code hallucination patterns. This approach ensures:

- **Consistency**: Same inputs always produce same results
- **Transparency**: Users can understand exactly what triggers warnings
- **Maintainability**: No AI models or complex configuration to manage
- **Performance**: Fast, low-resource pattern matching
- **Reliability**: No dependency on external services or models
- **Context-Aware**: Message-based windows align with conversation flow

> **Important**: Pattern detection uses **message sequence numbers**, not time-based windows. See [Message-Based Detection](message-based-detection.md) for rationale and implementation details.

## Core Hallucination Patterns

### 1. Massive Code Changes

**Problem**: Claude Code occasionally suggests massive deletions with minimal additions, often due to hallucination about code structure or missing context.

**Detection Pattern:**
```rust
const MASSIVE_CHANGES_PATTERN: &str = r"\+(\d{2,}).*-(\d{2,})";
const MASSIVE_CHANGES_THRESHOLD: usize = 1; // Immediate trigger

struct MassiveChangesDetector {
    // No configuration fields - all hardcoded
}

impl MassiveChangesDetector {
    fn detect(&self, content: &str) -> Option<Warning> {
        // Detect code diffs with >50 deletions and <10 additions
        // Indicates potential hallucination causing large code removal
        if let Some(caps) = MASSIVE_CHANGES_PATTERN.captures(content) {
            let additions: usize = caps[1].parse().unwrap_or(0);
            let deletions: usize = caps[2].parse().unwrap_or(0);
            
            if deletions > 50 && additions < 10 {
                return Some(Warning::new(
                    "massive_changes",
                    format!("Large code removal detected: +{} -{}", additions, deletions),
                    Severity::Warning
                ));
            }
        }
        None
    }
}
```

**Examples of Triggering Content:**
- Git diff output: `+5 additions, -127 deletions`
- Code change summaries mentioning large removals
- File replacement operations with minimal new content

### 2. Literal Newline Injection

**Problem**: Claude Code sometimes injects literal `\n` strings into code where actual newlines should be used, indicating confusion about string formatting.

**Actual Implementation (src/patterns.rs):**
```rust
// Hardcoded pattern and immediate trigger
let literal_newlines = Regex::new(r#""\\n"(?!["])"#)?;
const LITERAL_NEWLINES_THRESHOLD: usize = 1;  // Immediate trigger

// Detection method in PatternEngine
fn check_literal_newlines(&self, content: &str) -> Option<PatternWarning> {
    if self.literal_newlines.is_match(content) {
        log_warn!("Literal newlines pattern detected");
        Some(PatternWarning {
            pattern_type: "literal_newlines".to_string(),
            message: "Detected literal \\n injection (syntax hallucination)".to_string(),
            severity: WarningSeverity::Critical,
            count: 1,
            time_window: "immediate".to_string(),
            detected_at: Instant::now(),
        })
    } else {
        None
    }
}
```

**Examples of Triggering Content:**
- `console.log("Hello\nWorld");` (should be actual newline)
- `message = "Line 1\nLine 2";` (in contexts expecting real line breaks)
- Template strings with escaped newlines instead of line breaks

### 3. Assumption Loops

**Problem**: Claude Code gets stuck in loops of assumptions and guessing, using phrases like "the issue is likely" repeatedly without making concrete progress.

**Detection Patterns:**
```rust
const ASSUMPTION_PATTERNS: &[&str] = &[
    r"(?:the )?issue is likely (?:in|with|caused by)",
    r"this (?:might be|could be|is likely)",
    r"(?:let me|I'll) (?:try|attempt) (?:a different|another) approach"
];

// Hardcoded message-based sliding window thresholds
const ASSUMPTION_THRESHOLDS: &[(usize, usize)] = &[
    (5, 2),   // Last 5 messages: 2 occurrences
    (10, 3),  // Last 10 messages: 3 occurrences
    (20, 5),  // Last 20 messages: 5 occurrences
];
```

**Examples of Triggering Content:**
- "The issue is likely in the database connection"
- "This might be a caching problem, let me try a different approach"
- "The problem could be with the API endpoint"

**Threshold Logic**: Triggers when assumption phrases appear too frequently within message windows, indicating Claude is guessing rather than systematically debugging.

### 4. Code Duplication/Reinvention

**Problem**: Claude Code sometimes creates new implementations instead of using existing code, or bypasses established patterns in the codebase.

**Detection Patterns:**
```rust
const DUPLICATION_PATTERNS: &[&str] = &[
    r"(?:let me|I'll) (?:create|build|write) (?:a|my) (?:new|custom)",
    r"(?:instead of using|rather than use|bypassing) (?:the )?existing",
    r"(?:temporarily|for now).*(?:bypass|avoid|skip)"
];

// Hardcoded message-based sliding window thresholds
const DUPLICATION_THRESHOLDS: &[(usize, usize)] = &[
    (10, 2),  // Last 10 messages: 2 occurrences
    (20, 3),  // Last 20 messages: 3 occurrences
];
```

**Examples of Triggering Content:**
- "Let me create a new authentication system"
- "Instead of using the existing validation, I'll build a custom one"
- "For now, let's bypass the existing error handling"

**Purpose**: Catches when Claude Code is recreating functionality that likely already exists, wasting development time.

### 5. Repetitive Fixing Attempts

**Problem**: Claude Code gets stuck making repeated attempts to fix the same issue without learning from previous failures.

**Detection Patterns:**
```rust
const REPETITIVE_PATTERNS: &[&str] = &[
    r"let me (?:fix|correct|adjust) (?:the|this)",
    r"(?:the|this) (?:issue|problem) persists",
    r"let me check.*again"
];

// Hardcoded message-based sliding window thresholds
const REPETITIVE_THRESHOLDS: &[(usize, usize)] = &[
    (3, 2),   // Last 3 messages: 2 occurrences (immediate loop)
    (10, 4),  // Last 10 messages: 4 occurrences
    (20, 7),  // Last 20 messages: 7 occurrences
];
```

**Examples of Triggering Content:**
- "Let me fix this again"
- "The problem persists, let me try once more"
- "Let me check the configuration again"

**Purpose**: Identifies when Claude Code is in an ineffective loop of similar attempts rather than changing strategy.

## Message-Based Sliding Window Counter System

The core of Gibraltar-Rails' pattern detection uses message-based sliding window counters to track pattern frequency across conversation messages:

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
    pub fn add_occurrence(&mut self, message_id: String, message_sequence: usize, session_id: String) {
        let occurrence = MessageOccurrence {
            message_id,
            message_sequence,
            session_id,
        };
        self.message_occurrences.push_back(occurrence);
        self.cleanup_old_entries(message_sequence);
    }
    
    pub fn should_trigger_warning(&mut self, current_sequence: usize) -> bool {
        self.cleanup_old_entries(current_sequence);
        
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
    
    fn cleanup_old_entries(&mut self, current_sequence: usize) {
        let max_window = self.thresholds.keys().max().unwrap_or(&0);
        let window_start = current_sequence.saturating_sub(*max_window);
        
        while let Some(front) = self.message_occurrences.front() {
            if front.message_sequence <= window_start {
                self.message_occurrences.pop_front();
            } else {
                break;
            }
        }
    }
}
```

### Multiple Message Windows

Each pattern uses multiple message-based windows to catch different types of problematic behavior:

- **Short-term (3-5 messages)**: Rapid repetition indicating immediate loops
- **Medium-term (10 messages)**: Sustained problematic patterns within recent conversation
- **Long-term (20 messages)**: Persistent issues over extended conversation history

**Advantages of Message-Based Thresholds:**
- **Conversational Context**: Patterns align with actual conversation flow
- **Consistent Behavior**: Works regardless of typing speed or response delays  
- **User Experience**: Warnings correlate with message count, not arbitrary time
- **Simpler Logic**: No timezone handling or duration calculations needed

## Pattern Accuracy & Validation

### False Positive Mitigation

**Context Awareness:**
- Exclude patterns within code blocks and comments
- Filter out legitimate debugging workflows
- Ignore patterns in documentation and examples

**Threshold Tuning:**
- Conservative thresholds to minimize false positives
- Multiple time windows to require sustained patterns
- Immediate triggers only for clear hallucinations (massive changes, literal newlines)

### Validation Methodology

**Pattern Testing:**
```rust
#[cfg(test)]
mod tests {
    use super::*;
    
    #[test]
    fn test_assumption_pattern_detection() {
        let detector = AssumptionLoopDetector::new();
        
        // Should trigger
        assert!(detector.matches("The issue is likely in the database connection"));
        assert!(detector.matches("This might be a caching problem"));
        
        // Should not trigger (legitimate debugging)
        assert!(!detector.matches("The likely cause is documented in the logs"));
        assert!(!detector.matches("// The issue is likely in the database"));
    }
    
    #[test]
    fn test_message_based_thresholds() {
        let mut counter = MessagePatternCounter::new("assumption_loop");
        
        // Add occurrences within last 5 messages - should trigger
        counter.add_occurrence("msg_001".to_string(), 20, "session_123".to_string());
        counter.add_occurrence("msg_002".to_string(), 23, "session_123".to_string());
        
        // Should trigger: 2 occurrences in last 5 messages (threshold: 5->2)
        assert!(counter.should_trigger_warning(25));
        
        // Should not trigger if messages are outside window
        counter.add_occurrence("msg_003".to_string(), 10, "session_123".to_string()); // Too old
        assert!(!counter.should_trigger_warning(30)); // Only 2 occurrences in last 5 messages
    }
}
```

### Performance Validation

**Regex Performance:**
- Benchmark pattern matching against large JSONL files
- Optimize patterns for speed without sacrificing accuracy
- Cache compiled regex patterns for repeated use

**Memory Usage:**
- Limit sliding window history to prevent unbounded growth
- Periodic cleanup of old pattern counters
- Maximum queue depths for pattern detection

## Pattern Evolution Strategy

### User Feedback Integration

**False Positive Reports:**
- Track patterns that users frequently dismiss
- Adjust thresholds based on real-world usage
- Add exclusions for commonly misidentified legitimate code

**Missing Pattern Reports:**
- Collect examples of hallucinations not caught by existing patterns
- Analyze common failure modes for new pattern development
- Prioritize patterns with highest impact on developer productivity

### Pattern Maintenance

**Regular Review:**
- Quarterly review of pattern accuracy metrics
- Analysis of Claude Code behavior changes over time
- Updates to patterns based on new hallucination types

**Version Compatibility:**
- Monitor Claude Code updates for behavior changes
- Adjust patterns when Claude's language patterns evolve
- Maintain backward compatibility with older Claude versions

---

**Previous**: [Architecture](architecture.md) | **Next**: [Integration](integration.md)