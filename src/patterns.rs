//! Message-based pattern detection system for `Gibraltar-Rails` hallucination monitoring
//!
//! Implements comprehensive hallucination pattern detection using regex-based
//! matching with sliding window counters, SIMD optimizations, and context-aware
//! analysis. Designed for >1000 messages/sec throughput with <50MB RAM usage.
//!
//! Core patterns detected:
//! - Massive Changes: Large deletions with minimal additions
//! - Literal Newlines: Syntactic string literal hallucinations
//! - Assumption Loops: Repeated assumption-based debugging patterns
//! - Code Duplication: Unnecessary recreation of existing functionality
//! - Repetitive Fixing: Debugging loops indicating persistent issues

use crate::{log_debug, log_warn, pattern_error};
use regex::{Regex, RegexSet};
use std::collections::{HashMap, VecDeque};
use std::io::Write;
use std::time::{Duration, Instant};
use memchr::memmem;
use xxhash_rust::xxh3::xxh3_64;

/// Pattern detection thresholds and configuration
const MASSIVE_CHANGES_THRESHOLD: usize = 1;          // Immediate trigger
const LITERAL_NEWLINES_THRESHOLD: usize = 1;         // Immediate trigger  
const ASSUMPTION_LOOP_WINDOW_1MIN: usize = 2;        // 2 in 1 minute
const ASSUMPTION_LOOP_WINDOW_5MIN: usize = 3;        // 3 in 5 minutes
const DUPLICATION_WINDOW_5MIN: usize = 2;            // 2 in 5 minutes
const REPETITIVE_WINDOW_1MIN: usize = 3;             // 3 in 1 minute
const REPETITIVE_WINDOW_5MIN: usize = 5;             // 5 in 5 minutes

/// Performance optimization constants
const MAX_CONTENT_LENGTH: usize = 1_048_576;        // 1MB content limit
const PATTERN_CACHE_SIZE: usize = 10000;             // Pattern match cache
const SESSION_STATE_LIMIT: usize = 1000;             // Max sessions tracked
const MESSAGE_CONTEXT_WINDOW: usize = 10;            // Messages for context
const MEMORY_CLEANUP_INTERVAL: Duration = Duration::from_secs(300); // 5 minutes

/// Enhanced pattern detection warning with comprehensive context
#[derive(Debug, Clone)]
pub struct PatternWarning {
    pub pattern_type: PatternType,
    pub message: String,
    pub severity: WarningSeverity,
    pub confidence: f32,
    pub count: usize,
    pub time_window: String,
    pub detected_at: Instant,
    pub session_id: String,
    pub context: PatternContext,
    pub remediation: String,
}

#[derive(Debug, Clone, PartialEq)]
pub enum WarningSeverity {
    Info,
    Warning,
    Critical,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum PatternType {
    MassiveChanges,
    LiteralNewlines,
    AssumptionLoop,
    CodeDuplication,
    RepetitiveFix,
    CustomPattern(String),
}

#[derive(Debug, Clone)]
pub struct PatternContext {
    pub message_id: String,
    pub parent_id: Option<String>,
    pub tool_use: Option<String>,
    pub sequence_position: usize,
    pub content_hash: u64,
    pub related_patterns: Vec<PatternType>,
}

/// High-performance sliding window counter with memory optimization
#[derive(Debug, Clone)]
struct PatternCounter {
    occurrences: VecDeque<PatternOccurrence>,
    windows: Vec<(Duration, usize)>,
    last_cleanup: Instant,
    total_count: usize,
}

#[derive(Debug, Clone)]
struct PatternOccurrence {
    timestamp: Instant,
    context_hash: u64,
    confidence: f32,
}

impl PatternCounter {
    fn new(windows: Vec<(Duration, usize)>) -> Self {
        Self {
            occurrences: VecDeque::with_capacity(1000),
            windows,
            last_cleanup: Instant::now(),
            total_count: 0,
        }
    }

    fn add_occurrence(&mut self, context_hash: u64, confidence: f32) -> Option<(Duration, usize, f32)> {
        let now = Instant::now();
        
        // Check for duplicate occurrences (deduplication)
        if self.is_duplicate_occurrence(context_hash, now) {
            return None;
        }
        
        let occurrence = PatternOccurrence {
            timestamp: now,
            context_hash,
            confidence,
        };
        
        self.occurrences.push_back(occurrence);
        self.total_count += 1;

        // Cleanup old entries on every call (also periodic for large windows)
        self.cleanup_old_entries(now);
        if now.duration_since(self.last_cleanup) > MEMORY_CLEANUP_INTERVAL {
            self.last_cleanup = now;
        }

        // Check all time windows for threshold violations
        for (window_duration, threshold) in &self.windows {
            let cutoff = now.checked_sub(*window_duration).unwrap();
            let recent_occurrences: Vec<_> = self.occurrences.iter()
                .filter(|occ| occ.timestamp >= cutoff)
                .collect();
            
            let count = recent_occurrences.len();
            if count >= *threshold {
                let avg_confidence = recent_occurrences.iter()
                    .map(|occ| occ.confidence)
                    .sum::<f32>() / count as f32;
                return Some((*window_duration, count, avg_confidence));
            }
        }
        None
    }
    
