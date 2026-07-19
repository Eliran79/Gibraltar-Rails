# Automated Installation

**Recommended for most users**

## One-Line Installation
```bash
curl -sSL https://install.gibraltar-rails.dev | bash
```

## Installation Script Features
- Platform detection and appropriate binary download
- Dependency checking and system requirements validation  
- Automatic hook registration in Claude Code
- Service setup for background monitoring
- Configuration directory creation with secure permissions

## Manual Installation Steps
```bash
# 1. Download platform-appropriate binary
PLATFORM=$(uname -s | tr '[:upper:]' '[:lower:]')
ARCH=$(uname -m)
curl -L "https://releases.gibraltar-rails.dev/v2.0.0/gibraltar-rails-${PLATFORM}-${ARCH}" \
     -o ~/.local/bin/gibraltar-rails

# 2. Make executable
chmod +x ~/.local/bin/gibraltar-rails

# 3. Install hooks and configure
~/.local/bin/gibraltar-rails install-hooks

# 4. Verify installation
gibraltar-rails doctor
```

## Verification
```bash
gibraltar-rails doctor
```

Expected output:
```
✅ Gibraltar-Rails binary: Found at ~/.local/bin/gibraltar-rails
✅ Version: 2.0.0
✅ Claude Code: Found at /usr/local/bin/claude-code
✅ Hooks: Properly registered
✅ Configuration: Valid
✅ Service: Running

🎉 Gibraltar-Rails is ready to use!
```

## Navigation
- **Previous**: [Deployment Overview](../index.md)
- **Next**: [Manual Installation](manual.md)
- **Alternative**: [Package Managers](package-managers.md)