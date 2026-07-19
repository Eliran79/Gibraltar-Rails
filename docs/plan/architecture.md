# Gibraltar-Rails v2.0 - Technical Architecture

## Navigation
- **Previous**: [Overview](overview.md)
- **Current**: Architecture
- **Next**: [JSONL Streaming](jsonl-streaming.md)
- **Related**: [Patterns](patterns.md) | [Integration](integration.md) | [Implementation Phases](implementation-phases.md)

---

## System Components

```
Gibraltar-Rails Binary (Current Implementation)
├── Core Modules (Implemented)
│   ├── Error Handling (src/errors.rs)
│   │   ├── Gibraltar-RailsError enum with severity levels
│   │   ├── Error recovery strategies
│   │   └── User-actionable error messages
│   ├── Logging System (src/logging.rs)
│   │   ├── Console-only logging with color coding
│   │   ├── Debug mode via CLAUDERAILS_DEBUG env var
│   │   └── Operation timing with RAII timers
│   ├── Health Tracking (src/health.rs)
│   │   ├── Health state management (Healthy/Degraded/Failing/Stopped)
│   │   ├── Error rate tracking with consecutive error limits
│   │   └── Automatic recovery and degradation logic
│   ├── Resource Protection (src/resources.rs)
│   │   ├── Hardcoded resource limits (1MB lines, 100MB files, 50MB RAM)
│   │   ├── Memory usage monitoring (platform-specific)
│   │   └── Guard functions for JSONL and file operations
│   └── Pattern Detection Engine (src/patterns.rs)
│       ├── 5 core hallucination patterns (hardcoded regex)
│       ├── Message-based sliding window counters (NOT time-based)
│       └── Pattern warning generation with severity levels
│
├── Planned Components (Not Yet Implemented)
│   ├── Project Management (add/remove/list projects)
│   ├── JSONL File Watcher (notify crate integration)
│   ├── Streaming Message Tracker (message.id based deduplication)
│   │   ├── Real-time content accumulation
│   │   ├── Message sequence tracking
│   │   └── Incremental pattern detection
│   ├── Warning File Writer (.claude/gibraltar-rails-warnings.json)
│   └── Project Storage (~/.config/gibraltar-rails/projects.json)
│
└── Claude Code Integration (Not Yet Implemented)
    ├── SessionStart Hook → Launches Gibraltar-Rails monitoring
    ├── Notification Hook → Displays warnings from file
    └── Slash Commands → gibraltar-rails:on/off/status for user control
```

## Data Flow - Read vs Write Operations

```
1. User adds project: gibraltar-rails add /path/to/project
2. Claude Code starts session → SessionStart hook → Gibraltar-Rails checks if current project is monitored
3. If monitored: Gibraltar-Rails begins monitoring with hardcoded patterns
4. User prompts → Claude responds → Claude Code writes to JSONL file in real-time
5. Gibraltar-Rails reads JSONL updates → Detects hardcoded patterns → Writes warnings to .claude/gibraltar-rails-warnings.json
6. Claude Code Notification hook → Reads warnings → Displays to user
7. User acknowledges warnings → Claude Code marks as read in JSON file

Gibraltar-Rails File Operations:
- READ: ~/.claude/projects/[hash]/[session].jsonl (Claude Code writes these)
- WRITE: [project]/.claude/gibraltar-rails-warnings.json (Gibraltar-Rails warnings only)
- READ/WRITE: ~/.config/gibraltar-rails/projects.json (Gibraltar-Rails project management)
```

## File Structure & Storage

### Claude Code Session Storage
```
~/.claude/projects/[project-hash]/
├── [session-id].jsonl          # Real-time conversation logs
└── .claude/
    ├── settings.json           # Project-level Claude Code configuration
    └── gibraltar-rails-warnings.json # Active warnings for display

~/.config/gibraltar-rails/
└── projects.json               # List of monitored project paths
```

### JSONL Message Format

**Actual Claude Code JSONL Structure (Complex):**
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
        "text": "The issue is likely in the Pydantic response model..."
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

**Key Streaming Behavior:**
- Same `message.id` appears multiple times as response streams (5-10+ entries per message)
- Content accumulates in real-time updates as Claude generates response
- Text content is nested in `message.content[].text` array structure
- Multiple content blocks possible (text, tool_use, thinking)
- Pattern detection runs incrementally on each streaming update

> **Critical**: See [JSONL Streaming](jsonl-streaming.md) for complete streaming implementation requirements.

