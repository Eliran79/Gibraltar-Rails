# Gibraltar-Rails Vision v2.0

## Problem Statement
Claude Code occasionally enters hallucination states that waste developer time through repetitive fixes, massive code rewrites, and syntactic errors. These patterns are deterministically detectable but currently go unnoticed until significant damage is done.

## Core Mission
Provide real-time, deterministic detection of Claude Code hallucination patterns to prevent escalation and notify developers before productivity loss, through non-intrusive monitoring and user-configurable alerts.

## Key Principles
- **Non-blocking alerts only** - Gibraltar-Rails never interrupts Claude Code execution
- **Developer autonomy** - Users choose to accept or ignore recommendations
- **Local-first tool** - Single developer focused, no team/enterprise scope
- **Event-driven detection** - Stateless approach, fault-tolerant by design
- **Deterministic patterns** - Regex-based detection, not AI interpretation

## Technical Architecture
The system operates as a Rust-based monitoring service with hook-based integration:
- **Per-project service instances** monitoring `~/.claude/projects/[project-hash]/*.jsonl` files
- **Real-time JSONL processing** with memory-efficient streaming
- **File-based warning system** using `.claude/gibraltar-rails-warnings.json`
- **Hook integration** with Claude Code's SessionStart and Notification systems
- **Cross-platform compatibility** (Linux, macOS, Windows)

## Success Vision
Developers using Claude Code receive immediate, actionable warnings when:
- **Assumption loops** begin forming ("The issue is likely..." patterns)
- **Code duplication** attempts occur (unnecessary recreation of existing functionality)
- **Massive code changes** happen without explicit request (>50 deletions, <10 additions)
- **Literal newline injection** appears (`"\\n"` strings in code)
- **Repetitive fixing attempts** indicate debugging loops
- **Temporary bypasses** suggest architectural shortcuts

## Impact Goals
- **Reduce wasted time** from hallucination-induced loops by 80%
- **Increase awareness** of Claude Code failure patterns through user education
- **Enable proactive intervention** rather than reactive cleanup
- **Maintain development flow** with configurable, non-blocking notifications
- **Achieve >90% detection accuracy** with <10% false positive rate
- **Deliver warnings within 30 seconds** of pattern occurrence

## Implementation Philosophy
- **Rust-based service** for performance, safety, and cross-platform compatibility
- **Hook-driven integration** leveraging Claude Code's existing extension points
- **File-based configuration** for user preferences and pattern thresholds
- **Sliding window counters** for time-based threshold management
- **Platform-native notifications** with fallback to terminal alerts