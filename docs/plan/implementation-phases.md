# Gibraltar-Rails v2.0 - Implementation Phases

## Navigation
- **Previous**: [User Experience](user-experience.md)
- **Current**: Implementation Phases
- **Next**: [Deployment](deployment.md)
- **Related**: [Architecture](architecture.md) | [JSONL Streaming](jsonl-streaming.md) | [Message-Based Detection](message-based-detection.md) | [Migration Guide](migration-to-message-based.md)

---

## Implementation Overview

Gibraltar-Rails development follows a 3-phase approach designed to deliver core value quickly while building toward production readiness. Each phase has clear deliverables, success criteria, and phase gates to ensure quality and progress.

**Total Timeline**: 6-7 weeks
**Development Approach**: Iterative with continuous testing and validation
**Quality Gates**: Each phase must pass testing before proceeding

## Critical Implementation Updates

> **IMPORTANT**: The implementation has been significantly updated based on JSONL streaming analysis. See [JSONL Streaming](jsonl-streaming.md) and [Migration Guide](migration-to-message-based.md) for full details.

### Key Changes from Original Plan:

1. **JSONL Structure**: Complex nested format with `message.content[].text`, not flat content
2. **Streaming Messages**: Same `message.id` appears multiple times - requires deduplication
3. **Message-Based Windows**: Pattern detection uses message sequences, not time windows
4. **Real-time Detection**: Patterns detected incrementally as Claude streams responses

## Phase 1: Core Monitoring Service (2-3 weeks)

**Goal**: Basic pattern detection with file-based notifications

### Week 1: Foundation

**Current Status**: ✅ **PARTIALLY COMPLETE**

**Completed Components:**
- ✅ Error handling system (src/errors.rs) - Comprehensive error types with severity levels
- ✅ Logging infrastructure (src/logging.rs) - Console logging with debug mode
- ✅ Health tracking (src/health.rs) - Service health monitoring and auto-recovery
- ✅ Resource protection (src/resources.rs) - Memory, file size, and line length limits

**Missing Components:**
- ❌ Main entry point and CLI parsing
- ❌ Project management CLI (add/remove/list commands)
- ❌ Project storage system (~/.config/gibraltar-rails/projects.json)
- ❌ JSONL file watcher with notify crate

**Implementation Details:**

**Project Structure:**
```
gibraltar-rails/
├── Cargo.toml
├── src/
│   ├── main.rs              # CLI entry point
│   ├── cli.rs               # Command parsing and dispatch
│   ├── project/             # Project management
│   │   ├── mod.rs
│   │   ├── storage.rs       # ProjectStorage implementation
│   │   └── validation.rs    # Path validation and security
│   ├── monitor/             # Core monitoring
│   │   ├── mod.rs
│   │   ├── watcher.rs       # JSONL file watching
│   │   └── session.rs       # Session management
│   └── patterns/            # Pattern detection (Week 2)
```

**Key Components:**
```rust
// Project storage with secure permissions
pub struct ProjectStorage {
    config_file: PathBuf,
}

// File watcher for JSONL monitoring with streaming support
pub struct JSONLWatcher {
    file_path: PathBuf,
    last_position: u64,
    watcher: RecommendedWatcher,
    message_tracker: StreamingMessageTracker,
}

// Streaming message tracker for real-time content accumulation
pub struct StreamingMessageTracker {
    active_messages: HashMap<String, AssistantMessage>, // message.id -> content
    session_sequence: usize, // Message sequence counter
    pattern_counters: HashMap<String, MessagePatternCounter>,
}

// Updated data structures for complex JSONL parsing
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

pub struct AssistantMessage {
    id: String,
    accumulated_text: String,
    sequence_number: usize,
    last_updated: DateTime<Utc>,
}

// CLI command handling  
#[derive(Parser)]
enum Commands {
    Add { path: String },
    Remove { path: String },
    List,
    Status,
}
```

**Week 1 Assessment:**
- ✅ Foundation modules implemented (errors, logging, health, resources)
- ❌ CLI commands not yet implemented
- ❌ Project storage not yet implemented
- ❌ File watcher not yet implemented
- ❌ JSONL parsing not yet implemented
- ❌ Streaming message tracking not yet implemented
- ✅ Cross-platform resource monitoring (Linux with fallbacks for macOS/Windows)

