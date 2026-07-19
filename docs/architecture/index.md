# Gibraltar-Rails Architecture

This section provides comprehensive technical documentation of the Gibraltar-Rails system architecture, including system components, data flow, file structure, and module dependencies.

## System Overview

### Core Architecture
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

## Navigation
- **Previous**: [Overview](../plan/overview.md)
- **Next**: [Patterns](../patterns/index.md)
- **Related**: [Integration](../integration/index.md) | [Implementation](../plan/implementation-phases.md)