### Warning File Format
```json
{
  "warnings": [
    {
      "id": "w_001",
      "timestamp": "2025-01-15T10:30:20Z",
      "session_id": "77b52688-5ec2-4264-98a4-f9878e153dde",
      "pattern_type": "assumption_loop",
      "severity": "warning",
      "message": "Detected assumption-based debugging: 'The issue is likely...' (3 occurrences in last 10 messages)",
      "count": 3,
      "message_window": 10,
      "message_sequence_range": [15, 25],
      "acknowledged": false
    }
  ]
}
```

## Component Architecture Details

### Streaming Message Data Structures

**Updated Rust Data Structures for Complex JSONL:**
```rust
#[derive(Deserialize)]
struct ConversationEntry {
    #[serde(rename = "type")]
    entry_type: String,
    message: MessageContent,
    timestamp: String,
    #[serde(rename = "sessionId")]
    session_id: String,
    #[serde(rename = "parentUuid")]
    parent_uuid: Option<String>,
    uuid: String,
}

#[derive(Deserialize)]
struct MessageContent {
    id: String,
    role: String,
    content: Option<Vec<ContentBlock>>,
    #[serde(rename = "stop_reason")]
    stop_reason: Option<String>,
    usage: Option<TokenUsage>,
}

#[derive(Deserialize)]
struct ContentBlock {
    #[serde(rename = "type")]
    content_type: String,
    text: Option<String>,
    // Additional fields for tool_use content blocks
}

#[derive(Deserialize)]
struct TokenUsage {
    input_tokens: u32,
    output_tokens: u32,
    cache_creation_input_tokens: Option<u32>,
    cache_read_input_tokens: Option<u32>,
}

// Streaming message tracker
pub struct StreamingMessageTracker {
    active_messages: HashMap<String, AssistantMessage>, // message.id -> content
    session_sequence: usize, // Message sequence counter
    pattern_counters: HashMap<String, MessagePatternCounter>,
}

pub struct AssistantMessage {
    id: String,
    accumulated_text: String,
    sequence_number: usize,
    last_updated: DateTime<Utc>,
}

// Message-based pattern counters (replaces time-based)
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
```

### 1. Error Handling System (Implemented)

**Responsibilities:**
- Define all error types for the system
- Provide error severity classification (Warning/Recoverable/Fatal)
- Generate user-actionable error messages
- Support error recovery decisions

**Current Implementation (src/errors.rs):**
```rust
pub enum Gibraltar-RailsError {
    FileOperation { path: PathBuf, source: std::io::Error },
    PatternDetection { pattern_name: String, message: String },
    ResourceLimit { resource: String, current: usize, limit: usize },
    InvalidProjectPath { path: PathBuf, reason: String },
    WarningFile { operation: String, source: Box<dyn std::error::Error + Send + Sync> },
    SessionMonitoring { session_id: String, message: String },
}

pub enum ErrorSeverity {
    Warning,      // Continue monitoring, log warning
    Recoverable,  // Stop current operation, continue session
    Fatal,        // Stop session monitoring, requires restart
}

// Helper macros for common error creation patterns
macro_rules! file_error { ... }
macro_rules! resource_limit { ... }
macro_rules! pattern_error { ... }
macro_rules! path_error { ... }
```

### 2. Logging System (Implemented)

**Responsibilities:**
- Provide console logging with color coding
- Support debug mode via environment variable
- Track operation timing for performance debugging
- Format paths and provide consistent error reporting

**Current Implementation (src/logging.rs):**
```rust
// Debug mode controlled by CLAUDERAILS_DEBUG env var
static DEBUG_MODE: AtomicBool = AtomicBool::new(false);

// Console logging macros with color coding
macro_rules! log_info { ... }    // Cyan output
macro_rules! log_warn { ... }    // Yellow output  
macro_rules! log_error { ... }   // Red output
macro_rules! log_debug { ... }   // Gray output (only if debug enabled)

// RAII-based operation timing
pub struct OperationTimer {
    operation: String,
    start: Instant,
}
// Automatically logs duration when dropped
// Warns if operation takes >100ms
```

### 3. Health Tracking System (Implemented)

**Responsibilities:**
- Track service health state (Healthy/Degraded/Failing/Stopped)
- Monitor consecutive errors and error rates
- Provide automatic recovery and degradation logic
- Generate health diagnostics for debugging

**Current Implementation (src/health.rs):**
```rust
// Hardcoded health thresholds
const MAX_CONSECUTIVE_ERRORS: u32 = 5;
const DEGRADED_ERROR_THRESHOLD: u32 = 3;
const FAILING_ERROR_THRESHOLD: u32 = 8;
const ERROR_RATE_WINDOW: Duration = Duration::from_secs(60);

pub enum HealthState {
    Healthy,
    Degraded { reason: String },
    Failing { consecutive_errors: u32 },
    Stopped,
}

pub struct HealthTracker {
    current_state: HealthState,
    consecutive_errors: u32,
    last_error_time: Option<Instant>,
    error_count_last_minute: u32,
    last_successful_operation: Option<Instant>,
}

// Automatic state transitions based on error patterns
// Recovery on successful operations
// Service stop conditions for excessive errors
```

