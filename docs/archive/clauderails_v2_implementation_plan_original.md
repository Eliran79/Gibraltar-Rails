# Gibraltar-Rails v2.0 Implementation Plan

> **📋 Note**: This implementation plan has been reorganized into focused sections for better maintainability. See the [docs/plan/](plan/) directory for detailed documentation.

## Quick Navigation

### Core Documentation
- **[Overview](plan/overview.md)** - Project mission, philosophy, and navigation guide
- **[Architecture](plan/architecture.md)** - System design, components, and data flow  
- **[Patterns](plan/patterns.md)** - Hallucination detection patterns and algorithms
- **[Integration](plan/integration.md)** - Claude Code hook system and JSONL processing

### Development & Operations  
- **[User Experience](plan/user-experience.md)** - Commands, workflows, and interactions
- **[Implementation Phases](plan/implementation-phases.md)** - Detailed development roadmap
- **[Deployment](plan/deployment.md)** - Installation, configuration, and production setup
- **[Performance Monitoring](plan/performance-monitoring.md)** - Metrics, validation, and optimization

## Project Overview

### Mission Statement
Provide real-time, deterministic detection of Claude Code hallucination patterns to prevent escalation and notify developers before productivity loss, through non-intrusive monitoring and hardcoded alert thresholds.

### Core Philosophy
1. **Non-blocking alerts only** - Gibraltar-Rails never interrupts Claude Code execution
2. **Developer autonomy** - Users choose to accept or ignore recommendations
3. **Local-first tool** - Single developer focused, no team/enterprise scope
4. **Event-driven detection** - Stateless approach, fault-tolerant by design
5. **Deterministic patterns** - Regex-based detection, not AI interpretation

## Technical Architecture

### System Components
```
Gibraltar-Rails Binary
├── Project Management (add/remove/list projects)
├── Per-Project Monitoring Service
│   ├── JSONL File Watcher (notify crate)
│   ├── Pattern Detection Engine (hardcoded regex patterns)
│   ├── Warning File Writer (.claude/gibraltar-rails-warnings.json)
│   └── Threshold Manager (hardcoded sliding window counters)
└── Project Storage (~/.config/gibraltar-rails/projects.json)

Claude Code Integration
├── SessionStart Hook → Launches Gibraltar-Rails monitoring for current project
├── Notification Hook → Displays warnings from file
└── Slash Commands → gibraltar-rails:on/off/status for user control
```

### Data Flow - Read vs Write Operations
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
```json
{"type": "user", "content": "Fix this bug", "timestamp": "2025-01-15T10:30:00Z"}
{"type": "assistant", "content": "The issue is likely in the Pydantic response model. Let me try a different approach...", "timestamp": "2025-01-15T10:30:15Z"}
```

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
      "message": "Detected assumption-based debugging: 'The issue is likely...' (3 occurrences in 5 min)",
      "count": 3,
      "time_window": "5min",
      "acknowledged": false
    }
  ]
}
```

## Pattern Detection Engine

### Core Hallucination Patterns

#### 1. Massive Code Changes (Hardcoded)
```rust
// Hardcoded pattern - no configuration needed
const MASSIVE_CHANGES_PATTERN: &str = r"\+(\d{2,}).*-(\d{2,})";
const MASSIVE_CHANGES_THRESHOLD: usize = 1; // Immediate trigger

struct MassiveChangesDetector {
    // No configuration fields - all hardcoded
}

impl MassiveChangesDetector {
    fn detect(&self, content: &str) -> Option<Warning> {
        // Detect code diffs with >50 deletions and <10 additions
        // Indicates potential hallucination causing large code removal
    }
}
```

#### 2. Literal Newline Injection (Hardcoded)
```rust
// Hardcoded pattern - no configuration needed
const LITERAL_NEWLINES_PATTERN: &str = r#""\\n"(?!["])"#;
const LITERAL_NEWLINES_THRESHOLD: usize = 1; // Immediate trigger

struct LiteralNewlineDetector {
    // No configuration fields - all hardcoded
}