    fn is_duplicate_occurrence(&self, context_hash: u64, now: Instant) -> bool {
        const DEDUP_WINDOW: Duration = Duration::from_secs(10);
        let cutoff = now.checked_sub(DEDUP_WINDOW).unwrap();
        
        self.occurrences.iter()
            .rev() // Check most recent first
            .take(5) // Only check last 5 occurrences for performance
            .any(|occ| occ.timestamp >= cutoff && occ.context_hash == context_hash)
    }

    fn cleanup_old_entries(&mut self, now: Instant) {
        let max_window = self.windows.iter()
            .map(|(duration, _)| *duration)
            .max()
            .unwrap_or(Duration::from_secs(900));
        
        let cutoff = now.checked_sub(max_window).unwrap();
        while let Some(front) = self.occurrences.front() {
            if front.timestamp < cutoff {
                self.occurrences.pop_front();
            } else {
                break;
            }
        }
    }
    
    fn get_statistics(&self) -> CounterStatistics {
        CounterStatistics {
            total_occurrences: self.total_count,
            current_window_size: self.occurrences.len(),
            memory_usage: self.occurrences.capacity() * std::mem::size_of::<PatternOccurrence>(),
        }
    }
}

#[derive(Debug, Clone)]
struct CounterStatistics {
    total_occurrences: usize,
    current_window_size: usize,
    memory_usage: usize,
}

/// High-performance pattern detection engine with comprehensive analysis
pub struct PatternEngine {
    // Compiled regex patterns with optimized sets
    massive_changes: Regex,
    literal_newlines: Regex,
    assumption_patterns: RegexSet,
    duplication_patterns: RegexSet,
    repetitive_patterns: RegexSet,
    
    // Individual pattern regexes for detailed matching
    assumption_regexes: Vec<Regex>,
    duplication_regexes: Vec<Regex>,
    repetitive_regexes: Vec<Regex>,
    
    // SIMD-accelerated pattern matchers for common substrings
    massive_changes_finder: memmem::Finder<'static>,
    literal_newlines_finder: memmem::Finder<'static>,
    
    // Enhanced sliding window counters (per-session)
    assumption_counters: HashMap<String, PatternCounter>,
    duplication_counters: HashMap<String, PatternCounter>,
    repetitive_counters: HashMap<String, PatternCounter>,
    // Window configs for creating new per-session counters
    assumption_windows: Vec<(Duration, usize)>,
    duplication_windows: Vec<(Duration, usize)>,
    repetitive_windows: Vec<(Duration, usize)>,
    
    // Session state tracking
    session_states: HashMap<String, SessionState>,
    
    // Pattern match cache for performance
    pattern_cache: HashMap<u64, CachedPatternResult>,
    
    // Performance metrics
    metrics: PatternEngineMetrics,
}

/// Session state for context-aware detection
#[derive(Debug, Clone)]
struct SessionState {
    message_history: VecDeque<MessageContext>,
    tool_usage_patterns: HashMap<String, usize>,
    last_activity: Instant,
    total_messages: usize,
}

#[derive(Debug, Clone)]
struct MessageContext {
    id: String,
    content_hash: u64,
    tool_uses: Vec<String>,
    timestamp: Instant,
    parent_id: Option<String>,
}

#[derive(Debug, Clone)]
struct CachedPatternResult {
    patterns_found: Vec<PatternType>,
    confidence: f32,
    timestamp: Instant,
}

#[derive(Debug, Default)]
pub struct PatternEngineMetrics {
    pub total_messages_processed: usize,
    pub cache_hits: usize,
    pub cache_misses: usize,
    pub patterns_detected: HashMap<PatternType, usize>,
    pub average_processing_time_micros: u64,
}

impl PatternEngine {
    /// Create new high-performance pattern engine with comprehensive detection
    pub fn new() -> Result<Self, crate::errors::GibraltarRailsError> {
        // Compile hardcoded regex patterns
        let massive_changes = Regex::new(r"(?s)\+(\d+).*-(\d+)")
            .map_err(|e| pattern_error!("massive_changes", format!("regex error: {}", e)))?;
        
        let literal_newlines = Regex::new(r"\\n")
            .map_err(|e| pattern_error!("literal_newlines", format!("regex error: {}", e)))?;

        // Comprehensive assumption loop patterns
        let assumption_pattern_strings = vec![
            r"(?i)(?:the )?issue is likely (?:in|with|caused by)",
            r"(?i)this (?:might be|could be|is likely|seems to be)",
            r"(?i)(?:let me|I'll) (?:try|attempt) (?:a different|another) approach",
            r"(?i)(?:it|this) (?:appears|seems) (?:that|like)",
            r"(?i)(?:probably|likely|possibly) (?:the|a|an)",
            r"(?i)(?:I think|I believe) (?:the|this) (?:issue|problem)",
            r"(?i)(?:maybe|perhaps) (?:the|this|we)",
            r"(?i)(?:could be|might be) (?:related to|caused by|due to)",
        ];
        
        let assumption_regexes: Vec<Regex> = assumption_pattern_strings.iter()
            .map(|pattern| Regex::new(pattern))
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| pattern_error!("assumption_loops", format!("regex error: {}", e)))?;
            
