# Gibraltar-Rails PRD v2.0

## Mission Statement
Provide real-time, deterministic detection of Claude Code hallucination patterns to prevent escalation and notify developers before productivity loss, through non-intrusive monitoring and user-configurable alerts.

## Core Philosophy
1. **Non-blocking alerts only** - Gibraltar-Rails never interrupts Claude Code execution
2. **Developer autonomy** - Users choose to accept or ignore recommendations
3. **Local-first tool** - Single developer focused, no team/enterprise scope
4. **Event-driven detection** - Stateless approach, fault-tolerant by design
5. **Deterministic patterns** - Regex-based detection, not AI interpretation

## Core Features

### 1. Session Monitor (Rust-based)
- **JSONL Stream Parser**: Real-time monitoring of `~/.claude/projects/[project-hash]/*.jsonl` using notify crate
  - Handles complex nested JSON structure with `message.content[].text`
  - Deduplicates streaming updates by `message.id`
  - Accumulates content from multiple updates per message
- **Memory-efficient Processing**: Streaming with 1MB line limits and bounded memory usage
- **Cross-Platform Support**: Works on Linux, macOS, Windows with platform-native file watching
- **Hook Integration**: SessionStart hook launches monitoring, Notification hook displays warnings

### 2. Pattern Detection Engine
```rust
// Core Hallucination Patterns (Rust regex implementation)

// 1. Massive Code Changes Pattern
pub const MASSIVE_CHANGES_PATTERN: &str = r"\+(\d{2,}).*-(\d{2,})";

// 2. Literal Newline Injection Pattern  
pub const LITERAL_NEWLINES_PATTERN: &str = r#""\\n"(?!["])"#;

// 3. Assumption Loop Patterns
pub const ASSUMPTION_PATTERNS: &[&str] = &[
    r"(?:the )?issue is likely (?:in|with|caused by)",
    r"this (?:might be|could be|is likely)",
    r"(?:let me|I'll) (?:try|attempt) (?:a different|another) approach"
];

// 4. Code Duplication/Reinvention Patterns
pub const DUPLICATION_PATTERNS: &[&str] = &[
    r"(?:let me|I'll) (?:create|build|write) (?:a|my) (?:new|custom)",
    r"(?:instead of using|rather than use|bypassing) (?:the )?existing",
    r"(?:temporarily|for now).*(?:bypass|avoid|skip)"
];

// 5. Repetitive Fixing Patterns
pub const REPETITIVE_PATTERNS: &[&str] = &[
    r"let me (?:fix|correct|adjust) (?:the|this)",
    r"(?:the|this) (?:issue|problem) persists",
    r"let me check.*again"
];
```

### 3. Alert System (Non-Blocking)
- **File-based Warnings**: `.claude/gibraltar-rails-warnings.json` for inter-process communication
- **Platform-native Notifications**: 
  - Linux: `notify-send`
  - macOS: `osascript` with display notification
  - Windows: Windows notification APIs
- **Hook-driven Display**: Claude Code Notification hook reads and displays warnings
- **Message-Based Sliding Windows**: Pattern detection based on message sequences, not time
  - Example: 2 occurrences in last 5 messages triggers warning
  - Aligns with conversational flow, not arbitrary time periods
- **Warning Acknowledgment**: Users can mark warnings as read to prevent re-notification

### 4. User Preferences (JSON Configuration)
- **Pattern Configuration**: `.claude/gibraltar-rails-config.json` with per-pattern settings:
  - Enable/disable individual patterns
  - Custom thresholds (immediate, 5 messages, 10 messages, 20 messages)
  - Severity levels (info/warning/critical)
- **Notification Limits**: Configurable rate limiting with cooldown periods
- **Runtime Updates**: Slash command integration:
  - `/gibraltar-rails-config pattern assumption_loops --threshold 10msg:4`
  - `/gibraltar-rails-config disable literal_newlines`
  - `/gibraltar-rails-config notification-limit 5 per minute`

## User Stories

**As a developer using Claude Code:**
- I want to be alerted when Claude starts making assumptions without verification
- I want to know when Claude attempts to recreate existing functionality  
- I want notifications about massive unexpected code changes
- I want to control alert frequency to avoid notification fatigue
- I want to quickly enable/disable specific warning types during sessions

## Technical Requirements

### Performance
- **Real-time Detection**: Warnings appear within 30 seconds of pattern occurrence
- **Memory Efficiency**: <50MB RAM per monitored session with 1MB line limits
- **CPU Impact**: <5% CPU usage during active monitoring
- **Rust Performance**: Compiled binary for optimal resource usage

### Integration  
- **Hook-based Integration**: 
  - SessionStart hook launches per-project monitoring service
  - Notification hook displays warnings from warning file
- **File System Access**: Read-only monitoring of JSONL session files
- **Zero Claude Code Modification**: Works with existing Claude Code installation
- **Service Management**: SystemD (Linux) and LaunchD (macOS) integration

### Configuration
- **File-based Config**: `.claude/gibraltar-rails-config.json` with JSON schema
- **Per-Project Settings**: Project-specific configuration overrides
- **Default Configuration**: Sensible defaults with optional customization
- **Atomic Updates**: Configuration changes applied immediately without restart

## Architecture

### Core Components
```
Gibraltar-Rails Rust Service (per project)
├── SessionStart Hook Listener
├── JSONL File Watcher (notify crate)
├── Pattern Detection Engine (regex-based)
├── Warning File Writer (.claude/gibraltar-rails-warnings.json)
├── Configuration Reader (.claude/gibraltar-rails-config.json)
└── Threshold Manager (sliding window counters)

Claude Code Integration
├── SessionStart Hook → Launches Gibraltar-Rails monitoring
├── Notification Hook → Displays warnings from file
└── User Commands → Update config files via slash commands
```

### Data Flow
```
1. Claude Code starts session → SessionStart hook → Gibraltar-Rails begins monitoring
2. User prompts → Claude responds → JSONL file updates in real-time
3. Gibraltar-Rails detects patterns → Writes warnings to .claude/gibraltar-rails-warnings.json
4. Claude Code Notification hook → Reads warnings → Displays to user
5. User acknowledges warnings → Marked as read in JSON file
```

## Success Metrics
- **Detection Accuracy**: >90% true positive rate for known hallucination patterns
- **False Positive Rate**: <10% for legitimate development operations
- **Alert Responsiveness**: Warnings appear within 30 seconds of pattern occurrence
- **Resource Usage**: <50MB RAM and <5% CPU per monitored session
- **User Engagement**: >70% of alerts acknowledged and acted upon
- **Zero False Blocks**: No interference with legitimate Claude Code operations

## Out of Scope
- **Team/Enterprise Configuration**: Individual developer tool only
- **Blocking/Prevention**: Gibraltar-Rails alerts but never stops Claude Code
- **Pattern Learning**: Static patterns, no ML/AI interpretation
- **Historical Analysis**: Focus on real-time detection, not session analytics