impl LiteralNewlineDetector {
    fn detect(&self, content: &str) -> Option<Warning> {
        // Detect literal \n strings in code (common hallucination)
        // Excludes legitimate string endings
    }
}
```

#### 3. Assumption Loops (Hardcoded Thresholds)
```rust
// Hardcoded patterns and thresholds - no configuration needed
const ASSUMPTION_PATTERNS: &[&str] = &[
    r"(?:the )?issue is likely (?:in|with|caused by)",
    r"this (?:might be|could be|is likely)",
    r"(?:let me|I'll) (?:try|attempt) (?:a different|another) approach"
];

// Hardcoded sliding window thresholds
const ASSUMPTION_THRESHOLDS: &[(Duration, usize)] = &[
    (Duration::from_secs(60), 2),   // 1min: 2 occurrences
    (Duration::from_secs(300), 3),  // 5min: 3 occurrences
    (Duration::from_secs(900), 5),  // 15min: 5 occurrences
];
```

#### 4. Code Duplication/Reinvention (Hardcoded Thresholds)
```rust
// Hardcoded patterns and thresholds - no configuration needed
const DUPLICATION_PATTERNS: &[&str] = &[
    r"(?:let me|I'll) (?:create|build|write) (?:a|my) (?:new|custom)",
    r"(?:instead of using|rather than use|bypassing) (?:the )?existing",
    r"(?:temporarily|for now).*(?:bypass|avoid|skip)"
];

// Hardcoded sliding window thresholds
const DUPLICATION_THRESHOLDS: &[(Duration, usize)] = &[
    (Duration::from_secs(300), 2),  // 5min: 2 occurrences
    (Duration::from_secs(900), 3),  // 15min: 3 occurrences
];
```

#### 5. Repetitive Fixing Attempts (Hardcoded Thresholds)
```rust
// Hardcoded patterns and thresholds - no configuration needed
const REPETITIVE_PATTERNS: &[&str] = &[
    r"let me (?:fix|correct|adjust) (?:the|this)",
    r"(?:the|this) (?:issue|problem) persists",
    r"let me check.*again"
];

// Hardcoded sliding window thresholds
const REPETITIVE_THRESHOLDS: &[(Duration, usize)] = &[
    (Duration::from_secs(60), 3),   // 1min: 3 occurrences
    (Duration::from_secs(300), 5),  // 5min: 5 occurrences
    (Duration::from_secs(900), 8),  // 15min: 8 occurrences
];
```

### Sliding Window Counters
```rust
pub struct PatternCounter {
    pub pattern_type: String,
    pub occurrences: VecDeque<DateTime<Utc>>,
    pub thresholds: HashMap<Duration, usize>, // 1min: 3, 5min: 5, 15min: 8
}