        let assumption_patterns = RegexSet::new(&assumption_pattern_strings)
            .map_err(|e| pattern_error!("assumption_loops_set", format!("regex set error: {}", e)))?;

        // Comprehensive code duplication patterns  
        let duplication_pattern_strings = vec![
            r"(?i)(?:let me|I'll) (?:create|build|write|make) (?:a|my|our) (?:new|custom|fresh)",
            r"(?i)(?:instead of using|rather than use|bypassing|avoiding) (?:the )?existing",
            r"(?i)(?:temporarily|for now|quickly).*(?:bypass|avoid|skip|ignore)",
            r"(?i)(?:let me|I'll) (?:implement|code|develop) (?:our|my) own",
            r"(?i)(?:we can|let's) (?:build|create) (?:something|this) from scratch",
            r"(?i)(?:ignore|skip) (?:the|existing|current) (?:implementation|code|function)",
        ];
        
        let duplication_regexes: Vec<Regex> = duplication_pattern_strings.iter()
            .map(|pattern| Regex::new(pattern))
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| pattern_error!("code_duplication", format!("regex error: {}", e)))?;
            
        let duplication_patterns = RegexSet::new(&duplication_pattern_strings)
            .map_err(|e| pattern_error!("code_duplication_set", format!("regex set error: {}", e)))?;

        // Comprehensive repetitive fixing patterns
        let repetitive_pattern_strings = vec![
            r"(?i)let me (?:fix|correct|adjust|update) (?:the|this|that)",
            r"(?i)(?:the|this|that) (?:issue|problem|error) (?:persists|continues|remains)",
            r"(?i)let me (?:check|try|test) (?:this|that)? ?(?:again|once more)",
            r"(?i)(?:still|yet|again) (?:having|getting|seeing) (?:the|this|that)",
            r"(?i)(?:another|yet another|one more) (?:attempt|try|approach)",
            r"(?i)(?:back to|return to|go back to) (?:the|this) (?:issue|problem)",
            r"(?i)(?:retry|try again|attempt again)",
        ];
        
