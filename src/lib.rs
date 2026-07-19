//! `Gibraltar-Rails`: Real-time hallucination pattern detection for Claude Code
//!
//! This library provides high-performance pattern detection for identifying Claude Code
//! hallucination patterns in real-time JSONL session data. It's designed for >1000 
//! messages/sec throughput with <50MB RAM usage per session.
//!
//! ## Core Features
//!
//! - **Comprehensive Pattern Detection**: 5 core hallucination patterns plus extensible custom patterns
//! - **High Performance**: SIMD-accelerated pattern matching with zero-copy processing
//! - **Memory Efficient**: Sliding window counters with automatic cleanup and deduplication
//! - **Context Aware**: Session state tracking with message relationship analysis
//! - **Real-time Processing**: <30 second detection latency with streaming integration
//!
//! ## Usage
//!
//! ```rust
//! use gibraltar_rails::patterns::PatternEngine;
//! 
//! let mut engine = PatternEngine::new()?;
//! let warnings = engine.detect_patterns_in_message(
//!     "session-id",
//!     "message-id", 
//!     None,
//!     "The issue is likely in the database connection",
//!     &["Edit".to_string()]
//! );
//! 
//! for warning in warnings {
//!     println!("Pattern: {:?}, Confidence: {:.2}", warning.pattern_type, warning.confidence);
//!     println!("Remediation: {}", warning.remediation);
//! }
//! # Ok::<(), gibraltar_rails::errors::GibraltarRailsError>(())
//! ```

pub mod cli;
pub mod commands;
pub mod config;
pub mod errors;
pub mod patterns;
pub mod logging;
pub mod health;
pub mod resources;
pub mod streaming;
pub mod platform;
pub mod types;

// Re-export commonly used types
pub use errors::{GibraltarRailsError, CliError, Result};
pub use patterns::{PatternEngine, PatternWarning, PatternType, WarningSeverity};
pub use streaming::{
    detector::PatternDetector,
    parser::{SessionEntry, StreamingJsonlParser},
};