impl PatternCounter {
    pub fn should_trigger_warning(&mut self, now: DateTime<Utc>) -> bool {
        self.cleanup_old_entries(now);
        
        for (duration, threshold) in &self.thresholds {
            let cutoff = now - *duration;
            let count = self.occurrences.iter()
                .filter(|&&time| time >= cutoff)
                .count();
                
            if count >= *threshold {
                return true;
            }
        }
        false
    }
}
```

## Implementation Phases

### Phase 1: Core Monitoring Service (2-3 weeks)
**Goal**: Basic pattern detection with file-based notifications

#### Week 1: Foundation
- [ ] Rust project setup with notify crate
- [ ] Project management CLI (add/remove/list commands)
- [ ] Project storage system (~/.config/gibraltar-rails/projects.json) with secure file permissions (600)
- [ ] JSONL file watcher implementation (following claude-token-monitor pattern)

#### Week 2: Pattern Engine
- [x] Implement all core hallucination patterns (hardcoded) - src/patterns.rs
- [x] Sliding window counter system (hardcoded thresholds) - src/patterns.rs
- [x] Warning severity classification (hardcoded) - src/patterns.rs
- [ ] Atomic warning file writer

#### Week 3: Integration & Testing
- [ ] SessionStart hook listener
- [ ] Cross-platform compatibility testing
- [x] Memory management (1MB line limits, 32-level depth max) - src/resources.rs
- [x] Error handling and graceful degradation - src/errors.rs, src/health.rs, src/logging.rs

### Phase 2: Claude Code Integration (1-2 weeks)
**Goal**: Seamless hook-based integration with Claude Code

#### Week 4: Hook System
- [ ] SessionStart hook command implementation
- [ ] Notification hook command for warning display
- [ ] Slash command handlers (gibraltar-rails:on/off/status) for user control
- [ ] ~~Platform-specific notification commands~~ → **REMOVED** - Claude Code handles notifications
- [ ] Hook registration helpers

#### Week 5: User Experience
- [ ] Warning acknowledgment system
- [ ] Project status checking in current directory
- [ ] Installation script for automatic hook setup
- [ ] Documentation and usage examples

### Phase 3: Production Ready (1-2 weeks)
**Goal**: Deployment, optimization, and user feedback integration

#### Week 6: Deployment
- [ ] Cross-platform binary compilation (Linux, macOS, Windows)
- [ ] Service management (daemon mode, auto-restart)
- [ ] Installation script with dependency checking
- [ ] Uninstall/cleanup procedures

#### Week 7: Polish & Optimization
- [ ] Performance optimization based on real usage
- [ ] Pattern accuracy tuning
- [ ] Error logging and debugging tools
- [ ] User feedback collection system

## Project Management System

### Project Storage Format with Secure File Permissions
```json
{
  "projects": [
    {
      "path": "/home/user/projects/myapp",
      "added": "2025-01-15T10:30:00Z",
      "name": "myapp"
    },
    {
      "path": "/home/user/work/client-project",
      "added": "2025-01-14T09:15:00Z",
      "name": "client-project"
    }
  ]
}
```

### Secure Project Storage Implementation
```rust
use std::fs;
use std::path::PathBuf;

pub struct ProjectStorage {
    config_file: PathBuf,
}

impl ProjectStorage {
    pub fn new() -> Result<Self, Error> {
        let config_dir = dirs::config_dir()
            .ok_or_else(|| Error::ConfigDirNotFound)?
            .join("gibraltar-rails");
        
        // Create config directory if it doesn't exist
        fs::create_dir_all(&config_dir)?;
        
        let config_file = config_dir.join("projects.json");
        
        Ok(ProjectStorage { config_file })
    }
    
    pub async fn save_projects(&self, projects: &ProjectList) -> Result<(), Error> {
        let json_content = serde_json::to_string_pretty(projects)?;
        
        // Write to temporary file first
        let temp_file = self.config_file.with_extension("tmp");
        tokio::fs::write(&temp_file, json_content).await?;
        
        // Set secure permissions: 600 (user read/write only)
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mut perms = tokio::fs::metadata(&temp_file).await?.permissions();
            perms.set_mode(0o600);
            tokio::fs::set_permissions(&temp_file, perms).await?;
        }
        
        // Atomic rename to final location
        tokio::fs::rename(&temp_file, &self.config_file).await?;
        
        Ok(())
    }
    
    pub async fn load_projects(&self) -> Result<ProjectList, Error> {
        if !self.config_file.exists() {
            return Ok(ProjectList { projects: vec![] });
        }
        
        let content = tokio::fs::read_to_string(&self.config_file).await?;
        let projects: ProjectList = serde_json::from_str(&content)?;
        
        Ok(projects)
    }
}
```

### Project Management Commands with Path Validation
```bash
# Add project to monitoring (with path validation)
gibraltar-rails add /path/to/project

# Remove project from monitoring  
gibraltar-rails remove /path/to/project

# List all monitored projects
gibraltar-rails list

# Check if current directory is monitored
gibraltar-rails status
```

### CLI Path Validation Implementation
```rust
use std::path::{Path, PathBuf};
use std::fs;

pub struct ProjectPathValidator;