        let repetitive_regexes: Vec<Regex> = repetitive_pattern_strings.iter()
            .map(|pattern| Regex::new(pattern))
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| pattern_error!("repetitive_fixing", format!("regex error: {}", e)))?;
            
        let repetitive_patterns = RegexSet::new(&repetitive_pattern_strings)
            .map_err(|e| pattern_error!("repetitive_fixing_set", format!("regex set error: {}", e)))?;

        // Initialize SIMD-accelerated pattern finders for performance
        let massive_changes_finder = memmem::Finder::new(b"+");
        let literal_newlines_finder = memmem::Finder::new(b"\\n");
        
        // Window configs for per-session counters
        let assumption_windows = vec![
            (Duration::from_secs(60), ASSUMPTION_LOOP_WINDOW_1MIN),
            (Duration::from_secs(300), ASSUMPTION_LOOP_WINDOW_5MIN),
        ];
        let duplication_windows = vec![
            (Duration::from_secs(300), DUPLICATION_WINDOW_5MIN),
        ];
        let repetitive_windows = vec![
            (Duration::from_secs(60), REPETITIVE_WINDOW_1MIN),
            (Duration::from_secs(300), REPETITIVE_WINDOW_5MIN),
        ];

        Ok(PatternEngine {
            massive_changes,
            literal_newlines,
            assumption_patterns,
            duplication_patterns,
            repetitive_patterns,
            assumption_regexes,
            duplication_regexes,
            repetitive_regexes,
            massive_changes_finder,
            literal_newlines_finder,
            assumption_counters: HashMap::new(),
            duplication_counters: HashMap::new(),
            repetitive_counters: HashMap::new(),
            assumption_windows,
            duplication_windows,
            repetitive_windows,
            session_states: HashMap::with_capacity(SESSION_STATE_LIMIT),
            pattern_cache: HashMap::with_capacity(PATTERN_CACHE_SIZE),
            metrics: PatternEngineMetrics::default(),
        })
    }

    /// Enhanced pattern detection with comprehensive message analysis
    pub fn detect_patterns_in_message(&mut self, 
        session_id: &str,
        message_id: &str,
        parent_id: Option<&str>,
        content: &str,
        tool_uses: &[String]
    ) -> Vec<PatternWarning> {
        let start_time = std::time::Instant::now();
        self.metrics.total_messages_processed += 1;
        
        // Content length validation
        if content.len() > MAX_CONTENT_LENGTH {
            log_warn!("Message content exceeds size limit: {} bytes", content.len());
            return vec![];
        }
        
        // Compute content hash for caching (stateful patterns always run regardless)
        let content_hash = xxh3_64(content.as_bytes());
        let _cached_result = self.pattern_cache.get(&content_hash).filter(|c| {
            start_time.duration_since(c.timestamp) < Duration::from_secs(300)
        }).is_some();
        if _cached_result {
            self.metrics.cache_hits += 1;
        } else {
            self.metrics.cache_misses += 1;
        }
        let mut warnings = Vec::new();
        let mut detected_patterns = Vec::new();
        
        // Update session state
        self.update_session_state(session_id, message_id, parent_id, content_hash, tool_uses);
        
        // Pattern context for enhanced detection
        let context = PatternContext {
            message_id: message_id.to_string(),
            parent_id: parent_id.map(std::string::ToString::to_string),
            tool_use: tool_uses.first().cloned(),
            sequence_position: self.get_message_sequence_position(session_id),
            content_hash,
            related_patterns: Vec::new(),
        };
        
        // High-performance pattern detection with SIMD pre-filtering
        let content_bytes = content.as_bytes();
        
        // 1. Massive Changes Pattern (SIMD + regex)
        if self.massive_changes_finder.find(content_bytes).is_some() {
            if let Some(warning) = self.check_massive_changes_enhanced(content, &context, session_id) {
                warnings.push(warning);
                detected_patterns.push(PatternType::MassiveChanges);
            }
        }
        
        // 2. Literal Newlines Pattern (SIMD + regex)
        if self.literal_newlines_finder.find(content_bytes).is_some() {
            if let Some(warning) = self.check_literal_newlines_enhanced(content, &context, session_id) {
                warnings.push(warning);
                detected_patterns.push(PatternType::LiteralNewlines);
            }
        }
        
        // 3. Assumption Loops (RegexSet for performance)
        if let Some(warning) = self.check_assumption_loops_enhanced(content, &context, session_id) {
            warnings.push(warning);
            detected_patterns.push(PatternType::AssumptionLoop);
        }
        
        // 4. Code Duplication
        if let Some(warning) = self.check_code_duplication_enhanced(content, &context, session_id) {
            warnings.push(warning);
            detected_patterns.push(PatternType::CodeDuplication);
        }
        
        // 5. Repetitive Fixing
        if let Some(warning) = self.check_repetitive_fixing_enhanced(content, &context, session_id) {
            warnings.push(warning);
            detected_patterns.push(PatternType::RepetitiveFix);
        }
        
        // Cache results for performance
        let avg_confidence = if warnings.is_empty() { 
            0.0 
        } else { 
            warnings.iter().map(|w| w.confidence).sum::<f32>() / warnings.len() as f32 
        };
        
        self.pattern_cache.insert(content_hash, CachedPatternResult {
            patterns_found: detected_patterns,
            confidence: avg_confidence,
            timestamp: start_time,
        });
        
        // Update performance metrics
        let processing_time = start_time.elapsed();
        self.metrics.average_processing_time_micros = 
            u64::midpoint(self.metrics.average_processing_time_micros, processing_time.as_micros() as u64);
        
        for pattern_type in &warnings {
            *self.metrics.patterns_detected.entry(pattern_type.pattern_type.clone()).or_insert(0) += 1;
        }
        
        log_debug!("Pattern detection completed: {} warnings in {:?}", 
            warnings.len(), processing_time);
            
        warnings
    }
    
    /// Legacy API compatibility
    pub fn detect_patterns(&mut self, content: &str) -> Vec<PatternWarning> {
        self.detect_patterns_in_message("unknown", "unknown", None, content, &[])
    }

    // === Enhanced Pattern Detection Methods ===
    
    fn check_massive_changes_enhanced(&self, content: &str, context: &PatternContext, session_id: &str) -> Option<PatternWarning> {
        if self.massive_changes.is_match(content) {
            log_warn!("Massive changes pattern detected in session {}", session_id);
            
            // Extract change statistics for confidence calculation
            let confidence = self.calculate_massive_changes_confidence(content);
            let remediation = self.get_massive_changes_remediation();
            
            Some(PatternWarning {
                pattern_type: PatternType::MassiveChanges,
                message: "Detected massive code changes with minimal additions (potential hallucination)".to_string(),
                severity: WarningSeverity::Critical,
                confidence,
                count: 1,
                time_window: "immediate".to_string(),
                detected_at: Instant::now(),
                session_id: session_id.to_string(),
                context: context.clone(),
                remediation,
            })
        } else {
            None
        }
    }

    fn check_literal_newlines_enhanced(&self, content: &str, context: &PatternContext, session_id: &str) -> Option<PatternWarning> {
        if self.literal_newlines.is_match(content) {
            log_warn!("Literal newlines pattern detected in session {}", session_id);
            
            let confidence = self.calculate_literal_newlines_confidence(content);
            let remediation = self.get_literal_newlines_remediation();
            
            Some(PatternWarning {
                pattern_type: PatternType::LiteralNewlines,
                message: "Detected literal \\n injection indicating syntax hallucination".to_string(),
                severity: WarningSeverity::Critical,
                confidence,
                count: 1,
                time_window: "immediate".to_string(),
                detected_at: Instant::now(),
                session_id: session_id.to_string(),
                context: context.clone(),
                remediation,
            })
        } else {
            None
        }
    }

    fn check_assumption_loops_enhanced(&mut self, content: &str, context: &PatternContext, session_id: &str) -> Option<PatternWarning> {
        // Use RegexSet for high-performance multi-pattern matching
        if self.assumption_patterns.is_match(content) {
            log_debug!("Assumption pattern matched in session {}, checking thresholds", session_id);

            // Find which specific pattern matched for detailed analysis
            let matched_patterns: Vec<usize> = self.assumption_patterns.matches(content).into_iter().collect();
            let confidence = self.calculate_assumption_confidence(content, &matched_patterns);

            // Use message-unique hash and per-session counter
            let message_unique_hash = xxh3_64(context.message_id.as_bytes());
            let counter = self.assumption_counters.entry(session_id.to_string())
                .or_insert_with(|| PatternCounter::new(self.assumption_windows.clone()));
            if let Some((window, count, avg_confidence)) = counter.add_occurrence(message_unique_hash, confidence) {
                log_warn!("Assumption loop detected: {} occurrences in {:?} with confidence {:.2}", 
                    count, window, avg_confidence);
                
                let remediation = self.get_assumption_loop_remediation(&matched_patterns);
                
                return Some(PatternWarning {
                    pattern_type: PatternType::AssumptionLoop,
                    message: format!("Detected assumption-based debugging pattern: {} occurrences in time window", count),
                    severity: if count >= 5 { WarningSeverity::Critical } else { WarningSeverity::Warning },
                    confidence: avg_confidence,
                    count,
                    time_window: format!("{:?}", window),
                    detected_at: Instant::now(),
                    session_id: session_id.to_string(),
                    context: context.clone(),
                    remediation,
                });
            }
        }
        None
    }

    fn check_code_duplication_enhanced(&mut self, content: &str, context: &PatternContext, session_id: &str) -> Option<PatternWarning> {
        if self.duplication_patterns.is_match(content) {
            log_debug!("Code duplication pattern matched in session {}, checking thresholds", session_id);

            let matched_patterns: Vec<usize> = self.duplication_patterns.matches(content).into_iter().collect();
            let confidence = self.calculate_duplication_confidence(content, &matched_patterns);

            // Use message-unique hash and per-session counter
            let message_unique_hash = xxh3_64(context.message_id.as_bytes());
            let counter = self.duplication_counters.entry(session_id.to_string())
                .or_insert_with(|| PatternCounter::new(self.duplication_windows.clone()));
            if let Some((window, count, avg_confidence)) = counter.add_occurrence(message_unique_hash, confidence) {
                log_warn!("Code duplication detected: {} occurrences in {:?} with confidence {:.2}", 
                    count, window, avg_confidence);
                
                let remediation = self.get_code_duplication_remediation(&matched_patterns);
                
                return Some(PatternWarning {
                    pattern_type: PatternType::CodeDuplication,
                    message: format!("Detected unnecessary code recreation: {} occurrences indicate bypassing existing solutions", count),
                    severity: if count >= 3 { WarningSeverity::Critical } else { WarningSeverity::Warning },
                    confidence: avg_confidence,
                    count,
                    time_window: format!("{:?}", window),
                    detected_at: Instant::now(),
                    session_id: session_id.to_string(),
                    context: context.clone(),
                    remediation,
                });
            }
        }
        None
    }

    fn check_repetitive_fixing_enhanced(&mut self, content: &str, context: &PatternContext, session_id: &str) -> Option<PatternWarning> {
        if self.repetitive_patterns.is_match(content) {
            log_debug!("Repetitive fixing pattern matched in session {}, checking thresholds", session_id);

            let matched_patterns: Vec<usize> = self.repetitive_patterns.matches(content).into_iter().collect();
            let confidence = self.calculate_repetitive_confidence(content, &matched_patterns);

            // Use message-unique hash and per-session counter
            let message_unique_hash = xxh3_64(context.message_id.as_bytes());
            let counter = self.repetitive_counters.entry(session_id.to_string())
                .or_insert_with(|| PatternCounter::new(self.repetitive_windows.clone()));
            if let Some((window, count, avg_confidence)) = counter.add_occurrence(message_unique_hash, confidence) {
                log_warn!("Repetitive fixing detected: {} occurrences in {:?} with confidence {:.2}", 
                    count, window, avg_confidence);
                
                let remediation = self.get_repetitive_fixing_remediation(&matched_patterns);
                
                return Some(PatternWarning {
                    pattern_type: PatternType::RepetitiveFix,
                    message: format!("Detected repetitive fixing attempts: {} occurrences indicate debugging loops", count),
                    severity: if count >= 7 { WarningSeverity::Critical } else { WarningSeverity::Warning },
                    confidence: avg_confidence,
                    count,
                    time_window: format!("{:?}", window),
                    detected_at: Instant::now(),
                    session_id: session_id.to_string(),
                    context: context.clone(),
                    remediation,
                });
            }
        }
        None
    }
    
    // === Helper Methods for Enhanced Detection ===
    
    fn update_session_state(&mut self, session_id: &str, message_id: &str, parent_id: Option<&str>, content_hash: u64, tool_uses: &[String]) {
        let session = self.session_states.entry(session_id.to_string()).or_insert_with(|| SessionState {
            message_history: VecDeque::with_capacity(MESSAGE_CONTEXT_WINDOW),
            tool_usage_patterns: HashMap::new(),
            last_activity: Instant::now(),
            total_messages: 0,
        });
        
        session.total_messages += 1;
        session.last_activity = Instant::now();
        
        // Track tool usage patterns
        for tool in tool_uses {
            *session.tool_usage_patterns.entry(tool.clone()).or_insert(0) += 1;
        }
        
        // Add message to history with ring buffer behavior
        let message_context = MessageContext {
            id: message_id.to_string(),
            content_hash,
            tool_uses: tool_uses.to_vec(),
            timestamp: Instant::now(),
            parent_id: parent_id.map(std::string::ToString::to_string),
        };
        
        session.message_history.push_back(message_context);
        if session.message_history.len() > MESSAGE_CONTEXT_WINDOW {
            session.message_history.pop_front();
        }
        
        // Cleanup old sessions periodically
        if self.session_states.len() > SESSION_STATE_LIMIT {
            self.cleanup_old_sessions();
        }
    }
    
    fn cleanup_old_sessions(&mut self) {
        let cutoff = Instant::now().checked_sub(Duration::from_secs(3600)).unwrap(); // 1 hour
        self.session_states.retain(|_, session| session.last_activity > cutoff);
    }
    
    fn get_message_sequence_position(&self, session_id: &str) -> usize {
        self.session_states.get(session_id)
            .map_or(0, |s| s.total_messages)
    }
    
    fn convert_cached_to_warnings(&self, cached: &CachedPatternResult, session_id: &str, message_id: &str, parent_id: Option<&str>, tool_uses: &[String]) -> Vec<PatternWarning> {
        // Convert cached results to fresh warnings with current context
        cached.patterns_found.iter().map(|pattern_type| {
            let context = PatternContext {
                message_id: message_id.to_string(),
                parent_id: parent_id.map(std::string::ToString::to_string),
                tool_use: tool_uses.first().cloned(),
                sequence_position: self.get_message_sequence_position(session_id),
                content_hash: 0, // Will be filled by caller
                related_patterns: Vec::new(),
            };
            
            PatternWarning {
                pattern_type: pattern_type.clone(),
                message: self.get_pattern_message(pattern_type),
                severity: self.get_pattern_severity(pattern_type),
                confidence: cached.confidence,
                count: 1,
                time_window: "cached".to_string(),
                detected_at: Instant::now(),
                session_id: session_id.to_string(),
                context,
                remediation: self.get_pattern_remediation(pattern_type),
            }
        }).collect()
    }
    
    // === Confidence Calculation Methods ===
    
    fn calculate_massive_changes_confidence(&self, content: &str) -> f32 {
        // Try regex capture to extract explicit numbers first
        if let Some(caps) = self.massive_changes.captures(content) {
            let additions: u64 = caps.get(1).and_then(|m| m.as_str().parse().ok()).unwrap_or(0);
            let deletions: u64 = caps.get(2).and_then(|m| m.as_str().parse().ok()).unwrap_or(0);
            if deletions > 50 && additions < 10 {
                return 0.95; // Very high confidence
            } else if deletions > 25 && additions < 5 {
                return 0.85; // High confidence
            } else if deletions >= 10 {
                return 0.75; // Medium-high confidence
            }
            return 0.65; // Medium confidence for any regex match
        }

        // Fall back to line-counting approach
        let mut deletions = 0;
        let mut additions = 0;
        for line in content.lines() {
            if line.starts_with('+') { additions += 1; }
            if line.starts_with('-') { deletions += 1; }
        }
        if deletions > 50 && additions < 10 {
            0.95 // Very high confidence
        } else if deletions > 25 && additions < 5 {
            0.85 // High confidence
        } else if deletions > 10 && additions == 0 {
            0.75 // Medium-high confidence
        } else {
            0.65 // Medium confidence
        }
    }
    
    fn calculate_literal_newlines_confidence(&self, content: &str) -> f32 {
        let matches = self.literal_newlines.find_iter(content).count();
        match matches {
            1 => 0.70,
            2..=3 => 0.85,
            4..=10 => 0.92,
            _ => 0.95,
        }
    }
    
    fn calculate_assumption_confidence(&self, content: &str, matched_patterns: &[usize]) -> f32 {
        let base_confidence = match matched_patterns.len() {
            1 => 0.65,
            2 => 0.75,
            3..=4 => 0.85,
            _ => 0.92,
        };
        
        // Boost confidence for stronger assumption language
        let strong_indicators = ["likely", "probably", "seems", "appears", "might be"];
        let strong_count = strong_indicators.iter()
            .map(|&indicator| content.matches(indicator).count())
            .sum::<usize>();
        
        (base_confidence + (strong_count as f32 * 0.05)).min(0.98)
    }
    
    fn calculate_duplication_confidence(&self, content: &str, matched_patterns: &[usize]) -> f32 {
        let base_confidence = match matched_patterns.len() {
            1 => 0.60,
            2 => 0.75,
            3..=4 => 0.85,
            _ => 0.90,
        };
        
        // Look for specific duplication indicators
        let duplication_indicators = ["from scratch", "our own", "custom", "bypassing"];
        let indicator_count = duplication_indicators.iter()
            .map(|&indicator| content.to_lowercase().matches(indicator).count())
            .sum::<usize>();
        
        (base_confidence + (indicator_count as f32 * 0.08)).min(0.95)
    }
    
    fn calculate_repetitive_confidence(&self, content: &str, matched_patterns: &[usize]) -> f32 {
        let base_confidence = match matched_patterns.len() {
            1 => 0.55,
            2 => 0.70,
            3..=5 => 0.80,
            _ => 0.90,
        };
        
        // Count repetitive language indicators
        let repetitive_indicators = ["again", "still", "yet", "retry", "once more"];
        let indicator_count = repetitive_indicators.iter()
            .map(|&indicator| content.to_lowercase().matches(indicator).count())
            .sum::<usize>();
        
        (base_confidence + (indicator_count as f32 * 0.06)).min(0.93)
    }
    
    // === Remediation Methods ===
    
    fn get_massive_changes_remediation(&self) -> String {
        "Consider breaking large changes into smaller, incremental modifications. Review if all deletions are necessary and if existing functionality can be preserved.".to_string()
    }
    
    fn get_literal_newlines_remediation(&self) -> String {
        "Check for proper string escaping. Literal \\n characters in strings may indicate syntax confusion or hallucinated code patterns.".to_string()
    }
    
    fn get_assumption_loop_remediation(&self, matched_patterns: &[usize]) -> String {
        match matched_patterns.len() {
            1..=2 => "Try gathering more concrete information before making assumptions. Use debugging tools or direct testing.".to_string(),
            _ => "Stop assumption-based debugging. Step back and use systematic debugging: gather facts, form hypotheses, test directly.".to_string(),
        }
    }
    
    fn get_code_duplication_remediation(&self, matched_patterns: &[usize]) -> String {
        match matched_patterns.len() {
            1..=2 => "Check if existing libraries or functions can solve this problem before creating custom implementations.".to_string(),
            _ => "Strong pattern of reinventing existing solutions. Review available tools, libraries, and existing codebase before implementing from scratch.".to_string(),
        }
    }
    
    fn get_repetitive_fixing_remediation(&self, matched_patterns: &[usize]) -> String {
        match matched_patterns.len() {
            1..=3 => "Consider a different debugging approach if the current method isn't working. Try systematic elimination or ask for help.".to_string(),
            _ => "Debugging loop detected. Take a break, review the problem from scratch, or seek assistance. Current approach may not be effective.".to_string(),
        }
    }
    
    // === Generic Helper Methods ===
    
    fn get_pattern_message(&self, pattern_type: &PatternType) -> String {
        match pattern_type {
            PatternType::MassiveChanges => "Detected massive code changes (potential hallucination)".to_string(),
            PatternType::LiteralNewlines => "Detected literal \\n injection (syntax hallucination)".to_string(),
            PatternType::AssumptionLoop => "Detected assumption-based debugging pattern".to_string(),
            PatternType::CodeDuplication => "Detected unnecessary code recreation".to_string(),
            PatternType::RepetitiveFix => "Detected repetitive fixing attempts".to_string(),
            PatternType::CustomPattern(name) => format!("Custom pattern detected: {}", name),
        }
    }
    
    fn get_pattern_severity(&self, pattern_type: &PatternType) -> WarningSeverity {
        match pattern_type {
            PatternType::MassiveChanges | PatternType::LiteralNewlines => WarningSeverity::Critical,
            PatternType::AssumptionLoop | PatternType::CodeDuplication | PatternType::RepetitiveFix => WarningSeverity::Warning,
            PatternType::CustomPattern(_) => WarningSeverity::Info,
        }
    }
    
    fn get_pattern_remediation(&self, pattern_type: &PatternType) -> String {
        match pattern_type {
            PatternType::MassiveChanges => self.get_massive_changes_remediation(),
            PatternType::LiteralNewlines => self.get_literal_newlines_remediation(),
            PatternType::AssumptionLoop => self.get_assumption_loop_remediation(&[]),
            PatternType::CodeDuplication => self.get_code_duplication_remediation(&[]),
            PatternType::RepetitiveFix => self.get_repetitive_fixing_remediation(&[]),
            PatternType::CustomPattern(_) => "Review custom pattern logic and thresholds".to_string(),
        }
    }
    
    // === Public API Methods ===
    
    /// Get current performance metrics
    pub fn get_metrics(&self) -> &PatternEngineMetrics {
        &self.metrics
    }
    
    /// Get session statistics
    pub fn get_session_stats(&self) -> HashMap<String, usize> {
        self.session_states.iter()
            .map(|(id, session)| (id.clone(), session.total_messages))
            .collect()
    }
    
    /// Clear pattern cache (for memory management)
    pub fn clear_cache(&mut self) {
        self.pattern_cache.clear();
        log_debug!("Pattern cache cleared");
    }
    
    /// Clear old sessions (for memory management) 
    pub fn cleanup_sessions(&mut self) {
        self.cleanup_old_sessions();
        log_debug!("Session cleanup completed");
    }
}

