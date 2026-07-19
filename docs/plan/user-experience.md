# Gibraltar-Rails v2.0 - User Experience

## Navigation
- **Previous**: [Integration](integration.md)
- **Current**: User Experience
- **Next**: [Implementation Phases](implementation-phases.md)
- **Related**: [Patterns](patterns.md) | [Deployment](deployment.md)

---

## User Interaction Philosophy

Gibraltar-Rails is designed around **developer autonomy** and **non-intrusive assistance**. The user experience prioritizes:

- **Optional engagement**: Developers choose when to act on warnings
- **Clear information**: Warnings provide context without overwhelming detail
- **Simple controls**: Easy commands to manage monitoring preferences
- **Learning support**: Warnings help developers recognize Claude patterns independently

## Command Line Interface

### Project Management Commands

**Adding Projects to Monitoring:**
```bash
# Add current directory to monitoring
gibraltar-rails add $(pwd)

# Add specific project path
gibraltar-rails add /path/to/project

# Add with custom name
gibraltar-rails add /path/to/project --name "MyProject"
```

**Example Output:**
```
✅ Added project to Gibraltar-Rails monitoring
   Path: /home/user/projects/myapp
   Name: myapp
   
   Monitoring will begin automatically when Claude Code starts sessions in this project.
   Use 'gibraltar-rails:off' within Claude Code to disable monitoring temporarily.
```

**Removing Projects:**
```bash
# Remove current directory
gibraltar-rails remove $(pwd)

# Remove specific project
gibraltar-rails remove /path/to/project
```

**Example Output:**
```
✅ Removed project from Gibraltar-Rails monitoring
   Path: /home/user/projects/myapp
   
   Existing sessions will continue monitoring until they end.
   Warning files in .claude/ will be preserved.
```

**Listing Monitored Projects:**
```bash
gibraltar-rails list
```

**Example Output:**
```
📊 Gibraltar-Rails Monitored Projects:

1. myapp
   Path: /home/user/projects/myapp
   Added: 2025-01-15 10:30:00
   Status: ✅ Active monitoring

2. client-project  
   Path: /home/user/work/client-project
   Added: 2025-01-14 09:15:00
   Status: ⏸️  No active sessions

Use 'gibraltar-rails status' in a project directory for detailed session information.
```

### Session Management Commands

**Checking Project Status:**
```bash
# Check status of current directory
gibraltar-rails status

# Detailed status with recent warnings
gibraltar-rails status --verbose
```

**Example Output:**
```
📊 Gibraltar-Rails Status - myapp

🔍 Monitoring: ✅ Enabled
📝 Current Session: 77b52688-5ec2-4264-98a4-f9878e153dde
⏰ Session Started: 10:30:15 (45 minutes ago)
📈 Patterns Detected: 3 warnings (2 acknowledged)

Recent Warnings:
• [WARNING] Assumption-based debugging detected (3 times in 5 min) - 10:45:20 ✅
• [WARNING] Code duplication attempt detected (2 times in 15 min) - 10:52:10 ⏳
• [INFO] Repetitive fixing pattern (acknowledged) - 11:05:30 ✅

Use 'gibraltar-rails:status' within Claude Code for real-time information.
```

### Diagnostic and Monitoring Commands

**Viewing Detection Logs:**
```bash
# Show recent detections for current project
gibraltar-rails logs

# Show last 50 entries
gibraltar-rails logs --last 50

# Show only warnings (not info)
gibraltar-rails logs --level warning

# Show specific pattern type
gibraltar-rails logs --pattern assumption_loop
```

**Example Output:**
```
📋 Gibraltar-Rails Detection Logs - myapp

[2025-01-15 11:15:30] WARNING | assumption_loop
  Message: "The issue is likely in the authentication middleware"
  Count: 2 in 3 minutes
  Session: 77b52688...

[2025-01-15 11:12:45] INFO | repetitive_fixing  
  Message: "Let me try adjusting the configuration again"
  Count: 3 in 8 minutes
  Session: 77b52688...

[2025-01-15 11:08:12] WARNING | code_duplication
  Message: "I'll create a custom validation function instead"
  Count: 2 in 15 minutes
  Session: 77b52688...
```

**System Health Check:**
```bash
gibraltar-rails doctor

# Check specific project
gibraltar-rails doctor --project $(pwd)
```

**Example Output:**
```
🏥 Gibraltar-Rails System Health Check

✅ Gibraltar-Rails binary: /home/user/.local/bin/gibraltar-rails
✅ Configuration directory: /home/user/.config/gibraltar-rails/
✅ Projects file: Found, readable (2 projects)
✅ Claude Code hooks: Registered and accessible
✅ File permissions: Secure (600)

Current Project: /home/user/projects/myapp
✅ Project registered for monitoring
✅ .claude directory: Writable
✅ Warning file: /home/user/projects/myapp/.claude/gibraltar-rails-warnings.json
✅ JSONL session files: Accessible
⚠️  Active monitoring: No current session

Recommendations:
• Start a Claude Code session to begin monitoring
• All systems operational
```

## Claude Code Integration Experience

### In-Session Slash Commands

**Status Command:**
```
gibraltar-rails:status
```

**Example Response:**
```
🤖 Gibraltar-Rails Status

📊 Monitoring: ✅ Active (Session: 45 min)
⚠️  Active Warnings: 2 unacknowledged

Recent Patterns Detected:
• Assumption Loop: "The issue is likely..." (3x in 5 min) - 11:05:20
• Code Duplication: Custom implementation suggested (2x in 15 min) - 11:08:45

💡 Tip: These patterns often indicate Claude Code uncertainty. Consider:
  - Reviewing error logs or documentation
  - Breaking down complex problems into smaller steps
  - Asking for specific diagnostic approaches instead of general fixes

Use 'gibraltar-rails:off' to disable monitoring for this session.
```