### Week 2: Pattern Engine

**Current Status**: ✅ **MOSTLY COMPLETE**

**Completed Components:**
- ✅ All 5 core hallucination patterns implemented (src/patterns.rs)
- ✅ Pattern detection with regex matching
- ✅ Warning severity classification (Info/Warning/Critical)
- ✅ Sliding window counter system (NOTE: time-based, not message-based)

**Implementation Differences:**
- ⚠️ TIME-BASED windows instead of message-based (uses Duration/Instant)
- ⚠️ No streaming message accumulation (needs JSONL parser first)
- ⚠️ No real-time incremental detection (batch mode only)

**Missing Components:**
- ❌ Atomic warning file writer
- ❌ Integration with JSONL streaming

**New Streaming Implementation Details:**
```rust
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
    
    fn extract_text_content(&self, message: &MessageContent) -> String {
        message.content
            .as_ref()
            .unwrap_or(&Vec::new())
            .iter()
            .filter_map(|block| {
                if block.content_type == "text" {
                    block.text.clone()
                } else {
                    None
                }
            })
            .collect::<Vec<String>>()
            .join("")
    }
}
```

**Pattern Implementation:**
```rust
// src/patterns/mod.rs
pub struct HardcodedPatternEngine {
    massive_changes: MassiveChangesDetector,
    literal_newlines: LiteralNewlineDetector,
    assumption_loops: AssumptionLoopDetector,
    code_duplication: CodeDuplicationDetector,
    repetitive_fixing: RepetitiveFixingDetector,
}

pub struct PatternDetection {
    pub pattern_type: String,
    pub severity: Severity,
    pub message: String,
    pub confidence: f64,
}

// Message-based sliding window counters
pub struct MessagePatternCounter {
    pattern_type: String,
    message_occurrences: VecDeque<MessageOccurrence>,
    thresholds: HashMap<usize, usize>, // window_size: min_count
}

#[derive(Debug, Clone)]
pub struct MessageOccurrence {
    message_id: String,
    message_sequence: usize,
    session_id: String,
}
```

**Warning System:**
```rust
// src/warnings/mod.rs
pub struct WarningFileWriter {
    project_path: PathBuf,
    warnings_file: PathBuf,
}

#[derive(Serialize, Deserialize)]
pub struct Warning {
    pub id: String,
    pub timestamp: DateTime<Utc>,
    pub session_id: String,
    pub pattern_type: String,
    pub severity: Severity,
    pub message: String,
    pub count: usize,
    pub time_window: String,
    pub acknowledged: bool,
}
```

**Week 2 Assessment:**
- ✅ All 5 core patterns implemented with regex
- ⚠️ Time-based counters implemented (not message-based as planned)
- ❌ Streaming accumulation not implemented (needs JSONL parser)
- ❌ Real-time incremental detection not implemented
- ✅ Warning generation with severity levels working
- ❌ Warning file writer not implemented

### Week 3: Integration & Testing

**Current Status**: ⚠️ **PARTIALLY COMPLETE**

**Completed Components:**
- ✅ Memory management with hardcoded limits (src/resources.rs)
- ✅ Error handling with severity levels (src/errors.rs)
- ✅ Health tracking with auto-recovery (src/health.rs)
- ✅ Logging with debug mode support (src/logging.rs)

**Missing Components:**
- ❌ SessionStart hook listener
- ❌ Main orchestrator to tie modules together
- ❌ Integration testing
- ⚠️ Limited cross-platform testing (Linux primary, fallbacks for others)

**Hook Integration:**
```rust
// src/hooks/mod.rs
pub struct HookHandler {
    project_storage: ProjectStorage,
    active_monitors: HashMap<String, SessionMonitor>,
}

impl HookHandler {
    pub async fn handle_session_start(&mut self, project_path: &str, session_id: &str) -> Result<(), Error> {
        // Check if project is monitored
        // Start monitoring if needed
        // Return immediately to not block Claude Code
    }
}
```

**Resource Management:**
```rust
// src/resources.rs  
pub struct ResourceLimits {
    pub max_line_length: usize,    // 1MB
    pub max_parse_depth: usize,    // 32 levels
    pub max_memory_usage: usize,   // 50MB
    pub max_open_files: usize,     // 100
}

pub struct ResourceMonitor {
    limits: ResourceLimits,
    current_usage: ResourceUsage,
}
```

