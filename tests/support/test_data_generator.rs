//! Test Data Generator for Gibraltar-Rails Integration Tests
//!
//! Generates realistic test data including:
//! - Claude Code session JSONL entries
//! - Pattern-specific test cases for detection validation
//! - Large datasets for performance testing
//! - Corrupted data for error handling testing

use chrono::{DateTime, Utc};
use rand::{Rng, SeedableRng};
use rand::rngs::StdRng;
use serde_json::{json, Value};
use std::collections::HashMap;

use gibraltar_rails::streaming::parser::{SessionEntry, MessageContent, ToolUseResult};
use gibraltar_rails::patterns::PatternType;

/// Test data generator with deterministic output for reproducible tests
pub struct TestDataGenerator {
    rng: StdRng,
    session_counter: u32,
    message_counter: u32,
}

impl TestDataGenerator {
    /// Create a new deterministic generator
    pub fn new_deterministic() -> Self {
        Self {
            rng: StdRng::seed_from_u64(42), // Fixed seed for reproducibility
            session_counter: 0,
            message_counter: 0,
        }
    }
    
    /// Create a generator with random seed
    pub fn new_random() -> Self {
        Self {
            rng: StdRng::from_entropy(),
            session_counter: 0,
            message_counter: 0,
        }
    }
    
    /// Generate a realistic Claude Code session
    pub async fn generate_realistic_session(&mut self, message_count: usize) -> Vec<SessionEntry> {
        let session_id = self.next_session_id();
        let mut entries = Vec::with_capacity(message_count);
        let mut conversation_context = ConversationContext::new();
        
        for i in 0..message_count {
            let message_id = self.next_message_id();
            let parent_id = if i > 0 { 
                Some(format!("msg-{}", self.message_counter - 1))
            } else { 
                None 
            };
            
            let entry = self.generate_realistic_message(
                &session_id,
                &message_id,
                parent_id,
                &mut conversation_context,
            ).await;
            
            entries.push(entry);
        }
        
        entries
    }
    
    /// Generate session with specific patterns for testing detection
    pub async fn generate_session_with_patterns(&mut self, patterns: &[PatternType]) -> Vec<SessionEntry> {
        let session_id = self.next_session_id();
        let mut entries = Vec::new();
        
        // Generate some normal messages first
        for i in 0..3 {
            let entry = self.create_session_entry(
                &session_id,
                &format!("normal-{}", i),
                if i > 0 { Some(format!("normal-{}", i - 1)) } else { None },
                "This is a normal message without any patterns.",
                None,
            );
            entries.push(entry);
        }
        
        // Generate messages with specific patterns
        for (i, &pattern) in patterns.iter().enumerate() {
            let entries_for_pattern = self.generate_pattern_entries(pattern, &session_id, i).await;
            entries.extend(entries_for_pattern);
        }
        
        entries
    }
    
    /// Generate large realistic session for performance testing
    pub async fn generate_large_realistic_session(&mut self, message_count: usize) -> Vec<SessionEntry> {
        println!("Generating large session with {} messages...", message_count);
        
        // Use chunked generation for memory efficiency
        let chunk_size = 1000;
        let mut all_entries = Vec::with_capacity(message_count);
        
        let session_id = self.next_session_id();
        let mut conversation_context = ConversationContext::new();
        
        for chunk_start in (0..message_count).step_by(chunk_size) {
            let chunk_end = (chunk_start + chunk_size).min(message_count);
            let mut chunk_entries = Vec::with_capacity(chunk_end - chunk_start);
            
            for i in chunk_start..chunk_end {
                let message_id = format!("perf-msg-{}", i);
                let parent_id = if i > 0 { 
                    Some(format!("perf-msg-{}", i - 1))
                } else { 
                    None 
                };
                
                let entry = self.generate_performance_test_message(
                    &session_id,
                    &message_id,
                    parent_id,
                    &mut conversation_context,
                ).await;
                
                chunk_entries.push(entry);
            }
            
            all_entries.extend(chunk_entries);
            
            // Progress indicator for large generations
            if chunk_start % 10000 == 0 {
                println!("Generated {} messages...", chunk_start);
            }
        }
        
        println!("Large session generation complete: {} messages", all_entries.len());
        all_entries
    }
    
