# Gibraltar-Rails CLI Design Summary

## Overview

This document provides a comprehensive technical summary of the Gibraltar-Rails CLI command hierarchy and argument parsing implementation, designed for a Rust-based monitoring service that detects Claude Code hallucination patterns in real-time.

## Architecture Highlights

### Modern Rust Design Patterns

- **Type-Safe CLI Parsing**: Uses clap v4 derive macros for compile-time validated argument parsing
- **Comprehensive Error Handling**: Custom error types with user-friendly messages and exit codes
- **Modular Command Structure**: Each command implemented as separate module with common utilities
- **Configuration Management**: JSON-based configuration with validation and interactive editing
- **Cross-Platform Support**: Consistent behavior across Linux, macOS, and Windows

### Key Technical Features

1. **Command Hierarchy**: Hierarchical command structure with subcommands for complex operations
2. **Global Options**: Consistent global flags (verbose, quiet, config path, output format)
3. **Environment Integration**: Environment variables for automation and CI/CD
4. **Shell Completions**: Generated completions for all major shells
5. **Hook Integration**: Seamless integration with Claude Code's extension system

## Command Structure

### Primary Commands

```
gibraltar-rails
├── start          # Start monitoring service
├── stop           # Stop monitoring service  
├── status         # Show service status
├── config         # Configuration management (6 subcommands)
├── watch          # Real-time warning display
├── test-patterns  # Pattern testing and validation
├── hook           # Claude Code integration (4 subcommands)
├── completion     # Shell completion generation
└── init           # Project initialization
```

### Command Implementation Status

| Command | Implementation | Features |
|---------|---------------|----------|
| `start` | ✅ Complete | Daemon mode, session targeting, notifications |
| `stop` | ✅ Complete | Graceful/force shutdown, session-specific |
| `status` | ✅ Complete | Detailed info, watch mode, multiple formats |
| `config` | ✅ Complete | Show/set/get/reset/validate/edit |
| `watch` | ✅ Structured | Real-time following, filtering, formatting |
| `test-patterns` | ✅ Structured | Sample generation, pattern testing |
| `hook` | ✅ Structured | Install/remove/status/test hook integration |
| `completion` | ✅ Complete | All major shell support |
| `init` | ✅ Complete | Interactive setup, templates, force mode |

## Technical Implementation

### Argument Parsing (clap v4)

```rust
#[derive(Parser, Debug)]
#[command(
    name = "gibraltar-rails",
    version,
    about = "Real-time hallucination pattern detection for Claude Code",
    arg_required_else_help = true
)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Commands,

    // Global options with validation
    #[arg(short, long, global = true)]
    pub verbose: bool,
    
    #[arg(short, long, global = true, conflicts_with = "verbose")]
    pub quiet: bool,
    
    #[arg(short, long, global = true, value_name = "PATH")]
    pub config: Option<PathBuf>,
    
    #[arg(long, global = true, value_enum, default_value = "human")]
    pub format: OutputFormat,
}
```

### Error Handling System

#### CLI-Specific Errors

```rust
#[derive(Debug, Error)]
pub enum CliError {
    #[error("Invalid argument '{arg}': {reason}")]
    InvalidArgument { arg: String, reason: String },
    
    #[error("Configuration validation failed: {message}")]
    ConfigValidation { message: String },
    
    #[error("Service management failed: {operation} - {reason}")]
    ServiceManagement { operation: String, reason: String },
    
    // ... additional error types
}
```

#### Exit Code Mapping

| Exit Code | Error Type | Use Case |
|-----------|------------|----------|
| 0 | Success | Command completed |
| 2 | Invalid Argument | CLI validation failed |
| 3 | Invalid Project Path | Path issues |
| 5 | Config Validation | Configuration errors |
| 6 | Command Execution | General command failure |
| 9 | Service Management | Service control failure |

### Configuration System

#### JSON Schema