**Week 3 Success Criteria:**
- [ ] Hook system integration works with Claude Code
- [ ] Resource usage stays within limits under load
- [ ] Graceful error handling for all failure modes
- [ ] Cross-platform testing passes on all targets

**Phase 1 Status Summary:**

**Completed (40%):**
- ✅ Core infrastructure modules (errors, logging, health, resources)
- ✅ Pattern detection engine with all 5 patterns
- ✅ Resource limits and memory management
- ✅ Error handling and recovery logic

**In Progress (20%):**
- ⚠️ Pattern detection using time-based windows (needs refactor to message-based)
- ⚠️ Cross-platform support (Linux complete, others simplified)

**Not Started (40%):**
- ❌ Main CLI entry point
- ❌ Project management system
- ❌ JSONL file watcher
- ❌ Streaming message parser
- ❌ Warning file writer
- ❌ Claude Code hook integration

**Critical Path Items:**
1. Implement main.rs with CLI parsing
2. Add JSONL file watcher with notify crate
3. Implement streaming message parser
4. Refactor pattern detection to use message-based windows
5. Add warning file writer

## Phase 2: Claude Code Integration (1-2 weeks)

**Goal**: Seamless hook-based integration with Claude Code

### Week 4: Hook System

**Deliverables:**
- [ ] SessionStart hook command implementation
- [ ] Notification hook command for warning display
- [ ] Slash command handlers (gibraltar-rails:on/off/status) for user control
- [ ] Hook registration helpers

**Hook Commands:**
```rust
// src/hooks/session_start.rs
pub async fn handle_session_start(project_path: &str, session_id: &str) -> Result<(), Error> {
    let mut handler = HookHandler::new().await?;
    handler.handle_session_start(project_path, session_id).await?;
    Ok(())
}

// src/hooks/notification.rs  
pub async fn display_warnings(project_path: &str) -> Result<String, Error> {
    let handler = NotificationHandler::new(project_path);
    handler.display_warnings().await
}

// src/hooks/slash_commands.rs
pub async fn handle_slash_command(command: &str, project_path: &str) -> Result<String, Error> {
    match command {
        "gibraltar-rails:on" => enable_monitoring(project_path).await,
        "gibraltar-rails:off" => disable_monitoring(project_path).await,
        "gibraltar-rails:status" => show_status(project_path).await,
        _ => Err(Error::UnknownCommand(command.to_string())),
    }
}
```

**Claude Code Hook Registration:**
```json
{
  "hooks": {
    "SessionStart": [
      {
        "type": "command",
        "command": "gibraltar-rails monitor --project='$PWD' --session-id='$SESSION_ID'"
      }
    ],
    "Notification": [
      {
        "type": "command", 
        "command": "gibraltar-rails display-warnings --project='$PWD'"
      }
    ]
  },
  "slash_commands": {
    "gibraltar-rails:on": {
      "description": "Enable Gibraltar-Rails monitoring for current session",
      "command": "gibraltar-rails enable --project='$PWD'"
    },
    "gibraltar-rails:off": {
      "description": "Disable Gibraltar-Rails monitoring for current session",
      "command": "gibraltar-rails disable --project='$PWD'"  
    },
    "gibraltar-rails:status": {
      "description": "Show Gibraltar-Rails monitoring status and recent warnings",
      "command": "gibraltar-rails status --project='$PWD'"
    }
  }
}
```

**Week 4 Success Criteria:**
- [ ] SessionStart hook launches monitoring automatically
- [ ] Notification hook displays warnings clearly
- [ ] Slash commands provide user control within Claude Code
- [ ] No interference with normal Claude Code operation

### Week 5: User Experience

**Deliverables:**
- [ ] Warning acknowledgment system
- [ ] Project status checking in current directory
- [ ] Installation script for automatic hook setup
- [ ] Documentation and usage examples

**Warning Acknowledgment:**
```rust
// src/warnings/acknowledgment.rs
pub async fn acknowledge_warning(project_path: &str, warning_id: &str) -> Result<(), Error> {
    let warnings_file = PathBuf::from(project_path).join(".claude/gibraltar-rails-warnings.json");
    
    let mut warning_data = load_warning_file(&warnings_file).await?;
    
    for warning in &mut warning_data.warnings {
        if warning.id == warning_id {
            warning.acknowledged = true;
            break;
        }
    }
    
    save_warning_file(&warnings_file, &warning_data).await?;
    Ok(())
}
```