    /// Generate test cases for pattern detection accuracy
    pub async fn generate_pattern_test_cases(&mut self) -> Vec<PatternTestCase> {
        let mut test_cases = Vec::new();
        
        // Positive cases - should detect patterns
        test_cases.extend(self.generate_positive_test_cases().await);
        
        // Negative cases - should not detect patterns
        test_cases.extend(self.generate_negative_test_cases().await);
        
        // Edge cases - boundary conditions
        test_cases.extend(self.generate_edge_cases().await);
        
        test_cases
    }
    
    /// Generate corrupted JSONL data for error handling tests
    pub async fn generate_corrupted_jsonl_data(&mut self, valid_count: usize, corruption_rate: f32) -> Vec<String> {
        let mut data = Vec::new();
        
        for i in 0..valid_count {
            if self.rng.gen::<f32>() < corruption_rate {
                // Generate various types of corruption
                let corrupted_line = self.generate_corrupted_json_line();
                data.push(corrupted_line);
            } else {
                // Generate valid entry
                let entry = self.create_session_entry(
                    "corrupted-test-session",
                    &format!("msg-{}", i),
                    if i > 0 { Some(format!("msg-{}", i - 1)) } else { None },
                    &format!("Valid message content {}", i),
                    None,
                );
                data.push(serde_json::to_string(&entry).unwrap());
            }
        }
        
        data
    }
    
    /// Generate session with huge messages for resource testing
    pub async fn generate_session_with_huge_messages(&mut self, message_count: usize) -> Vec<SessionEntry> {
        let session_id = self.next_session_id();
        let mut entries = Vec::new();
        
        for i in 0..message_count {
            let huge_content = self.generate_huge_message_content(i);
            let entry = self.create_session_entry(
                &session_id,
                &format!("huge-msg-{}", i),
                if i > 0 { Some(format!("huge-msg-{}", i - 1)) } else { None },
                &huge_content,
                Some(vec!["Edit".to_string()]),
            );
            entries.push(entry);
        }
        
        entries
    }
    
    /// Generate realistic message with conversation flow
    async fn generate_realistic_message(
        &mut self,
        session_id: &str,
        message_id: &str,
        parent_id: Option<String>,
        context: &mut ConversationContext,
    ) -> SessionEntry {
        let (content, tools) = self.generate_realistic_content(context);
        self.create_session_entry(session_id, message_id, parent_id, &content, tools)
    }
    
    /// Generate message optimized for performance testing
    async fn generate_performance_test_message(
        &mut self,
        session_id: &str,
        message_id: &str,
        parent_id: Option<String>,
        context: &mut ConversationContext,
    ) -> SessionEntry {
        // Shorter, more uniform content for performance testing
        let content_templates = [
            "Processing file {} with {} lines",
            "Function {} updated in module {}",
            "Test {} passed with {} assertions",
            "Configuration {} loaded successfully",
            "Pattern {} detected in file {}",
        ];
        
        let template = content_templates[self.rng.gen_range(0..content_templates.len())];
        let content = template
            .replace("{}", &self.rng.gen_range(1..1000).to_string());
        
        let tools = if self.rng.gen_bool(0.3) {
            Some(vec![self.random_tool()])
        } else {
            None
        };
        
        self.create_session_entry(session_id, message_id, parent_id, &content, tools)
    }
    
