# Gibraltar-Rails v2.0 - Project Overview

## Navigation
- **Current**: Overview
- **Next**: [Architecture](architecture.md)
- **Related**: [JSONL Streaming](jsonl-streaming.md) | [Message-Based Detection](message-based-detection.md) | [Implementation Phases](implementation-phases.md) | [User Experience](user-experience.md)

---

## Project Mission

### Mission Statement
Provide real-time, deterministic detection of Claude Code hallucination patterns to prevent escalation and notify developers before productivity loss, through non-intrusive monitoring and hardcoded alert thresholds.

### Core Philosophy
1. **Non-blocking alerts only** - Gibraltar-Rails never interrupts Claude Code execution
2. **Developer autonomy** - Users choose to accept or ignore recommendations
3. **Local-first tool** - Single developer focused, no team/enterprise scope
4. **Event-driven detection** - Stateless approach, fault-tolerant by design
5. **Deterministic patterns** - Regex-based detection, not AI interpretation

## Project Status

**Current Status**: Implementation in Progress (40% Complete)

### Completed Components (src/)
- ✅ **Error Handling** (src/errors.rs): Comprehensive error types with severity classification
- ✅ **Logging System** (src/logging.rs): Console logging with debug mode support
- ✅ **Health Tracking** (src/health.rs): Service health monitoring with auto-recovery
- ✅ **Resource Protection** (src/resources.rs): Memory and file size limit enforcement
- ✅ **Pattern Detection** (src/patterns.rs): All 5 hallucination patterns implemented

### Implementation Gaps
- ❌ **Main Entry Point**: No main.rs or CLI parsing yet
- ❌ **Project Management**: Add/remove/list commands not implemented
- ❌ **File Monitoring**: JSONL watcher with notify crate missing
- ❌ **Streaming Tracker**: Message deduplication and accumulation not implemented
- ❌ **Warning System**: Warning file writer not implemented
- 🔄 **Pattern Windows**: Migrating from time-based to message-based counting (see [Migration Guide](migration-to-message-based.md))

### Documentation Status
- ✅ All planning documents updated to reflect implementation reality
- ✅ New documents added for implemented modules (error-handling, resource-management, health-monitoring)
- ✅ Architecture and patterns docs synchronized with code
- 🆕 **Streaming documentation added**: JSONL format, message-based detection, migration guide
- 🆕 **Implementation updated**: Reflects actual Claude Code JSONL structure and streaming behavior

## Target Audience

### Primary Users
- **Claude Code Power Users**: Developers using Claude Code extensively for complex projects
- **Individual Developers**: Solo developers experiencing Claude Code hallucination issues
- **Early Adopters**: Developers willing to try new tools to improve productivity

### Use Cases
- **Hallucination Detection**: Real-time identification of problematic Claude Code patterns
- **Productivity Protection**: Prevention of time waste due to Claude Code loops and false assumptions
- **Learning Tool**: Help developers recognize and avoid Claude failure modes

## Success Criteria Overview

### Quantitative Goals
- **Detection Accuracy**: >90% true positive rate for known hallucination patterns
- **False Positive Rate**: <10% for legitimate development operations
- **Response Time**: Warnings appear within 30 seconds of pattern occurrence
- **Resource Usage**: <50MB RAM, <5% CPU per monitored session

### Qualitative Indicators
- Users report catching hallucination loops before they escalate
- Developers learn to recognize Claude failure modes independently
- Reduction in "wasted time" complaints about Claude Code
- Pattern accuracy improves through user feedback

## Key Components

### Implemented Components
- **Pattern Detection Engine**: ✅ Regex-based detection with time-based sliding windows
- **Error Handling System**: ✅ Comprehensive error types with recovery strategies
- **Health Monitoring**: ✅ Automatic service degradation and recovery
- **Resource Protection**: ✅ Hardcoded limits for memory, files, and processing
- **Logging Infrastructure**: ✅ Console logging with debug mode

### Planned Components (Not Yet Implemented)
- **SessionStart Hook Listener**: ❌ Launches per-project monitoring services
- **JSONL File Watcher**: ❌ Real-time monitoring using notify crate
- **Warning File Writer**: ❌ Outputs to `.claude/gibraltar-rails-warnings.json`
- **Project Management**: ❌ CLI for adding/removing/listing monitored projects
- **Claude Code Integration**: ❌ Hooks and slash commands

## Technology Stack

- **Rust**: Core service implementation for performance and safety
- **notify crate**: Cross-platform file system monitoring
- **serde_json**: JSON parsing for configuration and session data
- **regex crate**: Pattern detection engine
- **tokio**: Async runtime for real-time processing

## Implementation Timeline

### Phase 1: Core Monitoring Service (40% Complete)
- ✅ **Week 1 Foundation**: Error handling, logging, health, resources implemented
- ✅ **Week 2 Patterns**: All 5 patterns implemented (needs message-based refactor)
- ⚠️ **Week 3 Integration**: Partial - missing main orchestrator and file watcher

### Phase 2: Claude Code Integration (Not Started)
- ❌ Hook system implementation pending
- ❌ User experience workflows not implemented
- ❌ Slash commands not implemented

### Phase 3: Production Ready (Not Started)
- ❌ Cross-platform deployment pending
- ❌ Optimization not started
- ❌ User feedback integration not implemented

### Critical Path Forward
1. Implement main.rs with CLI parsing (immediate priority)
2. Add JSONL file watcher with notify crate
3. Implement message parser for Claude Code JSONL
4. Refactor patterns to use message-based windows
5. Add warning file writer for Claude Code integration

## Document Navigation Guide

This documentation is organized into focused sections for different aspects of Gibraltar-Rails:

### Core Implementation Documentation (NEW)
- **[Error Handling](error-handling.md)**: ✅ Error types, severity, and recovery strategies
- **[Resource Management](resource-management.md)**: ✅ Resource limits and protection
- **[Health Monitoring](health-monitoring.md)**: ✅ Service health tracking and auto-recovery

### Technical Documentation
- **[Architecture](architecture.md)**: ✅ Updated with implementation status and gaps
- **[Patterns](patterns.md)**: ✅ Updated with actual implementation details
- **[Integration](integration.md)**: Claude Code hook system (not yet implemented)

### Development Documentation  
- **[Implementation Phases](implementation-phases.md)**: ✅ Updated with current progress
- **[Performance Monitoring](performance-monitoring.md)**: Metrics and optimization (planned)

### User Documentation
- **[User Experience](user-experience.md)**: Commands and workflows (not yet implemented)
- **[Deployment](deployment.md)**: Installation and configuration (not yet implemented)

## Getting Started

### For Developers Continuing Implementation

1. **Review Current Code**: Examine implemented modules in `src/`:
   - `errors.rs` - Error handling system
   - `logging.rs` - Logging infrastructure
   - `health.rs` - Health tracking
   - `resources.rs` - Resource protection
   - `patterns.rs` - Pattern detection engine

2. **Understand Gaps**: Review [architecture.md](architecture.md) for missing components

3. **Critical Path**: Focus on immediate priorities:
   - Create `src/main.rs` with CLI parsing
   - Implement JSONL file watcher
   - Add message parser
   - Refactor patterns to message-based windows

4. **Documentation**: All docs updated to reflect implementation reality:
   - [Implementation Phases](implementation-phases.md) - Current progress and next steps
   - [Error Handling](error-handling.md) - How errors are managed
   - [Resource Management](resource-management.md) - Resource limits and protection
   - [Health Monitoring](health-monitoring.md) - Service health tracking

---

**Previous**: *Start* | **Next**: [Architecture](architecture.md)