**Installation Script:**
```bash
#!/bin/bash
# install-gibraltar-rails.sh

set -e

# 1. Detect platform and download appropriate binary
PLATFORM=$(uname -s | tr '[:upper:]' '[:lower:]')
ARCH=$(uname -m)

# 2. Install to ~/.local/bin/
mkdir -p "$HOME/.local/bin"
curl -L "https://releases.gibraltar-rails.dev/v2.0.0/gibraltar-rails-${PLATFORM}-${ARCH}" \
     -o "$HOME/.local/bin/gibraltar-rails"
chmod +x "$HOME/.local/bin/gibraltar-rails"

# 3. Register hooks in Claude Code settings
"$HOME/.local/bin/gibraltar-rails" install-hooks

echo "✅ Gibraltar-Rails installed successfully!"
echo "Use 'gibraltar-rails add \$(pwd)' to start monitoring a project."
```

**Week 5 Success Criteria:**
- [ ] Warning acknowledgment workflow is intuitive
- [ ] Installation script works on all platforms
- [ ] Status checking provides clear project information
- [ ] Documentation covers all user workflows

**Phase 2 Gate Criteria:**
- [ ] Claude Code integration is seamless and non-intrusive
- [ ] Users can control monitoring through slash commands
- [ ] Warning display is clear and actionable
- [ ] Installation process is simple and reliable
- [ ] User workflows are documented and tested

## Phase 3: Production Ready (1-2 weeks)

**Goal**: Deployment, optimization, and user feedback integration

### Week 6: Deployment

**Deliverables:**
- [ ] Cross-platform binary compilation (Linux, macOS, Windows)
- [ ] Service management (daemon mode, auto-restart)
- [ ] Installation script with dependency checking
- [ ] Uninstall/cleanup procedures

**Binary Distribution:**
```toml
# Cargo.toml
[package]
name = "gibraltar-rails"
version = "2.0.0"
edition = "2021"

[[bin]]
name = "gibraltar-rails"
path = "src/main.rs"

[dependencies]
tokio = { version = "1.0", features = ["full"] }
notify = "6.0"
serde_json = "1.0"
clap = { version = "4.0", features = ["derive"] }
dirs = "5.0"
```

**Cross-platform Build:**
```bash
# .github/workflows/release.yml
name: Release

on:
  push:
    tags: ["v*"]

jobs:
  build:
    strategy:
      matrix:
        include:
          - os: ubuntu-latest
            target: x86_64-unknown-linux-gnu
          - os: macos-latest  
            target: x86_64-apple-darwin
          - os: macos-latest
            target: aarch64-apple-darwin
          - os: windows-latest
            target: x86_64-pc-windows-msvc
```

**Service Management:**
```rust
// src/daemon.rs
pub struct DaemonManager {
    pid_file: PathBuf,
    log_file: PathBuf,
}

impl DaemonManager {
    pub async fn start_daemon(&self) -> Result<(), Error> {
        // Fork process on Unix
        // Create Windows service on Windows
        // Write PID file
        // Set up log rotation
    }
    
    pub async fn stop_daemon(&self) -> Result<(), Error> {
        // Read PID file
        // Send termination signal
        // Clean up resources
    }
}
```

**Week 6 Success Criteria:**
- [ ] Binaries build successfully for all target platforms
- [ ] Service management works reliably
- [ ] Installation script handles dependencies
- [ ] Clean uninstall removes all traces

### Week 7: Polish & Optimization

**Deliverables:**
- [ ] Performance optimization based on real usage
- [ ] Pattern accuracy tuning
- [ ] Error logging and debugging tools
- [ ] User feedback collection system

**Performance Optimization:**
```rust
// src/performance.rs
pub struct PerformanceMonitor {
    pattern_timings: HashMap<String, Duration>,
    memory_usage: usize,
    cpu_usage: f64,
}

impl PerformanceMonitor {
    pub fn benchmark_patterns(&mut self) {
        // Measure pattern detection performance
        // Identify slow patterns
        // Optimize regex compilation
    }
    
    pub fn memory_profile(&self) -> MemoryProfile {
        // Track memory usage by component
        // Identify memory leaks
        // Optimize buffer sizes
    }
}
```