**Session Control:**
```
gibraltar-rails:off    # Disable monitoring
gibraltar-rails:on     # Re-enable monitoring
```

**Disable Response:**
```
⏸️ Gibraltar-Rails monitoring disabled for this session.

Pattern detection has been paused. You can re-enable it anytime with 'gibraltar-rails:on'.
Existing warnings will remain available until acknowledged.
```

### Notification System

**Automatic Warning Display:**

When Claude Code's notification hook triggers, users see warnings formatted for readability:

```
🚨 Gibraltar-Rails Alert - Potential Hallucination Detected

Pattern: Assumption Loop (3 occurrences in 5 minutes)
Detected: "The issue is likely in the authentication system"
Time: 11:05:20

💡 Context: Claude Code appears to be making repeated assumptions without concrete evidence.

Suggestions:
• Ask for specific error messages or log outputs
• Request diagnostic commands instead of assumptions
• Break down the problem into verifiable steps

[Acknowledge] [Disable for Session] [View All Warnings]
```

### Warning Acknowledgment Workflow

**Acknowledgment Process:**
1. User sees warning through notification system
2. User can acknowledge individual warnings or dismiss all
3. Acknowledged warnings no longer appear in notifications
4. Warning history maintained for learning and pattern analysis

**Acknowledgment Commands:**
```bash
# Acknowledge specific warning
gibraltar-rails ack w_001

# Acknowledge all warnings for current session  
gibraltar-rails ack --all

# Acknowledge warnings by pattern type
gibraltar-rails ack --pattern assumption_loop
```

## User Learning and Adaptation

### Educational Warnings

Gibraltar-Rails warnings include educational content to help users understand and prevent patterns:

**Assumption Loop Warning:**
```
🔄 Pattern: Assumption-Based Debugging

What happened: Claude Code used phrases like "the issue is likely" 3 times in 5 minutes without concrete evidence.

Why this matters: Assumption-based debugging often leads to wasted time exploring incorrect solutions.

Better approaches:
• Request specific error messages: "What's the exact error output?"
• Ask for diagnostic commands: "Run this command and show me the result"
• Break down the problem: "First, let's verify the basic functionality"

This pattern recognition helps you guide Claude Code toward more effective debugging strategies.
```

### Pattern Learning Support

**Pattern Summary Reports:**
```bash
gibraltar-rails insights --project $(pwd) --week
```

**Example Report:**
```
📈 Gibraltar-Rails Weekly Insights - myapp

Most Common Patterns:
1. Assumption Loops (15 occurrences)
   - Peak times: Mid-afternoon debugging sessions
   - Correlation: Often follows complex error messages
   
2. Repetitive Fixing (8 occurrences)  
   - Context: Configuration and setup tasks
   - Pattern: Usually after initial approach fails

3. Code Duplication (5 occurrences)
   - Context: Authentication and validation logic
   - Trigger: Mentions of "custom" or "new" implementations

💡 Recommendations:
• For assumption loops: Start debugging with log collection
• For repetitive fixing: Ask Claude Code to explain why previous approach failed
• For duplication: Ask "What existing code could handle this?"

Your hallucination detection rate has improved 40% this week - great progress recognizing these patterns!
```

## Error Handling and Recovery

### User-Friendly Error Messages

**Configuration Issues:**
```
❌ Gibraltar-Rails Configuration Error

Problem: Cannot access project directory
Path: /home/user/projects/deleted-project
Error: Directory does not exist

Solutions:
1. Remove this project: gibraltar-rails remove /home/user/projects/deleted-project
2. Update project path: gibraltar-rails add /new/project/path

Need help? Run 'gibraltar-rails doctor' for full system diagnostics.
```

**Permission Problems:**
```
⚠️  Gibraltar-Rails Permission Warning

Problem: Cannot write warning files
Location: /restricted/project/.claude/
Error: Permission denied

This won't stop monitoring, but warnings won't be saved.

Solutions:
1. Fix permissions: chmod 755 /restricted/project/.claude/
2. Run Gibraltar-Rails with appropriate permissions
3. Contact system administrator if this is a shared project

Monitoring continues with in-memory warnings only.
```

### Graceful Degradation

**Service Unavailable:**
```
⚠️  Gibraltar-Rails Service Temporarily Unavailable

Claude Code monitoring continues normally.
Pattern detection will resume when the service restarts.

To restart Gibraltar-Rails:
• Run 'gibraltar-rails daemon --restart'
• Or start a new Claude Code session

No data or warnings have been lost.
```

## Accessibility and Customization

### Output Formatting Options

**Compact Output:**
```bash
gibraltar-rails status --compact
```

**Example Compact Output:**
```
Gibraltar-Rails: ✅ Active | ⚠️ 2 warnings | Session: 45m
```

**JSON Output (for scripting):**
```bash
gibraltar-rails status --json
```

**Example JSON:**
```json
{
  "status": "active",
  "session_id": "77b52688-5ec2-4264-98a4-f9878e153dde",
  "session_duration": 2700,
  "warnings": {
    "total": 3,
    "unacknowledged": 2,
    "by_pattern": {
      "assumption_loop": 2,
      "code_duplication": 1
    }
  }
}
```

### Integration with Development Tools

**VS Code Integration Placeholder:**
```bash
# Future feature: Export warnings for VS Code extension
gibraltar-rails export --vscode
```

**Git Hook Integration:**
```bash
# Add Gibraltar-Rails status to git commit messages
gibraltar-rails git-summary >> .git/commit-template
```

---

**Previous**: [Integration](integration.md) | **Next**: [Implementation Phases](implementation-phases.md)