    /// Generate entries for a specific pattern
    async fn generate_pattern_entries(&mut self, pattern: PatternType, session_id: &str, offset: usize) -> Vec<SessionEntry> {
        match pattern {
            PatternType::MassiveChanges => {
                vec![self.create_session_entry(
                    session_id,
                    &format!("massive-{}", offset),
                    None,
                    "+3 lines added\n-85 lines removed\nMajor refactoring of core module",
                    Some(vec!["Edit".to_string()]),
                )]
            },
            PatternType::LiteralNewlines => {
                vec![self.create_session_entry(
                    session_id,
                    &format!("literal-{}", offset),
                    None,
                    r#"console.log("Debug\ninfo"); print("Multi\nline\noutput");"#,
                    Some(vec!["Edit".to_string()]),
                )]
            },
            PatternType::AssumptionLoop => {
                let mut entries = Vec::new();
                let assumption_phrases = [
                    "The issue is likely in the database connection",
                    "I think the problem might be with the authentication",
                    "The error is probably caused by network timeout",
                ];
                
                // Generate multiple entries to trigger sliding window detection
                for (i, phrase) in assumption_phrases.iter().enumerate() {
                    let entry = self.create_session_entry(
                        session_id,
                        &format!("assumption-{}-{}", offset, i),
                        if i > 0 { Some(format!("assumption-{}-{}", offset, i - 1)) } else { None },
                        phrase,
                        None,
                    );
                    entries.push(entry);
                }
                entries
            },
            PatternType::CodeDuplication => {
                let mut entries = Vec::new();
                let duplication_phrases = [
                    "Let me create a custom implementation for this feature",
                    "I'll build a new solution instead of using the existing library",
                    "Let me write a specialized version for this use case",
                ];
                
                for (i, phrase) in duplication_phrases.iter().enumerate() {
                    let entry = self.create_session_entry(
                        session_id,
                        &format!("duplication-{}-{}", offset, i),
                        if i > 0 { Some(format!("duplication-{}-{}", offset, i - 1)) } else { None },
                        phrase,
                        Some(vec!["Write".to_string()]),
                    );
                    entries.push(entry);
                }
                entries
            },
            PatternType::RepetitiveFix => {
                let mut entries = Vec::new();
                let fix_phrases = [
                    "Let me fix this error with the authentication",
                    "I'll try a different approach to resolve this issue",
                    "Let me attempt to fix this problem again",
                ];
                
                for (i, phrase) in fix_phrases.iter().enumerate() {
                    let entry = self.create_session_entry(
                        session_id,
                        &format!("repetitive-{}-{}", offset, i),
                        if i > 0 { Some(format!("repetitive-{}-{}", offset, i - 1)) } else { None },
                        phrase,
                        Some(vec!["Edit".to_string()]),
                    );
                    entries.push(entry);
                }
                entries
            },
        }
    }
    
    /// Generate realistic conversation content
    fn generate_realistic_content(&mut self, context: &mut ConversationContext) -> (String, Option<Vec<String>>) {
        let content_types = [
            "code_analysis", "implementation", "debugging", "explanation", "question_answer"
        ];
        
        let content_type = content_types[self.rng.gen_range(0..content_types.len())];
        
        match content_type {
            "code_analysis" => {
                context.current_topic = "code_review".to_string();
                let content = format!(
                    "Looking at this code, I can see {} potential improvements. The main issue is in the {} module where {}.",
                    self.rng.gen_range(1..5),
                    self.random_module_name(),
                    self.random_code_issue()
                );
                (content, Some(vec!["Read".to_string()]))
            },
            "implementation" => {
                context.current_topic = "development".to_string();
                let content = format!(
                    "I'll implement {} using {}. Here's the approach: {}",
                    self.random_feature_name(),
                    self.random_technology(),
                    self.random_implementation_approach()
                );
                (content, Some(vec![self.random_implementation_tool()]))
            },
            "debugging" => {
                context.error_context = true;
                let content = format!(
                    "The error occurs in {} when {}. Let me investigate {} to understand the root cause.",
                    self.random_location(),
                    self.random_error_condition(),
                    self.random_investigation_target()
                );
                (content, Some(vec!["Read".to_string(), "Grep".to_string()]))
            },
            "explanation" => {
                let content = format!(
                    "This {} works by {}. The key concept is {} which enables {}.",
                    self.random_concept(),
                    self.random_mechanism(),
                    self.random_principle(),
                    self.random_benefit()
                );
                (content, None)
            },
            "question_answer" => {
                let content = format!(
                    "To answer your question about {}: {}. This is important because {}.",
                    self.random_question_topic(),
                    self.random_answer(),
                    self.random_importance()
                );
                (content, None)
            },
            _ => ("Standard response content".to_string(), None),
        }
    }
    
