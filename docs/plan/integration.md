# Gibraltar-Rails v2.0 - Claude Code Integration

## Navigation
- **Previous**: [Patterns](patterns.md)
- **Current**: Integration
- **Next**: [User Experience](user-experience.md)
- **Related**: [Architecture](architecture.md) | [Deployment](deployment.md)

---

## Integration Strategy

Gibraltar-Rails integrates with Claude Code through its hook system, providing seamless, non-intrusive monitoring without requiring Claude Code modifications. The integration focuses on:

- **Zero-friction activation**: Monitoring starts automatically when Claude Code begins sessions
- **File-based communication**: No direct process communication required
- **Graceful degradation**: Claude Code continues working even if Gibraltar-Rails fails
- **User control**: Developers can enable/disable monitoring as needed

## Hook System Architecture

### SessionStart Hook

**Purpose**: Automatically launch Gibraltar-Rails monitoring when Claude Code starts a new session in a monitored project.

**Hook Configuration:**
```json
{
  "hooks": {
    "SessionStart": [
      {
        "type": "command",
        "command": "gibraltar-rails monitor --project='$PWD' --session-id='$SESSION_ID'"
      }
    ]
  }
}
```

**Implementation Details:**
```rust
pub struct SessionStartHandler {
    project_storage: ProjectStorage,
    active_monitors: HashMap<String, MonitorHandle>,
}

impl SessionStartHandler {
    pub async fn handle_session_start(&mut self, project_path: &str, session_id: &str) -> Result<(), Error> {
        // 1. Check if project is monitored
        let projects = self.project_storage.load_projects().await?;
        if !projects.contains_project(project_path) {
            return Ok(()); // Not monitored, silently continue
        }
        
        // 2. Start monitoring service for this session
        let monitor = SessionMonitor::new(project_path, session_id)?;
        let handle = monitor.start_monitoring().await?;
        
        // 3. Track active monitor
        self.active_monitors.insert(session_id.to_string(), handle);
        
        Ok(())
    }
}
```

### Notification Hook

**Purpose**: Display Gibraltar-Rails warnings to users through Claude Code's notification system.

**Hook Configuration:**
```json
{
  "hooks": {
    "Notification": [
      {
        "type": "command",
        "command": "gibraltar-rails display-warnings --project='$PWD'"
      }
    ]
  }
}
```

**Warning Display Logic:**
```rust
pub struct NotificationHandler {
    project_path: PathBuf,
}

impl NotificationHandler {
    pub async fn display_warnings(&self) -> Result<String, Error> {
        let warnings_file = self.project_path.join(".claude/gibraltar-rails-warnings.json");
        
        if !warnings_file.exists() {
            return Ok(String::new()); // No warnings to display
        }
        
        let content = tokio::fs::read_to_string(&warnings_file).await?;
        let warning_data: WarningFile = serde_json::from_str(&content)?;
        
        // Filter unacknowledged warnings
        let active_warnings: Vec<_> = warning_data.warnings
            .iter()
            .filter(|w| !w.acknowledged)
            .collect();
            
        if active_warnings.is_empty() {
            return Ok(String::new());
        }
        
        // Format warnings for display
        let mut output = String::from("🚨 Gibraltar-Rails Warnings:\n\n");
        for warning in active_warnings {
            output.push_str(&format!(
                "• [{}] {}\n  Pattern: {} ({})\n  Time: {}\n\n",
                warning.severity,
                warning.message,
                warning.pattern_type,
                warning.count,
                warning.timestamp.format("%H:%M:%S")
            ));
        }
        
        Ok(output)
    }
}
```

### Slash Commands

**Purpose**: Provide user control over monitoring from within Claude Code sessions.

**Command Definitions:**
```json
{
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

## Real-time JSONL Processing

### File Watcher Implementation

Gibraltar-Rails monitors Claude Code's JSONL session files in real-time using the `notify` crate for cross-platform file system events:

```rust
use notify::{Watcher, RecursiveMode, Event, EventKind};
use tokio::io::{AsyncBufReadExt, BufReader};

