# Gibraltar-Rails Integration

This section covers the integration between Gibraltar-Rails and Claude Code, including hook system implementation, slash commands, and file-based communication patterns.

## Integration Overview

Gibraltar-Rails integrates with Claude Code through:
- **SessionStart Hook** - Automatically launches monitoring when Claude Code sessions begin
- **Notification Hook** - Displays warnings to users within Claude Code
- **Slash Commands** - User control commands (/gibraltar-rails:on, /gibraltar-rails:off, /gibraltar-rails:status)
- **File-based Communication** - Non-blocking warning delivery through JSON files

## Hook System

### SessionStart Hook
Automatically launched when Claude Code starts a session in a monitored project directory.

### Notification Hook  
Displays active warnings from `.claude/gibraltar-rails-warnings.json` to the user.

### Slash Commands
- `/gibraltar-rails:on` - Enable monitoring for current session
- `/gibraltar-rails:off` - Disable monitoring for current session  
- `/gibraltar-rails:status` - Show monitoring status and recent warnings

## File Communication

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

## Navigation
- **Previous**: [Patterns](../patterns/index.md)
- **Next**: [Deployment](../deployment/index.md)
- **Related**: [Architecture](../architecture/index.md) | [User Experience](../plan/user-experience.md)