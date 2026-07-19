# Gibraltar-Rails v2.0 - Technical Documentation

## Overview

Gibraltar-Rails is a Rust-based monitoring service that detects Claude Code hallucination patterns in real-time through non-intrusive alerts. This documentation reflects the complete technical implementation, including critical updates from JSONL streaming analysis.

## Documentation Structure

### Core Documentation
1. **[Overview](overview.md)** - Project vision and goals
2. **[Architecture](architecture.md)** - System components and data flow
3. **[Patterns](patterns.md)** - Comprehensive pattern detection specifications

### Streaming Implementation (Critical Updates)
4. **[JSONL Streaming](jsonl-streaming.md)** - Real-time message streaming behavior
5. **[Message-Based Detection](message-based-detection.md)** - Why message windows, not time windows
6. **[Streaming Tracker](streaming-tracker.md)** - Message deduplication and accumulation
7. **[Migration Guide](migration-to-message-based.md)** - Transition from time to message-based

### System Components
8. **[Integration](integration.md)** - Claude Code hooks and notifications
9. **[User Experience](user-experience.md)** - Notifications and user interactions
10. **[Performance Monitoring](performance-monitoring.md)** - Resource usage and optimization

### Implementation & Operations
11. **[Implementation Phases](implementation-phases.md)** - Development roadmap
12. **[Error Handling](error-handling.md)** - Fault tolerance and recovery
13. **[Resource Management](resource-management.md)** - Memory and CPU protection
14. **[Health Monitoring](health-monitoring.md)** - Service health tracking
15. **[Deployment](deployment.md)** - Installation and distribution

## Critical Discoveries

### JSONL Structure Reality

The actual Claude Code JSONL format differs significantly from initial assumptions:

```json
// NOT THIS (initial assumption):
{"type": "assistant", "content": "text here", "timestamp": "..."}

// BUT THIS (actual structure):
{
  "message": {
    "id": "msg_001",
    "content": [
      {"type": "text", "text": "actual text here"}
    ]
  },
  "type": "assistant",
  "timestamp": "..."
}
```

### Streaming Behavior

- Same `message.id` appears 5-10+ times as responses stream
- Content accumulates progressively
- Pattern detection must run incrementally
- Deduplication by `message.id` is essential

### Message-Based Detection

Hallucination patterns are conversational phenomena:
- **Before**: "3 occurrences in 5 minutes" (time-based)
- **After**: "3 occurrences in last 10 messages" (message-based)
- Aligns with conversation flow, not arbitrary time periods

## Implementation Status

### ✅ Completed Components
- Error handling system (`src/errors.rs`)
- Logging infrastructure (`src/logging.rs`)
- Health tracking (`src/health.rs`)
- Resource protection (`src/resources.rs`)
- Pattern detection engine (`src/patterns.rs`) - needs message-based update

### 🚧 In Progress
- Streaming message tracker implementation
- Message-based sliding windows migration
- JSONL nested structure parsing

### ❌ Not Started
- Project management CLI
- JSONL file watcher integration
- Warning file writer
- Claude Code hook integration

## Quick Start Guide

### For Developers

1. Review [JSONL Streaming](jsonl-streaming.md) to understand the data format
2. Study [Message-Based Detection](message-based-detection.md) for pattern detection logic
3. Check [Implementation Phases](implementation-phases.md) for development roadmap
4. See [Architecture](architecture.md) for system overview

### For Contributors

1. Start with [Patterns](patterns.md) to understand what we detect
2. Review [Streaming Tracker](streaming-tracker.md) for core processing logic
3. Check [Migration Guide](migration-to-message-based.md) for recent changes
4. See [Error Handling](error-handling.md) for resilience patterns

## Key Design Principles

1. **Non-blocking**: Never interrupt Claude Code execution
2. **Deterministic**: Regex-based patterns, not AI interpretation
3. **Local-first**: Single developer tool, no remote dependencies
4. **Event-driven**: Stateless, fault-tolerant design
5. **Message-aligned**: Detection based on conversation flow

## Performance Targets

- **Memory**: <50MB RAM per monitored session
- **CPU**: <5% usage during active monitoring
- **Latency**: Warnings within 30 seconds of pattern
- **Accuracy**: >90% detection, <10% false positives

## Navigation Map

```
Overview → Architecture → JSONL Streaming → Message-Based Detection
                ↓                                    ↓
            Patterns ← ← ← ← ← ← ← ← ← ← Streaming Tracker
                ↓                                    ↓
          Integration                      Migration Guide
                ↓                                    ↓
        User Experience                 Implementation Phases
                ↓                                    ↓
    Performance Monitoring                    Deployment
```

## Recent Updates

- **2025-01-XX**: Discovered JSONL streaming behavior, migrated to message-based detection
- **2025-01-XX**: Implemented core error handling and resource protection
- **2025-01-XX**: Documented streaming message tracker requirements

## Contact & Support

For questions or contributions, refer to the main project README or CLAUDE.md file in the repository root.

---

*This documentation is actively maintained and reflects the current implementation state of Gibraltar-Rails v2.0*