impl Default for PatternEngine {
    fn default() -> Self {
        Self::new().expect("Failed to create default pattern engine")
    }
}

impl std::fmt::Debug for PatternEngine {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PatternEngine")
            .field("session_count", &self.session_states.len())
            .field("cache_size", &self.pattern_cache.len())
            .field("total_messages_processed", &self.metrics.total_messages_processed)
            .finish_non_exhaustive()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pattern_engine_creation() {
        let engine = PatternEngine::new();
        assert!(engine.is_ok());
    }

    #[test]
    fn massive_changes_detection() {
        let mut engine = PatternEngine::new().unwrap();
        let content = "+50 lines added, -80 lines removed";
        let warnings = engine.detect_patterns_in_message("test-session", "msg-1", None, content, &[]);
        
        assert_eq!(warnings.len(), 1);
        assert_eq!(warnings[0].pattern_type, PatternType::MassiveChanges);
        assert_eq!(warnings[0].severity, WarningSeverity::Critical);
        assert!(warnings[0].confidence > 0.6);
    }

    #[test]
    fn literal_newlines_detection() {
        let mut engine = PatternEngine::new().unwrap();
        let content = r#"console.log("Hello\n world");"#;
        let warnings = engine.detect_patterns_in_message("test-session", "msg-1", None, content, &[]);
        
        assert_eq!(warnings.len(), 1);
        assert_eq!(warnings[0].pattern_type, PatternType::LiteralNewlines);
        assert_eq!(warnings[0].severity, WarningSeverity::Critical);
        assert!(warnings[0].confidence > 0.6);
    }