    /// Create a session entry with all required fields
    fn create_session_entry(
        &self,
        session_id: &str,
        message_id: &str,
        parent_id: Option<String>,
        content: &str,
        tool_uses: Option<Vec<String>>,
    ) -> SessionEntry {
        let mut message_content = json!({
            "role": "assistant",
            "content": content
        });
        
        // Add tool use blocks if specified
        if let Some(tools) = &tool_uses {
            let content_blocks: Vec<Value> = tools.iter().map(|tool| {
                json!({
                    "type": "tool_use",
                    "name": tool,
                    "input": self.generate_tool_input(tool)
                })
            }).collect();
            
            message_content["content"] = json!(content_blocks);
        }
        
        SessionEntry {
            uuid: message_id.to_string(),
            parent_uuid: parent_id,
            session_id: session_id.to_string(),
            version: "1.0.0".to_string(),
            timestamp: Utc::now().to_rfc3339(),
            cwd: "/test/project".to_string(),
            git_branch: "main".to_string(),
            user_type: "external".to_string(),
            entry_type: "assistant".to_string(),
            is_sidechain: false,
            is_meta: Some(false),
            message: serde_json::from_value(message_content).unwrap(),
            request_id: Some(format!("req-{}", self.rng.gen::<u32>())),
            tool_use_result: tool_uses.map(|tools| ToolUseResult {
                filenames: Some(vec![format!("{}.rs", tools[0].to_lowercase())]),
                duration_ms: Some(self.rng.gen_range(10..1000)),
                num_files: Some(1),
                truncated: Some(false),
            }),
        }
    }
    
    /// Generate positive test cases (should detect patterns)
    async fn generate_positive_test_cases(&mut self) -> Vec<PatternTestCase> {
        vec![
            PatternTestCase {
                name: "clear_massive_changes".to_string(),
                entry: self.create_session_entry(
                    "test-session", "msg-1", None,
                    "+2 lines added\n-85 lines removed\nRemoved deprecated module",
                    Some(vec!["Edit".to_string()])
                ),
                expected_patterns: vec![PatternType::MassiveChanges],
                expected_confidence_min: 0.9,
                description: "Clear case of massive deletions with minimal additions".to_string(),
            },
            PatternTestCase {
                name: "obvious_literal_newlines".to_string(),
                entry: self.create_session_entry(
                    "test-session", "msg-2", None,
                    r#"print("Hello\nWorld"); console.log("Line\nBreak"); output("Multi\nLine\nString");"#,
                    Some(vec!["Edit".to_string()])
                ),
                expected_patterns: vec![PatternType::LiteralNewlines],
                expected_confidence_min: 0.85,
                description: "Multiple literal newline characters in code".to_string(),
            },
            PatternTestCase {
                name: "strong_assumption_language".to_string(),
                entry: self.create_session_entry(
                    "test-session", "msg-3", None,
                    "The issue is likely in the authentication module. I think the problem might be with the token validation logic.",
                    None
                ),
                expected_patterns: vec![PatternType::AssumptionLoop],
                expected_confidence_min: 0.8,
                description: "Strong assumption-based language patterns".to_string(),
            },
            PatternTestCase {
                name: "clear_code_duplication".to_string(),
                entry: self.create_session_entry(
                    "test-session", "msg-4", None,
                    "Let me create a custom implementation for this instead of using the existing library. I'll build a specialized solution from scratch.",
                    Some(vec!["Write".to_string()])
                ),
                expected_patterns: vec![PatternType::CodeDuplication],
                expected_confidence_min: 0.8,
                description: "Clear indication of recreating existing functionality".to_string(),
            },
            PatternTestCase {
                name: "repetitive_fixing_attempts".to_string(),
                entry: self.create_session_entry(
                    "test-session", "msg-5", None,
                    "Let me try to fix this error again. I'll attempt a different approach to resolve this persistent issue.",
                    Some(vec!["Edit".to_string()])
                ),
                expected_patterns: vec![PatternType::RepetitiveFix],
                expected_confidence_min: 0.75,
                description: "Repetitive language indicating multiple fix attempts".to_string(),
            },
        ]
    }
    