```json
{
  "patterns": {
    "massive_changes": {
      "enabled": true,
      "threshold": 50,
      "severity": "high"
    },
    "literal_newlines": { "enabled": true, "severity": "medium" },
    "assumption_loops": { "enabled": true, "count_threshold": 3 },
    "code_duplication": { "enabled": true },
    "repetitive_fixing": { "enabled": false }
  },
  "monitoring": {
    "interval": 2,
    "enable_notifications": false,
    "max_memory_mb": 100
  },
  "logging": { "level": "info" },
  "notifications": {
    "desktop_notifications": false,
    "warning_aggregation": true,
    "sound_enabled": false
  }
}
```

#### Configuration Management

- **Dot notation access**: `gibraltar-rails config set patterns.massive_changes.enabled true`
- **Validation**: Automatic validation with fix suggestions
- **Templates**: Standard, minimal, comprehensive, and custom templates
- **Interactive editing**: Direct editor integration
- **Environment overrides**: Full environment variable support

### Service Management

#### Process Control

```rust
// Daemon mode with PID file management
pub async fn start_daemon(claude_dir: &PathBuf, config: &ServiceConfig) -> Result<(), CliError> {
    let pid_file = claude_dir.join("gibraltar-rails.pid");
    let child = Command::new(current_exe)
        .args(&["_internal_daemon", &config_file])
        .spawn()?;
    
    tokio::fs::write(&pid_file, child.id().to_string()).await?;
    Ok(())
}

// Status checking with process validation
pub async fn check_service_status(project_path: &PathBuf) -> Result<ServiceStatus, CliError> {
    let pid_file = project_path.join(".claude").join("gibraltar-rails.pid");
    if !pid_file.exists() { return Ok(ServiceStatus::Stopped); }
    
    let pid: u32 = tokio::fs::read_to_string(&pid_file).await?.trim().parse()?;
    if is_process_running(pid) {
        Ok(ServiceStatus::Running { pid })
    } else {
        Ok(ServiceStatus::Stopped)
    }
}
```

### Output Formatting

#### Multi-Format Support

```rust
#[derive(ValueEnum, Clone, Debug)]
pub enum OutputFormat {
    Human,    // Human-readable with colors
    Json,     // Structured JSON
    Yaml,     // YAML format
    Table,    // Tabular display
}
```

#### Format Implementation

```rust
pub fn format_output<T>(cli: &Cli, data: &T) -> Result<String, CliError>
where T: serde::Serialize {
    match cli.format {
        OutputFormat::Json => serde_json::to_string_pretty(data),
        OutputFormat::Yaml => serde_yaml::to_string(data),
        OutputFormat::Human | OutputFormat::Table => Ok("".to_string()),
    }
}
```

## Integration Points

### Claude Code Hook System

#### Hook Types

- **SessionStart**: Auto-launches monitoring when Claude Code starts
- **SessionEnd**: Clean shutdown when Claude Code exits  
- **Notification**: Non-intrusive warning delivery
- **FileChange**: Optimized JSONL file monitoring

#### Hook Management

```bash
# Install all hooks with auto-detection
gibraltar-rails hook install

# Install specific hooks
gibraltar-rails hook install --hooks session_start,notification

# Check installation status
gibraltar-rails hook status

# Test hook functionality
gibraltar-rails hook test session_start
```

### Environment Variables

| Variable | Purpose | Default |
|----------|---------|---------|
| `CLAUDERAILS_PROJECT_PATH` | Default project path | Current directory |
| `CLAUDERAILS_CONFIG_PATH` | Config file location | `.claude/gibraltar-rails-config.json` |
| `CLAUDERAILS_LOG_LEVEL` | Logging level | `info` |
| `CLAUDERAILS_ENABLE_NOTIFICATIONS` | Enable notifications | `false` |
| `CLAUDERAILS_DEFAULT_PATTERNS` | Pattern list | All patterns |

## Usage Patterns

### Development Workflow