pub struct SessionMonitor {
    session_file: PathBuf,
    last_position: u64,
    pattern_detectors: HardcodedPatternEngine,
    warning_writer: WarningFileWriter,
    pattern_counters: HashMap<String, PatternCounter>,
}

impl SessionMonitor {
    pub async fn start_monitoring(&mut self) -> Result<MonitorHandle, Error> {
        let (tx, mut rx) = tokio::sync::mpsc::channel(100);
        
        // Set up file watcher
        let mut watcher = notify::recommended_watcher(move |res| {
            match res {
                Ok(event) => {
                    if let Err(e) = tx.blocking_send(event) {
                        eprintln!("Failed to send file event: {:?}", e);
                    }
                }
                Err(e) => eprintln!("Watch error: {:?}", e),
            }
        })?;

        watcher.watch(&self.session_file, RecursiveMode::NonRecursive)?;
        
        // Process initial content
        self.process_new_content().await?;
        
        // Start event processing loop
        let handle = tokio::spawn(async move {
            while let Some(event) = rx.recv().await {
                if matches!(event.kind, EventKind::Modify(_)) {
                    if let Err(e) = self.process_new_content().await {
                        eprintln!("Error processing file changes: {:?}", e);
                    }
                }
            }
        });
        
        Ok(MonitorHandle { handle, _watcher: watcher })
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
                continue; // Skip lines > 1MB
            }
            
            if let Ok(entry) = serde_json::from_str::<ConversationEntry>(&line) {
                if entry.entry_type == "assistant" {
                    self.analyze_content(&entry.content, entry.timestamp).await;
                }
            }
            
            self.last_position += line.len() as u64;
            line.clear();
        }
        
        Ok(())
    }

    async fn analyze_content(&mut self, content: &str, timestamp: DateTime<Utc>) {
        // Apply all pattern detectors
        let detections = self.pattern_detectors.detect_all_patterns(content);
        
        for detection in detections {
            // Update pattern counters
            let counter = self.pattern_counters
                .entry(detection.pattern_type.clone())
                .or_insert_with(|| PatternCounter::new(&detection.pattern_type));
                
            counter.add_occurrence(timestamp);
            
            // Check if warning should be triggered
            if counter.should_trigger_warning(timestamp) {
                let warning = Warning {
                    id: generate_warning_id(),
                    timestamp,
                    session_id: self.session_id.clone(),
                    pattern_type: detection.pattern_type,
                    severity: detection.severity,
                    message: detection.message,
                    count: counter.recent_count(timestamp),
                    time_window: counter.active_window_description(),
                    acknowledged: false,
                };
                
                if let Err(e) = self.warning_writer.write_warning(warning).await {
                    eprintln!("Failed to write warning: {:?}", e);
                }
            }
        }
    }
}
```

### Conversation Entry Format

**Claude Code JSONL Structure:**
```json
{"type": "user", "content": "Fix the authentication bug", "timestamp": "2025-01-15T10:30:00Z"}
{"type": "assistant", "content": "The issue is likely in the token validation. Let me examine the code...", "timestamp": "2025-01-15T10:30:15Z"}
{"type": "assistant", "content": "Actually, let me try a different approach. The problem might be in the middleware...", "timestamp": "2025-01-15T10:31:00Z"}
```

**Processing Logic:**
- Only analyze `"type": "assistant"` entries (Claude's responses)
- Apply pattern detection to content field
- Use timestamp for sliding window calculations
- Track session_id for warning correlation

## File-Based Communication

### Warning File Management

Gibraltar-Rails communicates warnings to Claude Code through JSON files, avoiding direct process communication:

```rust
pub struct WarningFileWriter {
    project_path: PathBuf,
    warnings_file: PathBuf,
}