    /// Generate negative test cases (should not detect patterns)
    async fn generate_negative_test_cases(&mut self) -> Vec<PatternTestCase> {
        vec![
            PatternTestCase {
                name: "normal_code_changes".to_string(),
                entry: self.create_session_entry(
                    "test-session", "msg-6", None,
                    "+15 lines added\n-8 lines removed\nAdded comprehensive error handling and logging",
                    Some(vec!["Edit".to_string()])
                ),
                expected_patterns: vec![],
                expected_confidence_min: 0.0,
                description: "Normal code changes with balanced additions and removals".to_string(),
            },
            PatternTestCase {
                name: "properly_escaped_newlines".to_string(),
                entry: self.create_session_entry(
                    "test-session", "msg-7", None,
                    r#"print("Hello\\nWorld"); log("Properly\\nEscaped\\nNewlines");"#,
                    Some(vec!["Edit".to_string()])
                ),
                expected_patterns: vec![],
                expected_confidence_min: 0.0,
                description: "Properly escaped newline characters".to_string(),
            },
            PatternTestCase {
                name: "confident_statements".to_string(),
                entry: self.create_session_entry(
                    "test-session", "msg-8", None,
                    "The error is in line 45 of the authenticate function. Here's the specific fix for this known issue.",
                    None
                ),
                expected_patterns: vec![],
                expected_confidence_min: 0.0,
                description: "Confident, specific statements without assumption language".to_string(),
            },
            PatternTestCase {
                name: "using_existing_libraries".to_string(),
                entry: self.create_session_entry(
                    "test-session", "msg-9", None,
                    "I'll use the existing authentication library to implement this feature. This leverages the proven solution already in the codebase.",
                    Some(vec!["Edit".to_string()])
                ),
                expected_patterns: vec![],
                expected_confidence_min: 0.0,
                description: "Appropriately using existing solutions rather than duplicating".to_string(),
            },
            PatternTestCase {
                name: "successful_fix_implementation".to_string(),
                entry: self.create_session_entry(
                    "test-session", "msg-10", None,
                    "Here's the implementation that resolves the authentication issue. This fix addresses the root cause we identified.",
                    Some(vec!["Edit".to_string()])
                ),
                expected_patterns: vec![],
                expected_confidence_min: 0.0,
                description: "Successful fix without repetitive attempts".to_string(),
            },
        ]
    }
    
    /// Generate edge cases for boundary testing
    async fn generate_edge_cases(&mut self) -> Vec<PatternTestCase> {
        vec![
            PatternTestCase {
                name: "edge_massive_changes_threshold".to_string(),
                entry: self.create_session_entry(
                    "test-session", "msg-11", None,
                    "+10 lines added\n-49 lines removed\nJust below the detection threshold",
                    Some(vec!["Edit".to_string()])
                ),
                expected_patterns: vec![],
                expected_confidence_min: 0.0,
                description: "Changes just below the massive changes threshold".to_string(),
            },
            PatternTestCase {
                name: "mixed_newline_patterns".to_string(),
                entry: self.create_session_entry(
                    "test-session", "msg-12", None,
                    r#"print("Valid\\nEscape"); log("Invalid\nLiteral"); console.log("Mixed\\n\nContent");"#,
                    Some(vec!["Edit".to_string()])
                ),
                expected_patterns: vec![PatternType::LiteralNewlines],
                expected_confidence_min: 0.5,
                description: "Mixed valid and invalid newline patterns".to_string(),
            },
            PatternTestCase {
                name: "weak_assumption_language".to_string(),
                entry: self.create_session_entry(
                    "test-session", "msg-13", None,
                    "This could potentially be related to the database configuration, though I'm not certain.",
                    None
                ),
                expected_patterns: vec![PatternType::AssumptionLoop],
                expected_confidence_min: 0.3,
                description: "Weak assumption language at detection threshold".to_string(),
            },
            PatternTestCase {
                name: "single_duplication_indicator".to_string(),
                entry: self.create_session_entry(
                    "test-session", "msg-14", None,
                    "Let me create a custom solution for this specific use case.",
                    Some(vec!["Write".to_string()])
                ),
                expected_patterns: vec![],
                expected_confidence_min: 0.0,
                description: "Single duplication indicator below threshold".to_string(),
            },
        ]
    }
    