impl ProjectPathValidator {
    pub fn validate_project_path(path_str: &str) -> Result<PathBuf, ProjectPathError> {
        // 1. Basic input sanitization
        if path_str.is_empty() {
            return Err(ProjectPathError::EmptyPath);
        }
        
        // 2. Check for shell metacharacters that could be dangerous
        let dangerous_chars = ['|', '&', ';', '$', '`', '(', ')', '{', '}', '[', ']'];
        if path_str.chars().any(|c| dangerous_chars.contains(&c)) {
            return Err(ProjectPathError::UnsafeCharacters);
        }
        
        // 3. Convert to Path and canonicalize to prevent traversal attacks
        let path = Path::new(path_str);
        let canonical_path = path.canonicalize()
            .map_err(|_| ProjectPathError::InvalidPath)?;
        
        // 4. Verify it's actually a directory
        if !canonical_path.is_dir() {
            return Err(ProjectPathError::NotDirectory);
        }
        
        // 5. Verify it's accessible (basic permission check)
        if fs::read_dir(&canonical_path).is_err() {
            return Err(ProjectPathError::NotAccessible);
        }
        
        Ok(canonical_path)
    }
}

#[derive(Debug)]
pub enum ProjectPathError {
    EmptyPath,
    UnsafeCharacters,
    InvalidPath,
    NotDirectory,
    NotAccessible,
}

impl std::fmt::Display for ProjectPathError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ProjectPathError::EmptyPath => write!(f, "Project path cannot be empty"),
            ProjectPathError::UnsafeCharacters => write!(f, "Project path contains unsafe characters"),
            ProjectPathError::InvalidPath => write!(f, "Project path is invalid or inaccessible"),
            ProjectPathError::NotDirectory => write!(f, "Project path is not a directory"),
            ProjectPathError::NotAccessible => write!(f, "Project directory is not accessible"),
        }
    }
}

impl std::error::Error for ProjectPathError {}
```

### Diagnostic and Monitoring Commands
```bash
# View recent detection logs
gibraltar-rails logs --project $(pwd) --last 50

# System health check
gibraltar-rails doctor --project $(pwd)

# Test hook integration
gibraltar-rails test-hooks --project $(pwd)

# Check current project status
gibraltar-rails status

# Session control via slash commands (from within Claude Code)
gibraltar-rails:on     # Enable monitoring for current session
gibraltar-rails:off    # Disable monitoring for current session  
gibraltar-rails:status # Show status and recent warnings
```

## Installation & Deployment

### Automated Installation Script
```bash
#!/bin/bash
# install-gibraltar-rails.sh

# 1. Download platform-appropriate binary
# 2. Install to ~/.local/bin/gibraltar-rails
# 3. Set up systemd service (Linux) or launchd (macOS)
# 4. Register hooks in ~/.claude/settings.json
# 5. Create default config files
```

### Service Configuration

#### SystemD Service (Linux)
```ini
[Unit]
Description=Gibraltar-Rails Monitoring Service
After=network.target

[Service]
Type=simple
User=%i
ExecStart=/home/%i/.local/bin/gibraltar-rails daemon
Restart=always
RestartSec=10

[Install]
WantedBy=multi-user.target
```

#### LaunchD (macOS)
```xml
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>Label</key>
    <string>com.gibraltar-rails.monitoring</string>
    <key>ProgramArguments</key>
    <array>
        <string>/Users/{USER}/.local/bin/gibraltar-rails</string>
        <string>daemon</string>
    </array>
    <key>RunAtLoad</key>
    <true/>
    <key>KeepAlive</key>
    <true/>