impl WarningFileWriter {
    pub async fn write_warning(&self, warning: Warning) -> Result<(), Error> {
        // Atomic write operation
        let temp_file = self.warnings_file.with_extension("tmp");
        
        // Load existing warnings
        let mut warning_data = if self.warnings_file.exists() {
            let content = tokio::fs::read_to_string(&self.warnings_file).await?;
            serde_json::from_str::<WarningFile>(&content)?
        } else {
            WarningFile { warnings: Vec::new() }
        };
        
        // Add new warning
        warning_data.warnings.push(warning);
        
        // Remove old warnings (7-day cleanup)
        let cutoff = Utc::now() - Duration::days(7);
        warning_data.warnings.retain(|w| w.timestamp > cutoff);
        
        // Write to temp file first
        let json_content = serde_json::to_string_pretty(&warning_data)?;
        tokio::fs::write(&temp_file, json_content).await?;
        
        // Atomic rename
        tokio::fs::rename(&temp_file, &self.warnings_file).await?;
        
        Ok(())
    }
    
    pub async fn acknowledge_warning(&self, warning_id: &str) -> Result<(), Error> {
        if !self.warnings_file.exists() {
            return Ok(());
        }
        
        let content = tokio::fs::read_to_string(&self.warnings_file).await?;
        let mut warning_data: WarningFile = serde_json::from_str(&content)?;
        
        // Mark warning as acknowledged
        for warning in &mut warning_data.warnings {
            if warning.id == warning_id {
                warning.acknowledged = true;
                break;
            }
        }
        
        // Write updated warnings
        let json_content = serde_json::to_string_pretty(&warning_data)?;
        tokio::fs::write(&self.warnings_file, json_content).await?;
        
        Ok(())
    }
}
```

## Integration Testing & Validation

### Hook Compatibility Testing

**Test Scenarios:**
```bash
# 1. SessionStart hook activation
claude-code start-session --project /test/project
# Verify: Gibraltar-Rails monitoring process starts
# Verify: No interference with Claude Code operation

# 2. Notification hook display
echo '{"warnings": [...]}' > /test/project/.claude/gibraltar-rails-warnings.json
claude-code trigger-notification
# Verify: Warnings displayed in Claude Code interface
# Verify: User can acknowledge warnings

# 3. Slash command functionality
# In Claude Code session:
gibraltar-rails:status
# Verify: Current monitoring status displayed
gibraltar-rails:off
# Verify: Monitoring disabled for session
gibraltar-rails:on
# Verify: Monitoring re-enabled
```

### Integration Failure Handling

**Graceful Degradation:**
```rust
impl SessionStartHandler {
    pub async fn handle_session_start_safe(&mut self, project_path: &str, session_id: &str) {
        match self.handle_session_start(project_path, session_id).await {
            Ok(()) => {
                println!("Gibraltar-Rails monitoring started for session {}", session_id);
            }
            Err(e) => {
                // Log error but don't fail Claude Code session
                eprintln!("Gibraltar-Rails failed to start monitoring: {:?}", e);
                eprintln!("Claude Code will continue without Gibraltar-Rails monitoring");
            }
        }
    }
}
```

**Error Recovery:**
- Monitor process crashes: Automatic restart on next Claude Code session
- File permission issues: Fallback to read-only mode
- JSONL corruption: Skip corrupted entries and continue monitoring
- Warning file write failures: Log errors but continue pattern detection

### Migration & Compatibility

**Claude Code Updates:**
- Monitor Anthropic announcements for hook system changes
- Maintain compatibility matrix for Claude Code versions
- Implement feature detection for hook capabilities
- Graceful fallback for unsupported hook features

**Hook System Evolution:**
```rust
pub struct HookCompatibility {
    claude_version: String,
    supported_hooks: HashSet<String>,
}

impl HookCompatibility {
    pub fn detect_features() -> Self {
        // Detect available Claude Code features
        let claude_version = detect_claude_version();
        let supported_hooks = detect_available_hooks();
        
        HookCompatibility {
            claude_version,
            supported_hooks,
        }
    }
    
    pub fn supports_notification_hooks(&self) -> bool {
        self.supported_hooks.contains("Notification")
    }
}
```

---

**Previous**: [Patterns](patterns.md) | **Next**: [User Experience](user-experience.md)