```bash
# 1. Initialize project with interactive setup
gibraltar-rails init

# 2. Configure patterns for specific needs  
gibraltar-rails config set patterns.massive_changes.threshold 30
gibraltar-rails config set monitoring.enable_notifications true

# 3. Start monitoring in daemon mode
gibraltar-rails start --daemon --notify

# 4. Monitor status and warnings
gibraltar-rails status --watch
gibraltar-rails watch --follow --severity high

# 5. Stop when complete
gibraltar-rails stop
```

### CI/CD Integration

```bash
# Automated testing setup
export CLAUDERAILS_ENABLE_NOTIFICATIONS=false
gibraltar-rails init --yes --template minimal

# Run pattern validation
gibraltar-rails test-patterns test-data/ --patterns massive_changes
if [ $? -ne 0 ]; then exit 1; fi

# Cleanup
gibraltar-rails stop --force 2>/dev/null || true
```

### Advanced Configuration

```bash
# Comprehensive monitoring setup
gibraltar-rails init --template comprehensive --force

# Fine-tune thresholds
gibraltar-rails config set patterns.massive_changes.threshold 25
gibraltar-rails config set patterns.assumption_loops.count_threshold 2
gibraltar-rails config set monitoring.interval 1

# Validate configuration
gibraltar-rails config validate --fix

# Start with session targeting
gibraltar-rails start --daemon --session-id critical-review
```

## Shell Integration

### Completion Generation

```bash
# Bash completions
gibraltar-rails completion bash > ~/.bash_completion.d/gibraltar-rails

# Zsh completions  
gibraltar-rails completion zsh > ~/.zsh/completions/_gibraltar-rails

# Fish completions
gibraltar-rails completion fish > ~/.config/fish/completions/gibraltar-rails.fish
```

### Help System

```bash
# Context-sensitive help
gibraltar-rails --help                    # Main help
gibraltar-rails start --help              # Command-specific help
gibraltar-rails config set --help         # Subcommand help
```

## Performance Characteristics

### Resource Usage Targets

- **Memory Usage**: <50MB per monitored session
- **CPU Usage**: <5% during active monitoring  
- **Warning Latency**: <30 seconds for detection
- **Detection Accuracy**: >90% with <10% false positives

### Scalability

- **File Watching**: Efficient notify-based file system monitoring
- **Pattern Detection**: Optimized regex engine with sliding windows
- **Configuration**: Fast JSON parsing with validation caching
- **Process Management**: Lightweight daemon with minimal overhead

## Security Considerations

### File System Access

- **Limited Scope**: Only accesses `.claude/` directory and specified project paths
- **Permission Validation**: Checks directory permissions before operation
- **Safe Defaults**: No modification outside designated areas

### Process Management

- **PID Validation**: Confirms process ownership before operations
- **Signal Handling**: Graceful shutdown with timeout fallback
- **Resource Limits**: Memory and CPU monitoring with configurable limits

## Future Extensibility

### Plugin Architecture

- **Pattern Plugins**: Extensible pattern detection system
- **Output Plugins**: Custom output format support
- **Hook Plugins**: Additional IDE integration points

### API Integration

- **REST API**: Optional HTTP API for external integration
- **WebSocket**: Real-time warning streaming
- **gRPC**: High-performance service communication

## Conclusion

The Gibraltar-Rails CLI design provides a comprehensive, type-safe, and user-friendly interface for real-time Claude Code monitoring. The implementation leverages modern Rust patterns with clap v4 for robust argument parsing, comprehensive error handling, and seamless integration with Claude Code's hook system.

Key strengths include:

1. **Developer Experience**: Intuitive command structure with helpful error messages
2. **Type Safety**: Compile-time validation of all CLI arguments and configurations
3. **Extensibility**: Modular design supporting future enhancements
4. **Integration**: Seamless Claude Code integration via hooks
5. **Automation**: Full CI/CD support with environment variables and exit codes

The design successfully balances simplicity for basic use cases with comprehensive functionality for advanced monitoring requirements.