**Feedback Collection:**
```rust
// src/feedback.rs
pub struct FeedbackCollector {
    feedback_file: PathBuf,
}

#[derive(Serialize, Deserialize)]
pub struct UserFeedback {
    pattern_accuracy: HashMap<String, f64>,
    false_positives: Vec<FalsePositiveReport>,
    missing_patterns: Vec<MissingPatternReport>,
    user_satisfaction: u8,
}
```

**Week 7 Success Criteria:**
- [ ] Performance meets all targets (<50MB RAM, <5% CPU)
- [ ] Pattern accuracy >90% on diverse test cases
- [ ] Comprehensive error logging and debugging
- [ ] Feedback collection system operational

**Phase 3 Gate Criteria:**
- [ ] Production-ready binaries for all platforms
- [ ] Performance benchmarks meet targets
- [ ] Error handling and logging comprehensive
- [ ] User feedback system collecting data
- [ ] Documentation complete and tested

## Current Implementation Gaps & Priorities

### Immediate Priorities (Critical Path)

1. **Main Entry Point** (src/main.rs)
   - CLI argument parsing with clap
   - Command dispatch (add/remove/list/monitor)
   - Service orchestration

2. **JSONL File Watcher** (src/watcher.rs)
   - Integrate notify crate
   - Handle file rotation and updates
   - Stream new lines to parser

3. **Message Parser** (src/parser.rs)
   - Parse complex Claude Code JSONL structure
   - Track messages by ID
   - Accumulate streaming content

4. **Pattern Detection Refactor**
   - Convert from time-based to message-based windows
   - Integrate with message parser
   - Real-time incremental detection

5. **Warning File Writer** (src/warnings.rs)
   - Atomic file operations
   - JSON serialization
   - Warning acknowledgment support

### Architecture Refactoring Needed

1. **Module Integration**: Connect standalone modules through main orchestrator
2. **Async Runtime**: Add tokio for concurrent monitoring
3. **Message-Based Windows**: Refactor pattern detection from time to message counting
4. **Testing Framework**: Add integration tests for module interactions

## Success Metrics & Validation

### Current Testing Status

**Unit Tests**: ✅ All implemented modules have tests
- Error handling tests
- Pattern detection tests  
- Resource limit tests
- Health state transition tests

**Integration Tests**: ❌ Not yet implemented
- Need JSONL parser first
- Require file watcher implementation
- End-to-end workflow testing needed

### Quantitative Goals (Not Yet Measurable)

**Detection Accuracy**: Target >90% true positive rate
- Cannot measure without JSONL parser
- Need real Claude Code conversation data
- Requires message-based window implementation

**Response Time**: Warnings appear within 30 seconds of pattern occurrence
- Real-time JSONL processing with <5 second detection latency
- Warning file write operations <100ms
- Hook system response <2 seconds

**Resource Usage**: <50MB RAM per monitored session, <5% CPU usage
- Memory profiling under various workloads
- CPU usage monitoring during active pattern detection
- Resource cleanup and garbage collection validation

### Qualitative Success Indicators

**User Experience Metrics:**
- Users report catching hallucination loops before they escalate
- Developers learn to recognize Claude failure modes independently  
- Reduction in "wasted time" complaints about Claude Code
- Pattern accuracy improves through user feedback

**Integration Success:**
- Seamless Claude Code integration without workflow disruption
- Users adopt slash commands for session control
- Warning acknowledgment workflow feels natural
- Installation process completed successfully by beta testers

### Validation Approach

**Internal Testing:**
1. Monitor real Gibraltar-Rails development sessions
2. Validate patterns against historical Claude Code conversations
3. Stress test with large JSONL files and extended sessions
4. Cross-platform compatibility verification

**Beta Testing:**
1. Recruit 5-10 experienced Claude Code users
2. Provide installation support and usage training
3. Collect feedback on pattern accuracy and user experience
4. Iterate on patterns and thresholds based on real usage

**Performance Monitoring:**
1. Resource usage tracking under various workloads
2. Pattern detection latency measurement
3. File system performance impact assessment
4. Claude Code integration overhead analysis

---

**Previous**: [User Experience](user-experience.md) | **Next**: [Deployment](deployment.md)