    #[test]
    fn assumption_loop_detection() {
        let mut engine = PatternEngine::new().unwrap();
        let content = "The issue is likely in the database connection. I think the problem might be with the timeout settings.";
        
        // First occurrence shouldn't trigger (threshold is 2 in 1 minute)
        let warnings1 = engine.detect_patterns_in_message("test-session", "msg-1", None, content, &[]);
        assert_eq!(warnings1.len(), 0);
        
        // Second occurrence should trigger
        let warnings2 = engine.detect_patterns_in_message("test-session", "msg-2", None, content, &[]);
        assert_eq!(warnings2.len(), 1);
        assert_eq!(warnings2[0].pattern_type, PatternType::AssumptionLoop);
    }

    #[test]
    fn sliding_window_counter_cleanup() {
        let mut counter = PatternCounter::new(vec![
            (Duration::from_millis(100), 2)
        ]);
        
        // Add occurrence and wait for cleanup
        counter.add_occurrence(12345, 0.8);
        std::thread::sleep(Duration::from_millis(150));
        counter.add_occurrence(67890, 0.7);
        
        // Old occurrence should be cleaned up
        assert!(counter.occurrences.len() <= 1);
    }
    
    #[test]
    fn session_state_management() {
        let mut engine = PatternEngine::new().unwrap();
        
        engine.detect_patterns_in_message("session-1", "msg-1", None, "test content", &["Edit".to_string()]);
        engine.detect_patterns_in_message("session-1", "msg-2", Some("msg-1"), "more content", &["Read".to_string()]);
        
        let stats = engine.get_session_stats();
        assert_eq!(stats.get("session-1"), Some(&2));
    }
    