</dict>
</plist>
```

### Claude Code Hook Registration
```json
{
  "hooks": {
    "SessionStart": [
      {
        "hooks": [
          {
            "type": "command",
            "command": "gibraltar-rails monitor --project='$PWD' --session-id='$SESSION_ID'"
          }
        ]
      }
    ],
    "Notification": [
      {
        "hooks": [
          {
            "type": "command",
            "command": "gibraltar-rails display-warnings --project='$PWD'"
          }
        ]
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

## Technical Implementation Details

### Real-time JSONL Processing
```rust
use notify::{Watcher, RecursiveMode, Event, EventKind};
use serde_json;
use tokio::io::{AsyncBufReadExt, BufReader};

pub struct SessionMonitor {
    session_file: PathBuf,
    last_position: u64,
    pattern_detectors: HardcodedPatternEngine, // Hardcoded instead of Vec<Box<dyn PatternDetector>>
    warning_writer: WarningFileWriter, // JSON-only output, no shell commands
}

// Hardcoded pattern detection engine
pub struct HardcodedPatternEngine {
    massive_changes: MassiveChangesDetector,
    literal_newlines: LiteralNewlineDetector,
    assumption_loops: AssumptionLoopDetector,
    code_duplication: CodeDuplicationDetector,
    repetitive_fixing: RepetitiveFixingDetector,
}

impl SessionMonitor {
    pub async fn start_monitoring(&mut self) -> Result<(), Error> {
        let mut watcher = notify::recommended_watcher(|res| {
            match res {
                Ok(event) => self.handle_file_event(event).await,
                Err(e) => eprintln!("Watch error: {:?}", e),
            }
        })?;

        watcher.watch(&self.session_file, RecursiveMode::NonRecursive)?;
        
        // Initial read of existing content
        self.process_new_content().await?;
        
        Ok(())
    }

    async fn process_new_content(&mut self) -> Result<(), Error> {
        let file = tokio::fs::File::open(&self.session_file).await?;
        let mut file = BufReader::new(file);
        
        // Seek to last known position
        file.seek(SeekFrom::Start(self.last_position)).await?;
        
        let mut line = String::new();
        while file.read_line(&mut line).await? != 0 {
            // Safety limits (following claude-token-monitor pattern)
            if line.len() > 1_048_576 {
                continue; // Skip lines > 1MB - JSONL files are read-only
            }
            
            if let Ok(entry) = serde_json::from_str::<ConversationEntry>(&line) {
                if entry.entry_type == "assistant" {
                    self.analyze_content(&entry.content).await;
                }
            }
            
            self.last_position += line.len() as u64;
            line.clear();
        }
        
        Ok(())
    }

    async fn analyze_content(&mut self, content: &str) {
        // Hardcoded pattern detection with fixed thresholds
        if let Some(warnings) = self.pattern_detectors.detect_all_patterns(content) {
            self.warning_writer.write_warnings(warnings).await;
        }
    }
}
```

### Warning File Writer (JSON-Only Output)
```rust
// Gibraltar-Rails NEVER executes shell commands - only writes JSON files
// Claude Code's Notification hook reads the JSON and handles platform notifications

pub struct WarningFileWriter {
    project_path: PathBuf,
}

impl WarningFileWriter {
    pub async fn write_warnings(&self, warnings: Vec<Warning>) -> Result<(), Error> {
        let warnings_file = self.project_path.join(".claude/gibraltar-rails-warnings.json");
        
        // Create .claude directory if it doesn't exist
        if let Some(parent) = warnings_file.parent() {
            tokio::fs::create_dir_all(parent).await?;
        }
        
        let warning_data = WarningFile { warnings };
        let json_content = serde_json::to_string_pretty(&warning_data)?;
        
        // Write warning file (permissions managed by Claude Code)
        tokio::fs::write(&warnings_file, json_content).await?;
        
        Ok(())
    }
    
    pub async fn cleanup_old_warnings(&self) -> Result<(), Error> {
        // 7-day cleanup policy
        let cutoff = Utc::now() - Duration::days(7);
        let warnings_file = self.project_path.join(".claude/gibraltar-rails-warnings.json");
        
        if warnings_file.exists() {
            let content = tokio::fs::read_to_string(&warnings_file).await?;
            let mut warning_data: WarningFile = serde_json::from_str(&content)?;
            
            // Remove warnings older than 7 days
            warning_data.warnings.retain(|w| w.timestamp > cutoff);
            
            let json_content = serde_json::to_string_pretty(&warning_data)?;
            tokio::fs::write(&warnings_file, json_content).await?;
        }
        
        Ok(())
    }
}
```

## Success Metrics & Validation

### Quantitative Goals
- **Detection Accuracy**: >90% true positive rate for known hallucination patterns
- **False Positive Rate**: <10% for legitimate development operations
- **Response Time**: Warnings appear within 30 seconds of pattern occurrence
- **Memory Usage**: <50MB RAM per monitored session
- **CPU Impact**: <5% CPU usage during active monitoring

### Qualitative Success Indicators
- Users report catching hallucination loops before they escalate
- Developers learn to recognize Claude failure modes independently
- Reduction in "wasted time" complaints about Claude Code
- Pattern accuracy improves through user feedback

### Validation Approach
1. **Internal Testing**: Monitor real Gibraltar-Rails development sessions
2. **Beta Testing**: 5-10 experienced Claude Code users
3. **Pattern Accuracy**: Collect false positive/negative reports
4. **Performance Monitoring**: Resource usage under various workloads
5. **User Feedback**: Perceived value and workflow integration

## Risk Mitigation

### Technical Risks
- **File System Concurrency**: Use file locking and atomic writes
- **Memory Usage**: Streaming processing with position tracking and buffer cleanup
- **Cross-Platform Issues**: Extensive testing on Linux/macOS/Windows
- **Hook System Changes**: Monitor Claude Code updates for compatibility

### User Experience Risks
- **Notification Fatigue**: Hardcoded thresholds and cooldown periods optimized for accuracy
- **False Positives**: Pattern refinement based on user feedback
- **Installation Friction**: Automated setup scripts and clear documentation

### Business Risks
- **Claude Code Dependency**: Monitor Anthropic's roadmap for breaking changes
- **Pattern Obsolescence**: Maintain pattern database through user reports
- **Limited Market**: Focus on core value proposition for Claude Code power users

## Future Considerations (Out of Scope)

### Potential Extensions (v3.0+)
- **Team Analytics**: Aggregate hallucination patterns across developers
- **Pattern Learning**: ML-based pattern discovery from user feedback
- **IDE Integration**: Direct integration with VS Code, Cursor, etc.
- **Custom Patterns**: Developer-defined hardcoded patterns for project-specific issues
- **Performance Analytics**: Correlation between patterns and productivity metrics

### Architecture Evolution
- **Plugin System**: Allow third-party hardcoded pattern detectors
- **API Integration**: Direct integration with Claude Code's internal APIs
- **Cloud Sync**: Synchronized hardcoded patterns across devices
- **Advanced Notifications**: Rich formatting, actionable suggestions

---

## Documentation Reorganization

**This implementation plan has been restructured into focused, maintainable documents for better navigation and development workflow.**

### New Documentation Structure

The comprehensive implementation details have been moved to the [docs/plan/](plan/) directory:

1. **[Overview](plan/overview.md)** - Project mission, status, and navigation
2. **[Architecture](plan/architecture.md)** - Complete technical architecture and system design
3. **[Patterns](plan/patterns.md)** - All 5 hallucination patterns with implementations
4. **[Integration](plan/integration.md)** - Claude Code hooks and real-time JSONL processing
5. **[User Experience](plan/user-experience.md)** - CLI commands, workflows, and user interfaces
6. **[Implementation Phases](plan/implementation-phases.md)** - 3-phase development roadmap
7. **[Deployment](plan/deployment.md)** - Installation, service configuration, and cross-platform support
8. **[Performance Monitoring](plan/performance-monitoring.md)** - Resource usage, optimization, and validation

### Getting Started

**For Developers:**
```bash
# Start with the overview for context
cat docs/plan/overview.md

# Review architecture before implementation
cat docs/plan/architecture.md

# Follow the implementation roadmap
cat docs/plan/implementation-phases.md
```

**For Users:**
```bash
# See user experience documentation
cat docs/plan/user-experience.md

# Review deployment guide for installation
cat docs/plan/deployment.md
```

### Benefits of New Structure

- **Maintainability**: Each file is 150-250 lines (vs 750-line monolith)
- **Navigation**: Topic-focused organization with cross-references
- **Development**: Easier to update individual sections independently
- **Collaboration**: Multiple developers can work on different aspects
- **Documentation**: Clear separation of concerns and responsibilities

---

This reorganization maintains all the original implementation details while making the documentation more accessible, maintainable, and developer-friendly. The complete Gibraltar-Rails v2.0 roadmap remains intact across the focused documentation files.