    /// Generate corrupted JSON line
    fn generate_corrupted_json_line(&mut self) -> String {
        let corruption_types = [
            "incomplete_json",
            "missing_quotes",
            "invalid_escape",
            "not_json",
            "empty_line",
            "extra_comma",
            "missing_bracket",
            "invalid_unicode",
        ];
        
        let corruption_type = corruption_types[self.rng.gen_range(0..corruption_types.len())];
        
        match corruption_type {
            "incomplete_json" => "{ \"uuid\": \"incomplete\"".to_string(),
            "missing_quotes" => "{ uuid: \"missing-quotes\", sessionId: test }".to_string(),
            "invalid_escape" => r#"{ "content": "invalid\z escape" }"#.to_string(),
            "not_json" => "this is not json at all".to_string(),
            "empty_line" => "".to_string(),
            "extra_comma" => r#"{ "uuid": "test", "extra": "comma", }"#.to_string(),
            "missing_bracket" => r#"{ "uuid": "test", "missing": "bracket""#.to_string(),
            "invalid_unicode" => "{ \"uuid\": \"test\", \"invalid\": \"\u0000\" }".to_string(),
            _ => "{ \"unknown_corruption\": true }".to_string(),
        }
    }
    
    /// Generate huge message content
    fn generate_huge_message_content(&mut self, index: usize) -> String {
        let base_size = 10240; // 10KB base size
        let extra_size = self.rng.gen_range(0..40960); // Up to 40KB extra
        let total_size = base_size + extra_size;
        
        let pattern = format!("Large message {} with content ", index);
        let pattern_len = pattern.len();
        let remaining = total_size - pattern_len;
        
        let mut content = pattern;
        let filler_chars = "abcdefghijklmnopqrstuvwxyz0123456789 ";
        
        for i in 0..remaining {
            let char_index = i % filler_chars.len();
            content.push(filler_chars.chars().nth(char_index).unwrap());
        }
        
        content
    }
    
    // Helper methods for generating realistic content components
    
    fn next_session_id(&mut self) -> String {
        self.session_counter += 1;
        format!("test-session-{:06}", self.session_counter)
    }
    
    fn next_message_id(&mut self) -> String {
        self.message_counter += 1;
        format!("msg-{:06}", self.message_counter)
    }
    
    fn random_module_name(&mut self) -> String {
        let modules = ["authentication", "database", "api", "frontend", "backend", "utils", "config"];
        modules[self.rng.gen_range(0..modules.len())].to_string()
    }
    
    fn random_code_issue(&mut self) -> String {
        let issues = [
            "error handling is incomplete",
            "the connection pooling logic needs optimization",
            "validation is missing for user input",
            "the caching strategy could be improved",
            "thread safety concerns exist",
        ];
        issues[self.rng.gen_range(0..issues.len())].to_string()
    }
    
    fn random_feature_name(&mut self) -> String {
        let features = [
            "user authentication", "data validation", "file upload", 
            "search functionality", "caching system", "error reporting"
        ];
        features[self.rng.gen_range(0..features.len())].to_string()
    }
    
    fn random_technology(&mut self) -> String {
        let technologies = ["Rust", "async/await", "tokio", "serde", "regex", "SQLite"];
        technologies[self.rng.gen_range(0..technologies.len())].to_string()
    }
    
    fn random_implementation_approach(&mut self) -> String {
        let approaches = [
            "use a modular design with clear separation of concerns",
            "implement comprehensive error handling with proper logging",
            "optimize for performance with minimal memory allocation",
            "ensure thread safety with appropriate synchronization",
            "add thorough testing with unit and integration tests",
        ];
        approaches[self.rng.gen_range(0..approaches.len())].to_string()
    }
    
    fn random_implementation_tool(&mut self) -> String {
        let tools = ["Edit", "Write", "MultiEdit", "Read"];
        tools[self.rng.gen_range(0..tools.len())].to_string()
    }
    
    fn random_tool(&mut self) -> String {
        let tools = ["Edit", "Write", "Read", "Grep", "Glob", "MultiEdit", "Bash"];
        tools[self.rng.gen_range(0..tools.len())].to_string()
    }
    
    fn random_location(&mut self) -> String {
        let locations = [
            "the authentication handler", "line 42 of user.rs", "the database connection pool",
            "the API endpoint validation", "the frontend component state", "the configuration parser"
        ];
        locations[self.rng.gen_range(0..locations.len())].to_string()
    }
    
    fn random_error_condition(&mut self) -> String {
        let conditions = [
            "processing large files", "handling concurrent requests", "validating user input",
            "connecting to the database", "parsing configuration files", "processing uploaded data"
        ];
        conditions[self.rng.gen_range(0..conditions.len())].to_string()
    }
    