### 4. Resource Protection System (Implemented)

**Responsibilities:**
- Enforce hardcoded resource limits
- Validate line lengths and file sizes
- Monitor memory usage across platforms
- Guard JSONL and file operations

**Current Implementation (src/resources.rs):**
```rust
// Hardcoded resource limits from implementation plan
pub const MAX_LINE_LENGTH: usize = 1_048_576;    // 1MB per line
pub const MAX_FILE_SIZE: u64 = 104_857_600;      // 100MB per file
pub const MAX_MEMORY_USAGE: u64 = 52_428_800;    // 50MB per session
pub const MAX_RECURSION_DEPTH: usize = 32;       // Pattern detection depth

// Resource validation functions
pub fn check_line_length(line: &str) -> Result<(), ResourceError>;
pub fn check_file_size(path: &Path) -> Result<(), ResourceError>;
pub fn check_memory_usage() -> Result<(), ResourceError>;
pub fn check_recursion_depth(depth: usize) -> Result<(), ResourceError>;

// Guard functions for integration points
pub fn guard_jsonl_processing(line: &str) -> Result<(), Gibraltar-RailsError>;
pub fn guard_file_operation(path: &Path) -> Result<(), Gibraltar-RailsError>;

// Platform-specific memory tracking
// Linux: /proc/self/status VmRSS
// macOS/Windows: Simplified estimates for POC
```

### 5. Pattern Detection Engine (Implemented)

**Responsibilities:**
- Apply hardcoded regex patterns to content
- Maintain time-based sliding window counters (NOTE: Implementation uses time-based, not message-based as planned)
- Generate structured warnings with severity levels
- Provide deterministic, consistent pattern matching

**Current Implementation (src/patterns.rs):**
```rust
// Hardcoded pattern detection thresholds
const MASSIVE_CHANGES_THRESHOLD: usize = 1;          // Immediate trigger
const LITERAL_NEWLINES_THRESHOLD: usize = 1;         // Immediate trigger
const ASSUMPTION_LOOP_WINDOW_1MIN: usize = 2;        // 2 in 1 minute
const ASSUMPTION_LOOP_WINDOW_5MIN: usize = 3;        // 3 in 5 minutes
const DUPLICATION_WINDOW_5MIN: usize = 2;            // 2 in 5 minutes
const REPETITIVE_WINDOW_1MIN: usize = 3;             // 3 in 1 minute
const REPETITIVE_WINDOW_5MIN: usize = 5;             // 5 in 5 minutes

pub struct PatternEngine {
    // Hardcoded regex patterns
    massive_changes: Regex,
    literal_newlines: Regex,
    assumption_patterns: Vec<Regex>,
    duplication_patterns: Vec<Regex>,
    repetitive_patterns: Vec<Regex>,
    
    // Time-based sliding window counters (not message-based yet)
    assumption_counter: PatternCounter,
    duplication_counter: PatternCounter,
    repetitive_counter: PatternCounter,
}

// NOTE: Current implementation uses time-based windows (Duration)
// instead of message-based windows as specified in plan
struct PatternCounter {
    occurrences: VecDeque<Instant>,
    windows: Vec<(Duration, usize)>, // (window_size, threshold)
}
```

**Implementation Gap:** The current implementation uses time-based sliding windows with `Instant` timestamps instead of the planned message-based windows. This needs to be refactored to track message sequences for more accurate conversation-based detection.

## Integration Points

### Claude Code Hook System

**SessionStart Hook:**
```bash
gibraltar-rails monitor --project='$PWD' --session-id='$SESSION_ID'
```

**Notification Hook:**
```bash
gibraltar-rails display-warnings --project='$PWD'
```

**Slash Commands:**
- `gibraltar-rails:on` - Enable monitoring for current session
- `gibraltar-rails:off` - Disable monitoring for current session  
- `gibraltar-rails:status` - Show status and recent warnings

### File System Integration

**Read Operations:**
- JSONL session logs (Claude Code managed)
- Project configuration files
- Existing warning files for updates

**Write Operations:**  
- Project registry (`~/.config/gibraltar-rails/projects.json`)
- Warning files (`.claude/gibraltar-rails-warnings.json`)
- Temporary files during atomic operations

## Security Architecture

