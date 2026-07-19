# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## Project Overview

Gibraltar-Rails is a Rust-based monitoring service designed to detect Claude Code hallucination patterns in real-time. The project provides developers with non-intrusive alerts when Claude Code exhibits predictable problematic behaviors like assumption loops, code duplication, and massive unintended changes.

## Current Status

This repository contains comprehensive planning documents:
- `docs/gibraltar-rails_vision.md` - Problem statement and core mission
- `docs/gibraltar-rails_prd_v2.md` - Product requirements and technical specifications
- `docs/gibraltar-rails_v2_implementation_plan.md` - Complete Rust implementation plan

**Ready for implementation.** All planning and architecture documents are finalized and synced.

## Architecture Overview

The Rust-based system has these core components:
- **SessionStart Hook Listener**: Launches per-project monitoring services
- **JSONL File Watcher**: Real-time monitoring using notify crate
- **Pattern Detection Engine**: Regex-based detection with sliding window counters
- **Warning File Writer**: Outputs to `.claude/gibraltar-rails-warnings.json`
- **Configuration Reader**: Loads settings from `.claude/gibraltar-rails-config.json`
- **Hook Integration**: Uses Claude Code's SessionStart and Notification hooks

## Key Design Principles

- **Non-blocking alerts only**: Gibraltar-Rails never interrupts Claude Code execution
- **Developer autonomy**: Users choose to accept or ignore recommendations
- **Local-first tool**: Single developer focused, no team/enterprise scope
- **Event-driven detection**: Stateless approach, fault-tolerant by design
- **Deterministic patterns**: Regex-based detection, not AI interpretation
- **Hook-based integration**: Leverages Claude Code's existing extension points

## Core Hallucination Patterns to Detect

The Rust implementation detects these patterns:
- **Massive Changes**: `r"\+(\d{2,}).*-(\d{2,})"` (>50 deletions, <10 additions)
- **Literal Newlines**: `r#""\\n"(?!["])"#` (syntactic hallucinations)
- **Assumption Loops**: Multiple patterns including `r"(?:the )?issue is likely (?:in|with|caused by)"`
- **Code Duplication**: Patterns detecting unnecessary recreation of existing functionality
- **Repetitive Fixing**: Patterns indicating debugging loops and persistent issues

## Technology Stack (Rust Implementation)

- **Rust**: Core service implementation for performance and safety
- **notify crate**: Cross-platform file system monitoring
- **serde_json**: JSON parsing for configuration and session data
- **regex crate**: Pattern detection engine
- **tokio**: Async runtime for real-time processing
- **Platform-native notifications**: notify-send (Linux), osascript (macOS), Windows APIs

## Development Environment

Development environment setup:
- **Rust toolchain**: Latest stable version
- **Cargo dependencies**: notify, serde_json, regex, tokio
- **Cross-platform testing**: Linux, macOS, Windows compatibility
- **Claude Code integration**: Hook system testing and validation

## Implementation Priority

Implementation is planned in three phases:
1. **Phase 1 (2-3 weeks)**: Core monitoring service with basic pattern detection
2. **Phase 2 (1-2 weeks)**: Claude Code hook integration and user experience
3. **Phase 3 (1-2 weeks)**: Production deployment, optimization, and cross-platform binaries

**Performance Targets**:
- <50MB RAM per monitored session
- <5% CPU usage during active monitoring
- Warnings delivered within 30 seconds
- >90% detection accuracy with <10% false positives