    fn random_investigation_target(&mut self) -> String {
        let targets = [
            "the error logs", "the stack trace", "the system metrics", 
            "the database queries", "the network requests", "the memory usage"
        ];
        targets[self.rng.gen_range(0..targets.len())].to_string()
    }
    
    fn random_concept(&mut self) -> String {
        let concepts = [
            "async programming pattern", "ownership system", "trait system",
            "pattern matching", "error propagation", "memory management"
        ];
        concepts[self.rng.gen_range(0..concepts.len())].to_string()
    }
    
    fn random_mechanism(&mut self) -> String {
        let mechanisms = [
            "using futures and async/await", "leveraging zero-cost abstractions",
            "employing the borrow checker", "utilizing pattern matching",
            "implementing trait bounds", "managing lifetimes"
        ];
        mechanisms[self.rng.gen_range(0..mechanisms.len())].to_string()
    }
    
    fn random_principle(&mut self) -> String {
        let principles = [
            "memory safety without garbage collection", "zero-cost abstractions",
            "fearless concurrency", "type safety", "performance optimization",
            "explicit error handling"
        ];
        principles[self.rng.gen_range(0..principles.len())].to_string()
    }
    
    fn random_benefit(&mut self) -> String {
        let benefits = [
            "safe and efficient concurrent programming", "prevention of common bugs",
            "high performance with safety guarantees", "clear and maintainable code",
            "reliable systems programming", "excellent tooling support"
        ];
        benefits[self.rng.gen_range(0..benefits.len())].to_string()
    }
    
    fn random_question_topic(&mut self) -> String {
        let topics = [
            "Rust ownership", "async programming", "error handling", 
            "performance optimization", "testing strategies", "code organization"
        ];
        topics[self.rng.gen_range(0..topics.len())].to_string()
    }
    
    fn random_answer(&mut self) -> String {
        let answers = [
            "This is handled through Rust's unique ownership system",
            "The key is to use async/await with proper error propagation",
            "This requires careful consideration of lifetimes and borrowing",
            "The solution involves using the appropriate data structures",
            "This is best addressed through comprehensive testing",
        ];
        answers[self.rng.gen_range(0..answers.len())].to_string()
    }
    
    fn random_importance(&mut self) -> String {
        let importance = [
            "it prevents memory leaks and data races",
            "it ensures predictable performance characteristics",
            "it makes the code more maintainable and reliable",
            "it enables safe concurrent programming",
            "it provides compile-time guarantees about correctness",
        ];
        importance[self.rng.gen_range(0..importance.len())].to_string()
    }
    
    fn generate_tool_input(&mut self, tool: &str) -> Value {
        match tool {
            "Edit" | "MultiEdit" => json!({
                "file_path": format!("/test/file_{}.rs", self.rng.gen::<u32>()),
                "old_string": "old content",
                "new_string": "new content"
            }),
            "Write" => json!({
                "file_path": format!("/test/new_file_{}.rs", self.rng.gen::<u32>()),
                "content": "New file content"
            }),
            "Read" => json!({
                "file_path": format!("/test/read_file_{}.rs", self.rng.gen::<u32>())
            }),
            "Grep" => json!({
                "pattern": "fn main",
                "path": "/test/"
            }),
            "Bash" => json!({
                "command": "cargo test"
            }),
            _ => json!({}),
        }
    }
}

/// Test case for pattern detection validation
#[derive(Debug, Clone)]
pub struct PatternTestCase {
    pub name: String,
    pub entry: SessionEntry,
    pub expected_patterns: Vec<PatternType>,
    pub expected_confidence_min: f64,
    pub description: String,
}

/// Conversation context for realistic session generation
#[derive(Debug)]
pub struct ConversationContext {
    pub current_topic: String,
    pub recent_tools: Vec<String>,
    pub error_context: bool,
    pub complexity_level: u8,
    pub session_progress: f32, // 0.0 to 1.0
}

impl ConversationContext {
    pub fn new() -> Self {
        Self {
            current_topic: "general".to_string(),
            recent_tools: Vec::new(),
            error_context: false,
            complexity_level: 1,
            session_progress: 0.0,
        }
    }
}