### Path Validation
```rust
pub fn validate_project_path(path_str: &str) -> Result<PathBuf, ProjectPathError> {
    // 1. Input sanitization
    if path_str.is_empty() {
        return Err(ProjectPathError::EmptyPath);
    }
    
    // 2. Shell metacharacter filtering
    let dangerous_chars = ['|', '&', ';', '$', '`', '(', ')', '{', '}', '[', ']'];
    if path_str.chars().any(|c| dangerous_chars.contains(&c)) {
        return Err(ProjectPathError::UnsafeCharacters);
    }
    
    // 3. Path canonicalization (prevents traversal attacks)
    let canonical_path = Path::new(path_str).canonicalize()
        .map_err(|_| ProjectPathError::InvalidPath)?;
    
    // 4. Directory and accessibility validation
    if !canonical_path.is_dir() || fs::read_dir(&canonical_path).is_err() {
        return Err(ProjectPathError::NotAccessible);
    }
    
    Ok(canonical_path)
}
```

### File Permissions
- Configuration files: 600 (user read/write only)
- Warning files: Managed by Claude Code's permission model
- No elevated privileges required
- No network access or external dependencies

## Performance Architecture

### Resource Limits
- **Memory**: <50MB RAM per monitored session
- **CPU**: <5% usage during active monitoring
- **File Size**: 1MB line limit for JSONL processing
- **Depth**: 32-level maximum parsing depth

### Optimization Strategies
- Streaming JSONL processing (no full file reads)
- Position-based file reading (read only new content)
- Bounded pattern detection queues
- Lazy evaluation of complex regex patterns
- Automatic cleanup of old warnings and counters

## Implementation Status & Gaps

### Implemented Components
✅ **Error Handling System** (src/errors.rs)
- Comprehensive error types with severity levels
- User-actionable error messages
- Helper macros for error creation
- Recovery decision support

✅ **Logging System** (src/logging.rs)
- Console logging with color coding
- Debug mode via environment variable
- Operation timing with RAII timers
- Path formatting utilities

✅ **Health Tracking** (src/health.rs)
- Health state management with automatic transitions
- Consecutive error and error rate tracking
- Service degradation and recovery logic
- Diagnostic information generation

✅ **Resource Protection** (src/resources.rs)
- Hardcoded resource limits enforcement
- Line length and file size validation
- Memory usage monitoring (platform-specific)
- Guard functions for integration points

✅ **Pattern Detection Engine** (src/patterns.rs)
- All 5 core hallucination patterns implemented
- Regex-based pattern matching
- Warning generation with severity levels
- ⚠️ Uses time-based windows (needs refactoring to message-based)

### Missing Components
❌ **Project Management System**
- Project add/remove/list functionality
- Project storage in ~/.config/gibraltar-rails/
- Path validation and sanitization

❌ **File Watcher Service**
- JSONL file monitoring with notify crate
- Streaming message tracking by message.id
- Content accumulation across updates

❌ **Warning File Writer**
- Writing warnings to .claude/gibraltar-rails-warnings.json
- Atomic file operations
- Warning acknowledgment support

❌ **Claude Code Integration**
- SessionStart and Notification hooks
- Slash command handlers
- Hook registration helpers

❌ **Main Entry Point**
- CLI command parsing
- Service orchestration
- Daemon mode support

### Architecture Refactoring Needed

1. **Pattern Detection Windows**: Current implementation uses time-based sliding windows with `Duration` and `Instant`. Needs refactoring to message-based windows for better conversation context.

2. **Module Integration**: The implemented modules are standalone and need integration through a main orchestrator.

3. **Async Runtime**: Need to add tokio for async file watching and concurrent monitoring.

4. **Testing Infrastructure**: While modules have unit tests, integration testing framework is needed.

## Error Handling & Resilience (As Implemented)

### Fault Tolerance
- Error severity classification enables appropriate recovery strategies
- Health tracker automatically degrades service on high error rates
- Resource guards prevent system exhaustion
- Logging system provides debugging visibility

### Error Recovery
- `should_continue()` methods determine if monitoring can proceed
- Health state transitions provide automatic recovery on success
- Resource validation allows operations to continue if checks fail
- Comprehensive error context for debugging

### Development Recommendations

1. **Immediate Priority**: Implement main.rs with CLI parsing to tie modules together
2. **Critical Path**: Add JSONL file watcher to enable real monitoring
3. **Refactor Need**: Convert pattern detection from time-based to message-based windows
4. **Integration Focus**: Implement warning file writer for Claude Code integration
5. **Testing Strategy**: Add integration tests for module interactions

---

**Previous**: [Overview](overview.md) | **Next**: [Patterns](patterns.md)