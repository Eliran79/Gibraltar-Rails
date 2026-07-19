# Gibraltar-Rails Deployment Guide

This section provides comprehensive guidance for installing, configuring, and deploying Gibraltar-Rails across different platforms and environments.

## Deployment Overview

Gibraltar-Rails deployment focuses on **simplicity** and **reliability**, providing automated installation with minimal user intervention. The deployment strategy supports:

- **Single-command installation** for end users
- **Cross-platform compatibility** (Linux, macOS, Windows)
- **Automatic service management** with proper cleanup
- **Hook registration** integrated with Claude Code
- **Graceful upgrades** and clean uninstallation

## Quick Start

1. **Choose Installation Method**: [Automated](installation/automated.md) | [Manual](installation/manual.md) | [Package Manager](installation/package-managers.md)
2. **Configure Service**: [Linux](platforms/linux.md) | [macOS](platforms/macos.md) | [Windows](platforms/windows.md)  
3. **Register Hooks**: [Hook Installation](../integration/hooks/installation.md)
4. **Verify Setup**: Run `gibraltar-rails status` to confirm installation

## Installation Methods

### [Installation Options](installation/)
- **[Automated Installation](installation/automated.md)** - One-command setup (recommended)
- **[Manual Installation](installation/manual.md)** - Step-by-step manual configuration
- **[Package Manager Installation](installation/package-managers.md)** - System package manager integration

### [Platform-Specific Deployment](platforms/)
- **[Linux Deployment](platforms/linux.md)** - SystemD service configuration
- **[macOS Deployment](platforms/macos.md)** - LaunchD service configuration  
- **[Windows Deployment](platforms/windows.md)** - Windows service configuration

### [Binary Distribution](binaries/)
- **[Build Pipeline](binaries/build-pipeline.md)** - CI/CD and cross-compilation
- **[Code Signing](binaries/signing.md)** - Binary verification and signing

## Navigation

- **Previous**: [Implementation Phases](../plan/implementation-phases.md)
- **Next**: [Performance Monitoring](../operations/performance/index.md)
- **Related**: [Integration](../integration/index.md) | [User Experience](../plan/user-experience.md)