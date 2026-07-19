# Gibraltar-Rails v2.0 - Streamlined Binary Distribution

## Navigation
- **Previous**: [Implementation Phases](implementation-phases.md)
- **Current**: Deployment
- **Next**: [Performance Monitoring](performance-monitoring.md)
- **Related**: [Integration](integration.md) | [User Experience](user-experience.md)

---

## Deployment Philosophy

Gibraltar-Rails is a **local-first development tool** that should install like any standard CLI utility. The deployment strategy eliminates over-engineering while maintaining essential functionality:

- **Direct binary download** - No package managers or repositories required initially
- **Zero configuration** - Works immediately after installation
- **Cross-platform support** - Single binary per platform
- **No external dependencies** - Self-contained executable

## Target Deployment Scenarios

### 1. End Users (Primary)
- **Method**: Direct binary download + simple setup
- **Goal**: Install and forget - monitoring happens automatically
- **Requirements**: Claude Code installed

### 2. Developers (Secondary)  
- **Method**: Git clone + `cargo build`
- **Goal**: Full development environment with source access
- **Requirements**: Rust toolchain

## Simple Binary Distribution Strategy

### Installation Methods

**1. Direct Download (Recommended)**
```bash
# Linux x86_64
curl -L https://releases.gibraltar-rails.dev/v2.0.0/gibraltar-rails-linux-x86_64 -o ~/.local/bin/gibraltar-rails
chmod +x ~/.local/bin/gibraltar-rails

# macOS Intel
curl -L https://releases.gibraltar-rails.dev/v2.0.0/gibraltar-rails-darwin-x86_64 -o /usr/local/bin/gibraltar-rails
chmod +x /usr/local/bin/gibraltar-rails

# macOS Apple Silicon
curl -L https://releases.gibraltar-rails.dev/v2.0.0/gibraltar-rails-darwin-aarch64 -o /usr/local/bin/gibraltar-rails
chmod +x /usr/local/bin/gibraltar-rails

# Windows (PowerShell)
Invoke-WebRequest -Uri "https://releases.gibraltar-rails.dev/v2.0.0/gibraltar-rails-windows-x86_64.exe" -OutFile "$env:USERPROFILE\.local\bin\gibraltar-rails.exe"
```

**2. One-Line Installation Script**
```bash
# Auto-detects platform and installs appropriate binary
curl -sSL https://releases.gibraltar-rails.dev/install.sh | sh
```

**3. Development Installation**
```bash
git clone https://github.com/guard8ai/gibraltar-rails.git
cd gibraltar-rails
cargo install --path .
```

### Build Targets
Pre-built binaries for common platforms:

- **Linux**: `x86_64-unknown-linux-gnu`
- **macOS**: `x86_64-apple-darwin` and `aarch64-apple-darwin`
- **Windows**: `x86_64-pc-windows-msvc`

### Binary Hosting Strategy

**Phase 1: Simple Web Server (No GitHub Initially)**
- Host binaries on `releases.gibraltar-rails.dev`
- Simple static file server with platform detection
- Automated builds push to server via secure upload
- No complex release management initially

**Phase 2: GitHub Releases (Future)**
- Migrate to GitHub Releases when ready for public repository
- Automated CI/CD pipeline for releases
- Package manager integration (Homebrew, Chocolatey)

## First Run Setup

Gibraltar-Rails automatically configures itself:

```bash
# After installation, run once:
gibraltar-rails init

# Output:
# ✅ Created ~/.config/gibraltar-rails/config.json
# ✅ Claude Code detected at /usr/local/bin/claude-code
# ✅ Registered session hooks
# 🎉 Gibraltar-Rails is ready! Monitoring starts with your next Claude Code session.
```

### Default Configuration
Zero-configuration approach with sensible defaults:

**Generated Config (`~/.config/gibraltar-rails/config.json`):**
```json
{
  "enabled": true,
  "patterns": {
    "massive_changes": true,
    "literal_newlines": true,
    "assumption_loops": true,
    "code_duplication": true
  },
  "notifications": {
    "desktop": true,
    "severity_threshold": "medium"
  },
  "claude_code": {
    "hook_integration": true,
    "auto_detect_path": true
  }
}
```

## Claude Code Integration

### Automatic Hook Registration
Gibraltar-Rails registers itself with Claude Code during `init`:

**Hook Registration Process:**
1. Detect Claude Code installation path
2. Add session start hook to Claude Code config
3. Register `/gibraltar-rails` slash command
4. Verify hook integration works