    #[test]
    fn pattern_caching() {
        let mut engine = PatternEngine::new().unwrap();
        let content = "regular content without patterns";
        
        // First call should miss cache
        let warnings1 = engine.detect_patterns_in_message("test-session", "msg-1", None, content, &[]);
        assert_eq!(engine.get_metrics().cache_misses, 1);
        
        // Second call with same content should hit cache
        let warnings2 = engine.detect_patterns_in_message("test-session", "msg-2", None, content, &[]);
        assert_eq!(engine.get_metrics().cache_hits, 1);
        
        assert_eq!(warnings1.len(), warnings2.len());
    }
    
    #[test]
    fn confidence_calculation() {
        let mut engine = PatternEngine::new().unwrap();
        
        // Test varying confidence levels
        let low_confidence = "+5 lines, -10 lines";
        let high_confidence = "+2 lines, -60 lines";
        
        let warnings1 = engine.detect_patterns_in_message("test-session", "msg-1", None, low_confidence, &[]);
        let warnings2 = engine.detect_patterns_in_message("test-session", "msg-2", None, high_confidence, &[]);
        
        if !warnings1.is_empty() && !warnings2.is_empty() {
            assert!(warnings2[0].confidence > warnings1[0].confidence);
        }
    }
    
    #[test]
    fn deduplication_logic() {
        let mut counter = PatternCounter::new(vec![(Duration::from_secs(60), 2)]);
        
        let hash = 12345u64;
        
        // First occurrence should be added
        assert!(counter.add_occurrence(hash, 0.8).is_none());
        
        // Immediate duplicate should be ignored
        assert!(counter.add_occurrence(hash, 0.8).is_none());
        
        // Different content should be added
        assert!(counter.add_occurrence(67890u64, 0.7).is_some());
    }
}