# Gibraltar-Rails CLI Specification

Complete command-line interface specification for Gibraltar-Rails, a Rust-based monitoring service for detecting Claude Code hallucination patterns.

## Table of Contents

- [Overview](#overview)
- [Installation](#installation)
- [Command Hierarchy](#command-hierarchy)
- [Global Options](#global-options)
- [Commands](#commands)
- [Configuration](#configuration)
- [Error Handling](#error-handling)
- [Integration Points](#integration-points)
- [Usage Examples](#usage-examples)

## Overview

Gibraltar-Rails provides a comprehensive CLI interface for managing real-time monitoring of Claude Code sessions. The CLI is built using clap v4 with derive macros for modern, type-safe argument parsing.

### Design Principles

- **Developer Experience**: Clear, intuitive command structure with helpful error messages
- **Type Safety**: Full Rust type safety with compile-time validation
- **Extensibility**: Modular design allowing easy addition of new commands
- **Cross-platform**: Consistent behavior across Linux, macOS, and Windows
- **Integration**: Seamless integration with Claude Code's hook system

## Installation

```bash
# Install from crates.io
cargo install gibraltar-rails

# Or build from source
git clone https://github.com/guard8ai/gibraltar-rails
cd gibraltar-rails
cargo build --release
```

## Command Hierarchy

```
gibraltar-rails
├── start      # Start monitoring service
├── stop       # Stop running service
├── status     # Show service status
├── config     # Configuration management
│   ├── show   # Display configuration
│   ├── set    # Set configuration value
│   ├── get    # Get configuration value
│   ├── reset  # Reset to defaults
│   ├── validate # Validate configuration
│   └── edit   # Edit in default editor
├── watch      # Real-time warning display
├── test-patterns # Test pattern detection
├── hook       # Hook integration management
│   ├── install # Install Claude Code hooks
│   ├── remove  # Remove hooks
│   ├── status  # Show hook status
│   └── test    # Test hook functionality
├── completion # Generate shell completions
└── init       # Initialize project
```

## Global Options

All commands support these global options:

| Option | Short | Description | Default |
|--------|-------|-------------|---------|
| `--verbose` | `-v` | Enable verbose logging | `false` |
| `--quiet` | `-q` | Suppress non-error output | `false` |
| `--config` | `-c` | Configuration file path | `.claude/gibraltar-rails-config.json` |
| `--project` | `-p` | Project root directory | Current directory |
| `--format` | | Output format (human/json/yaml/table) | `human` |

### Environment Variables

| Variable | Description | Default |
|----------|-------------|---------|
| `CLAUDERAILS_PROJECT_PATH` | Default project path | Current directory |
| `CLAUDERAILS_CONFIG_PATH` | Default config file path | `.claude/gibraltar-rails-config.json` |
| `CLAUDERAILS_LOG_LEVEL` | Log level override | `info` |
| `CLAUDERAILS_ENABLE_NOTIFICATIONS` | Enable notifications | `false` |
| `CLAUDERAILS_DEFAULT_PATTERNS` | Comma-separated pattern list | All patterns |

## Commands

### `gibraltar-rails start`

Start the Gibraltar-Rails monitoring service.

**Usage:**
```bash
gibraltar-rails start [OPTIONS]
```

**Options:**
- `--daemon`, `-d`: Run in background mode
- `--session-id`, `-s <ID>`: Monitor specific session ID
- `--interval`, `-i <SECONDS>`: File watching poll interval (default: 2)
- `--notify`, `-n`: Enable desktop notifications
- `--patterns <PATTERNS>`: Comma-separated list of patterns to enable

**Examples:**
```bash
# Start in foreground mode
gibraltar-rails start

# Start in daemon mode with notifications
gibraltar-rails start --daemon --notify

# Start with specific patterns only
gibraltar-rails start --patterns massive_changes,literal_newlines

# Start monitoring specific session
gibraltar-rails start --session-id abc123 --interval 1
```

### `gibraltar-rails stop`

Stop the running monitoring service.

**Usage:**
```bash
gibraltar-rails stop [OPTIONS]
```

**Options:**
- `--session-id`, `-s <ID>`: Stop specific session (default: all)
- `--force`, `-f`: Force immediate shutdown without graceful stop

**Examples:**
```bash
# Stop all services gracefully
gibraltar-rails stop

# Force stop all services
gibraltar-rails stop --force

# Stop specific session
gibraltar-rails stop --session-id abc123
```

### `gibraltar-rails status`

Display monitoring service status.

**Usage:**
```bash
gibraltar-rails status [OPTIONS]
```

**Options:**
- `--detailed`, `-d`: Show detailed status information
- `--watch`, `-w`: Continuously watch status
- `--refresh <SECONDS>`: Refresh interval for watch mode (default: 3)

**Examples:**
```bash
# Basic status
gibraltar-rails status

# Detailed status with JSON output
gibraltar-rails status --detailed --format json

# Watch status continuously
gibraltar-rails status --watch --refresh 5
```

### `gibraltar-rails config`

Manage configuration settings.

**Subcommands:**

#### `gibraltar-rails config show [SECTION]`
Display current configuration.

```bash
# Show entire configuration
gibraltar-rails config show

# Show specific section
gibraltar-rails config show patterns

# Show as YAML
gibraltar-rails config show --format yaml
```

#### `gibraltar-rails config set <KEY> <VALUE>`
Set configuration value using dot notation.

```bash
# Enable pattern
gibraltar-rails config set patterns.massive_changes.enabled true

# Set threshold
gibraltar-rails config set patterns.massive_changes.threshold 100

# Enable notifications
gibraltar-rails config set monitoring.enable_notifications true
```

#### `gibraltar-rails config get <KEY>`
Get configuration value.

```bash
# Get specific value
gibraltar-rails config get patterns.massive_changes.enabled

# Get as JSON
gibraltar-rails config get patterns --format json
```

#### `gibraltar-rails config reset [SECTION]`
Reset configuration to defaults.

```bash
# Reset entire configuration (with confirmation)
gibraltar-rails config reset

# Reset specific section without confirmation
gibraltar-rails config reset patterns --yes

# Reset with auto-confirmation
gibraltar-rails config reset --yes
```

#### `gibraltar-rails config validate`
Validate configuration file.

```bash
# Validate and report errors
gibraltar-rails config validate

# Validate and auto-fix errors
gibraltar-rails config validate --fix
```

#### `gibraltar-rails config edit`
Edit configuration in default editor.

```bash
# Edit with $EDITOR (or nano as fallback)
gibraltar-rails config edit
```

### `gibraltar-rails watch`

Watch and display warnings in real-time.

**Usage:**
```bash
gibraltar-rails watch [OPTIONS]
```

**Options:**
- `--follow`, `-f`: Follow new warnings as they appear
- `--tail`, `-t <COUNT>`: Number of recent warnings to show (default: 10)
- `--pattern <PATTERN>`: Filter by pattern name
- `--severity <LEVEL>`: Filter by severity level (low/medium/high/critical)

**Examples:**
```bash
# Show last 10 warnings
gibraltar-rails watch

# Follow warnings in real-time
gibraltar-rails watch --follow

# Show last 50 warnings for specific pattern
gibraltar-rails watch --tail 50 --pattern massive_changes

# Watch only high severity warnings
gibraltar-rails watch --follow --severity high
```

### `gibraltar-rails test-patterns`

Test pattern detection against sample data.

**Usage:**
```bash
gibraltar-rails test-patterns <INPUT> [OPTIONS]
```

**Options:**
- `--patterns`, `-p <PATTERNS>`: Comma-separated list of patterns to test
- `--generate-samples`: Generate sample test data instead of running tests
- `--verbose-matches`, `-v`: Show detailed pattern matching information

**Examples:**
```bash
# Test all patterns against JSONL file
gibraltar-rails test-patterns session.jsonl

# Test specific patterns
gibraltar-rails test-patterns session.jsonl --patterns massive_changes,literal_newlines

# Generate sample data for testing
gibraltar-rails test-patterns samples/ --generate-samples

# Verbose pattern matching
gibraltar-rails test-patterns session.jsonl --verbose-matches
```

### `gibraltar-rails hook`

Manage Claude Code hook integration.

**Subcommands:**

#### `gibraltar-rails hook install`
Install Claude Code hooks.

```bash
# Install all hooks (auto-detect Claude Code path)
gibraltar-rails hook install

# Install specific hooks
gibraltar-rails hook install --hooks session_start,notification

# Specify Claude Code installation path
gibraltar-rails hook install --claude-path /opt/claude-code
```

#### `gibraltar-rails hook remove`
Remove installed hooks.

```bash
# Remove all hooks
gibraltar-rails hook remove --all

# Remove specific hooks
gibraltar-rails hook remove --hooks session_start,notification
```

#### `gibraltar-rails hook status`
Check hook installation status.

```bash
gibraltar-rails hook status
```

#### `gibraltar-rails hook test <HOOK_TYPE>`
Test specific hook functionality.

```bash
# Test session start hook
gibraltar-rails hook test session_start

# Test notification hook
gibraltar-rails hook test notification
```

### `gibraltar-rails completion`

Generate shell completions.

**Usage:**
```bash
gibraltar-rails completion <SHELL>
```

**Supported Shells:**
- `bash`
- `zsh`
- `fish`
- `powershell`
- `elvish`

**Examples:**
```bash
# Generate Bash completions
gibraltar-rails completion bash > ~/.bash_completion.d/gibraltar-rails

# Generate Zsh completions
gibraltar-rails completion zsh > ~/.zsh/completions/_gibraltar-rails

# Generate Fish completions
gibraltar-rails completion fish > ~/.config/fish/completions/gibraltar-rails.fish
```

### `gibraltar-rails init`

Initialize Gibraltar-Rails in current project.

**Usage:**
```bash
gibraltar-rails init [OPTIONS]
```

**Options:**
- `--yes`, `-y`: Skip interactive configuration
- `--template`, `-t <TEMPLATE>`: Configuration template (standard/minimal/comprehensive/custom)
- `--force`: Overwrite existing configuration

**Templates:**
- `minimal`: Essential patterns only
- `standard`: Common patterns with balanced settings
- `comprehensive`: All patterns with detailed configuration
- `custom`: Load from custom template file

**Examples:**
```bash
# Interactive initialization
gibraltar-rails init

# Quick initialization with defaults
gibraltar-rails init --yes

# Initialize with minimal template
gibraltar-rails init --template minimal --yes

# Force reinitialize existing project
gibraltar-rails init --force --template comprehensive
```

## Configuration

Gibraltar-Rails uses JSON configuration files stored in `.claude/gibraltar-rails-config.json`.

### Configuration Schema

```json
{
  "patterns": {
    "massive_changes": {
      "enabled": true,
      "threshold": 50,
      "severity": "high"
    },
    "literal_newlines": {
      "enabled": true,
      "severity": "medium"
    },
    "assumption_loops": {
      "enabled": true,
      "count_threshold": 3,
      "severity": "high"
    },
    "code_duplication": {
      "enabled": true,
      "severity": "medium"
    },
    "repetitive_fixing": {
      "enabled": false,
      "severity": "low"
    }
  },
  "monitoring": {
    "interval": 2,
    "enable_notifications": false,
    "max_memory_mb": 100
  },
  "logging": {
    "level": "info",
    "file": null
  },
  "notifications": {
    "desktop_notifications": false,
    "warning_aggregation": true,
    "sound_enabled": false
  }
}
```

### Pattern Configuration

Each pattern can be individually configured:

- `enabled`: Whether the pattern is active
- `threshold`: Numeric threshold for detection (where applicable)
- `severity`: Warning severity level (low/medium/high/critical)

### Monitoring Configuration

- `interval`: File watching poll interval in seconds (1-3600)
- `enable_notifications`: Enable desktop notifications
- `max_memory_mb`: Maximum memory usage limit (1-1024 MB)

## Error Handling

Gibraltar-Rails provides comprehensive error handling with specific exit codes:

| Exit Code | Error Type | Description |
|-----------|------------|-------------|
| 0 | Success | Command completed successfully |
| 1 | General Error | Unspecified error occurred |
| 2 | Invalid Argument | CLI argument validation failed |
| 3 | Invalid Project Path | Project path doesn't exist or isn't accessible |
| 4 | Invalid Config Path | Configuration path issues |
| 5 | Config Validation | Configuration file validation errors |
| 6 | Command Execution | Command execution failure |
| 7 | Hook Integration | Claude Code hook integration failure |
| 8 | Pattern Testing | Pattern testing failure |
| 9 | Service Management | Service start/stop/status failure |

### Error Message Format

```
Error: [Descriptive error message]
Suggestion: [Actionable suggestion when available]
```

**Example:**
```
Error: Invalid project path '/nonexistent': Path does not exist
Suggestion: Try creating the directory first: mkdir -p '/nonexistent'
```

## Integration Points

### Claude Code Hook System

Gibraltar-Rails integrates with Claude Code through its hook system:

1. **SessionStart Hook**: Automatically launches monitoring when Claude Code starts
2. **SessionEnd Hook**: Cleanly stops monitoring when Claude Code exits
3. **Notification Hook**: Provides non-intrusive warning delivery
4. **FileChange Hook**: Optimized file watching for JSONL updates

### Configuration Management

- Configuration files use standard JSON format
- Support for configuration inheritance and overrides
- Environment variable support for automation
- Validation with detailed error reporting

### Warning System

- JSONL-based warning storage for compatibility
- Real-time warning aggregation and filtering
- Desktop notifications with platform-native integration
- Warning persistence across sessions

## Usage Examples

### Basic Workflow

```bash
# 1. Initialize project
gibraltar-rails init --template standard

# 2. Start monitoring
gibraltar-rails start --daemon --notify

# 3. Check status
gibraltar-rails status --detailed

# 4. Watch warnings
gibraltar-rails watch --follow --severity high

# 5. Stop when done
gibraltar-rails stop
```

### Development Workflow

```bash
# Start with verbose logging for debugging
gibraltar-rails start --verbose --patterns massive_changes,literal_newlines

# Test patterns against sample data
gibraltar-rails test-patterns samples/test.jsonl --verbose-matches

# Adjust configuration
gibraltar-rails config set patterns.massive_changes.threshold 25

# Restart with new configuration
gibraltar-rails stop && gibraltar-rails start --daemon
```

### CI/CD Integration

```bash
# Set up for automated testing
export CLAUDERAILS_ENABLE_NOTIFICATIONS=false
export CLAUDERAILS_LOG_LEVEL=warn

# Initialize with minimal config
gibraltar-rails init --yes --template minimal

# Run pattern tests
gibraltar-rails test-patterns test-data/ --patterns massive_changes || exit 1

# Clean up
gibraltar-rails stop --force 2>/dev/null || true
```

### Advanced Configuration

```bash
# Create comprehensive monitoring setup
gibraltar-rails init --template comprehensive --force

# Configure custom thresholds
gibraltar-rails config set patterns.massive_changes.threshold 30
gibraltar-rails config set patterns.assumption_loops.count_threshold 2
gibraltar-rails config set monitoring.interval 1

# Enable all notifications
gibraltar-rails config set monitoring.enable_notifications true
gibraltar-rails config set notifications.desktop_notifications true
gibraltar-rails config set notifications.sound_enabled true

# Validate configuration
gibraltar-rails config validate --fix

# Start with specific session tracking
gibraltar-rails start --daemon --session-id production-review
```

---

This specification provides the complete CLI interface design for Gibraltar-Rails, focusing on developer experience, type safety, and seamless integration with Claude Code's monitoring requirements.