**Claude Code Config Addition:**
```json
{
  "hooks": {
    "sessionStart": [
      "gibraltar-rails monitor --project-dir $PWD"
    ]
  },
  "slashCommands": {
    "/gibraltar-rails": {
      "command": "gibraltar-rails status",
      "description": "Show Gibraltar-Rails monitoring status"
    }
  }
}
```

## Cross-Platform Build Process

### Local Development Build
```bash
# Build for current platform
cargo build --release

# Cross-compile for all targets
cargo build --release --target x86_64-unknown-linux-gnu
cargo build --release --target x86_64-apple-darwin
cargo build --release --target aarch64-apple-darwin
cargo build --release --target x86_64-pc-windows-msvc
```

### Automated Build Script
```bash
#!/bin/bash
# build-all.sh - Simple cross-platform build script

set -e

TARGETS=(
    "x86_64-unknown-linux-gnu"
    "x86_64-apple-darwin"
    "aarch64-apple-darwin"
    "x86_64-pc-windows-msvc"
)

VERSION=$(grep '^version = ' Cargo.toml | sed 's/version = "\(.*\)"/\1/')
echo "Building Gibraltar-Rails v$VERSION for all platforms..."

for target in "${TARGETS[@]}"; do
    echo "Building for $target..."
    cargo build --release --target "$target"
    
    # Copy binary with platform-specific name
    if [[ $target == *"windows"* ]]; then
        cp "target/$target/release/gibraltar-rails.exe" "releases/gibraltar-rails-${target}.exe"
    else
        cp "target/$target/release/gibraltar-rails" "releases/gibraltar-rails-${target}"
    fi
done

echo "✅ All builds completed in releases/ directory"
```

## Verification and Testing

### Installation Verification
```bash
# Check binary is working
gibraltar-rails --version
# Output: gibraltar-rails 2.0.0

# Verify setup
gibraltar-rails doctor
# Output:
# ✅ Binary: /usr/local/bin/gibraltar-rails
# ✅ Config: ~/.config/gibraltar-rails/config.json
# ✅ Claude Code: Found at /usr/local/bin/claude-code
# ✅ Hooks: Registered and functional
# ✅ Patterns: 4 patterns loaded
```

### Test Pattern Detection
```bash
# Test patterns without full monitoring
gibraltar-rails test-patterns --sample-data
# Output: ✅ All 4 patterns detected correctly
```

## System Requirements

### Minimum Requirements
- **OS**: Linux (glibc 2.17+), macOS (10.15+), Windows (10+)
- **RAM**: 50MB available
- **Storage**: 5MB for binary + config
- **Dependencies**: Claude Code (any version)

### No Additional Dependencies
- Single static binary per platform
- No system services or background processes
- No root/administrator privileges required
- No network connections (except for installation)

## Updates and Maintenance

### Manual Updates
```bash
# Same process as installation - overwrites existing binary
curl -sSL https://releases.gibraltar-rails.dev/install.sh | sh
```

### Update Checking
```bash
# Check for updates (optional feature)
gibraltar-rails check-update
# Output: New version available: v2.1.0
#         Run: curl -sSL https://releases.gibraltar-rails.dev/install.sh | sh
```

### Uninstallation
```bash
# Remove binary
rm -f /usr/local/bin/gibraltar-rails  # or ~/.local/bin/gibraltar-rails

# Remove configuration (optional)
rm -rf ~/.config/gibraltar-rails/

# Remove Claude Code hooks (recommended)
gibraltar-rails remove-hooks  # run before removing binary
```

## Eliminated Over-Engineering

### What We Removed
The original deployment plan included unnecessary complexity:

**Removed Complexity:**
- ❌ SystemD/LaunchD/Windows service configurations
- ❌ Package manager integration (initially)
- ❌ Binary signing and notarization
- ❌ Complex installation validation
- ❌ Database-style configuration migrations
- ❌ Container orchestration concerns
- ❌ Multi-step hook testing frameworks

### What We Kept Essential
**Core Functionality Maintained:**
- ✅ Cross-platform binary distribution
- ✅ Automatic Claude Code integration
- ✅ Zero-configuration setup
- ✅ Real-time pattern detection
- ✅ Desktop notifications
- ✅ Simple update mechanism

### Result: Production-Ready Simplicity
Gibraltar-Rails now deploys like any standard CLI tool:
- **Install**: Download binary, run `gibraltar-rails init`
- **Use**: Automatically monitors Claude Code sessions
- **Update**: Re-run installation command
- **Remove**: Delete binary and config directory

This eliminates deployment friction while maintaining all core functionality for the target use case: individual developers monitoring their Claude Code sessions.

---

**Previous**: [Implementation Phases](implementation-phases.md) | **Next**: [Performance Monitoring](performance-monitoring.md)