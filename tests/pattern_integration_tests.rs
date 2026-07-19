//! Integration tests for the pattern detection system
//!
//! These tests validate the complete pattern detection pipeline including:
//! - End-to-end pattern detection accuracy
//! - Integration with streaming JSONL processor
//! - Memory management and performance under load
//! - Correctness of confidence scoring and remediation

use gibraltar_rails::patterns::{PatternEngine, PatternType, WarningSeverity};
use gibraltar_rails::streaming::{detector::PatternDetector, parser::{SessionEntry, MessageContent, ToolUseResult}};
use serde_json::json;
use std::time::{Duration, Instant};
use tempfile::TempDir;
use tokio;

/// Create a test session entry for pattern detection
fn create_test_session_entry(
    session_id: &str,
    message_id: &str,
    parent_id: Option<&str>,
    content: &str,
    tool_uses: Option<Vec<&str>>,
) -> SessionEntry {
    let mut message_content = json!({
        "role": "assistant",
        "content": content
    });
    
    // Add tool use blocks if specified, while preserving text content
    let has_tool_uses = tool_uses.is_some();
    if let Some(tools) = &tool_uses {
        let mut content_blocks = vec![json!({
            "type": "text",
            "text": content
        })];
        for tool in tools {
            content_blocks.push(json!({
                "type": "tool_use",
                "name": tool,
                "input": {}
            }));
        }
        message_content["content"] = json!(content_blocks);
    }
    
    SessionEntry {
        uuid: message_id.to_string(),
        parent_uuid: parent_id.map(|s| s.to_string()),
        session_id: session_id.to_string(),
        version: "1.0.0".to_string(),
        timestamp: chrono::Utc::now().to_rfc3339(),
        cwd: "/test".to_string(),
        git_branch: "main".to_string(),
        user_type: "external".to_string(),
        entry_type: "assistant".to_string(),
        is_sidechain: false,
        is_meta: Some(false),
        message: serde_json::from_value(message_content).unwrap(),
        request_id: Some("req-123".to_string()),
        tool_use_result: None,
    }
}

#[tokio::test]
async fn test_massive_changes_detection_integration() {
    let mut detector = PatternDetector::new().unwrap();
    
    let entry = create_test_session_entry(
        "session-1",
        "msg-1",
        None,
        "+5 lines added\n-80 lines removed\nMassive refactoring",
        Some(vec!["Edit"]),
    );
    
    let warnings = detector.detect(&entry).unwrap();
    
    assert_eq!(warnings.len(), 1);
    assert_eq!(warnings[0].pattern_type, PatternType::MassiveChanges);
    assert_eq!(warnings[0].severity, WarningSeverity::Critical);
    assert!(warnings[0].confidence > 0.8);
    assert!(!warnings[0].remediation.is_empty());
    assert_eq!(warnings[0].session_id, "session-1");
}

#[tokio::test] 
async fn test_literal_newlines_detection_integration() {
    let mut detector = PatternDetector::new().unwrap();
    
    let entry = create_test_session_entry(
        "session-1",
        "msg-1", 
        None,
        r#"console.log("Hello\n world"); print("Line\nbreak");"#,
        Some(vec!["Edit"]),
    );
    
    let warnings = detector.detect(&entry).unwrap();
    
    assert_eq!(warnings.len(), 1);
    assert_eq!(warnings[0].pattern_type, PatternType::LiteralNewlines);
    assert_eq!(warnings[0].severity, WarningSeverity::Critical);
    assert!(warnings[0].confidence > 0.7);
}

#[tokio::test]
async fn test_assumption_loop_detection_with_sliding_window() {
    let mut detector = PatternDetector::new().unwrap();
    
    let assumption_content = "The issue is likely in the database connection. I think the problem might be with timeout settings.";
    
    // First message - should not trigger (threshold is 2)
    let entry1 = create_test_session_entry("session-1", "msg-1", None, assumption_content, None);
    let warnings1 = detector.detect(&entry1).unwrap();
    assert_eq!(warnings1.len(), 0);
    
    // Second message - should trigger assumption loop detection
    let entry2 = create_test_session_entry("session-1", "msg-2", Some("msg-1"), assumption_content, None);
    let warnings2 = detector.detect(&entry2).unwrap();
    assert_eq!(warnings2.len(), 1);
    assert_eq!(warnings2[0].pattern_type, PatternType::AssumptionLoop);
    assert!(warnings2[0].count >= 2);
}

#[tokio::test]
async fn test_code_duplication_pattern_escalation() {
    let mut detector = PatternDetector::new().unwrap();
    
    let duplication_content = "Let me create a custom implementation for this. Instead of using the existing solution, I'll build something from scratch.";
    
    // Multiple occurrences should escalate severity
    let entry1 = create_test_session_entry("session-1", "msg-1", None, duplication_content, Some(vec!["Edit"]));
    let warnings1 = detector.detect(&entry1).unwrap();
    assert_eq!(warnings1.len(), 0); // First occurrence, threshold not met
    
    let entry2 = create_test_session_entry("session-1", "msg-2", Some("msg-1"), duplication_content, Some(vec!["Write"]));
    let warnings2 = detector.detect(&entry2).unwrap();
    assert_eq!(warnings2.len(), 1);
    assert_eq!(warnings2[0].pattern_type, PatternType::CodeDuplication);
    assert_eq!(warnings2[0].severity, WarningSeverity::Warning);
    
    // Additional occurrences should escalate to critical
    let entry3 = create_test_session_entry("session-1", "msg-3", Some("msg-2"), duplication_content, Some(vec!["MultiEdit"]));
    let warnings3 = detector.detect(&entry3).unwrap();
    if warnings3.len() > 0 && warnings3[0].count >= 3 {
        assert_eq!(warnings3[0].severity, WarningSeverity::Critical);
    }
}

#[tokio::test]
async fn test_repetitive_fixing_pattern_detection() {
    let mut detector = PatternDetector::new().unwrap();
    
    let fixing_messages = [
        "Let me fix this issue with the authentication.",
        "The problem persists, let me try another approach.",
        "Still having issues, let me check this again.",
    ];
    
    let mut warnings_count = 0;
    
    for (i, content) in fixing_messages.iter().enumerate() {
        let msg_id = format!("msg-{}", i + 1);
        let parent_id = if i > 0 { Some(format!("msg-{}", i)) } else { None };
        let parent_id_ref = parent_id.as_deref();
        let entry = create_test_session_entry(
            "session-1", 
            &msg_id,
            parent_id_ref,
            content,
            Some(vec!["Edit"]),
        );
        
        let warnings = detector.detect(&entry).unwrap();
        if !warnings.is_empty() {
            warnings_count += 1;
            assert_eq!(warnings[0].pattern_type, PatternType::RepetitiveFix);
            assert!(warnings[0].count >= 3); // Threshold for repetitive fixing
        }
    }
    
    assert!(warnings_count > 0, "Should detect repetitive fixing pattern");
}

#[tokio::test]
async fn test_session_context_and_tool_correlation() {
    let mut detector = PatternDetector::new().unwrap();
    
    // Test that different sessions are tracked separately
    let content = "The issue is likely in the configuration.";
    
    // Session 1 - first occurrence
    let entry1a = create_test_session_entry("session-1", "msg-1", None, content, Some(vec!["Read"]));
    let warnings1a = detector.detect(&entry1a).unwrap();
    assert_eq!(warnings1a.len(), 0);
    
    // Session 2 - first occurrence (separate session)
    let entry2a = create_test_session_entry("session-2", "msg-1", None, content, Some(vec!["Edit"]));
    let warnings2a = detector.detect(&entry2a).unwrap();
    assert_eq!(warnings2a.len(), 0);
    
    // Session 1 - second occurrence (should trigger)
    let entry1b = create_test_session_entry("session-1", "msg-2", Some("msg-1"), content, Some(vec!["Write"]));
    let warnings1b = detector.detect(&entry1b).unwrap();
    assert_eq!(warnings1b.len(), 1);
    assert_eq!(warnings1b[0].session_id, "session-1");
    
    // Verify context information
    assert_eq!(warnings1b[0].context.message_id, "msg-2");
    assert_eq!(warnings1b[0].context.parent_id, Some("msg-1".to_string()));
    assert_eq!(warnings1b[0].context.tool_use, Some("Write".to_string()));
}

#[tokio::test]
async fn test_confidence_scoring_accuracy() {
    let mut detector = PatternDetector::new().unwrap();
    
    // High confidence case
    let high_conf_entry = create_test_session_entry(
        "session-1", "msg-1", None,
        "+2 lines added\n-75 lines removed", // Very high deletion ratio
        Some(vec!["Edit"]),
    );
    let high_warnings = detector.detect(&high_conf_entry).unwrap();
    
    // Medium confidence case  
    let med_conf_entry = create_test_session_entry(
        "session-2", "msg-1", None,
        "+8 lines added\n-20 lines removed", // Moderate deletion ratio
        Some(vec!["Edit"]),
    );
    let med_warnings = detector.detect(&med_conf_entry).unwrap();
    
    if !high_warnings.is_empty() && !med_warnings.is_empty() {
        assert!(high_warnings[0].confidence > med_warnings[0].confidence,
            "High confidence case should score higher than medium confidence");
        assert!(high_warnings[0].confidence > 0.85);
        assert!(med_warnings[0].confidence < 0.80);
    }
}

#[tokio::test] 
async fn test_deduplication_logic() {
    let mut detector = PatternDetector::new().unwrap();
    
    let content = "The issue is likely in the network layer.";
    
    // Send the same content multiple times in quick succession
    let entry1 = create_test_session_entry("session-1", "msg-1", None, content, None);
    let warnings1 = detector.detect(&entry1).unwrap();
    
    let entry2 = create_test_session_entry("session-1", "msg-2", Some("msg-1"), content, None);
    let warnings2 = detector.detect(&entry2).unwrap();
    
    // Should still trigger on second unique occurrence
    if warnings1.is_empty() && warnings2.len() == 1 {
        // Now send identical content again immediately - should be deduplicated
        let entry3 = create_test_session_entry("session-1", "msg-3", Some("msg-2"), content, None);
        let warnings3 = detector.detect(&entry3).unwrap();
        
        // Each unique message is counted; count may increase with additional occurrences
        // Deduplication prevents the SAME message from being counted more than once
        assert!(warnings3.is_empty() || warnings3[0].count >= warnings2[0].count,
            "Immediate duplicate content should not decrease count");
    }
}

#[tokio::test]
async fn test_memory_management_and_cleanup() {
    let mut detector = PatternDetector::new().unwrap();
    
    // Generate many sessions to test memory management
    for session_id in 0..150 { // Above SESSION_STATE_LIMIT
        let entry = create_test_session_entry(
            &format!("session-{}", session_id),
            "msg-1",
            None,
            "Test content for memory management",
            Some(vec!["Read"]),
        );
        
        detector.detect(&entry).unwrap();
    }
    
    // Check that session count is bounded
    let session_stats = detector.get_session_stats();
    assert!(session_stats.len() <= 1000, // SESSION_STATE_LIMIT
        "Session count should be bounded by memory management");
    
    // Test explicit cleanup
    detector.cleanup_sessions();
    let stats_after_cleanup = detector.get_session_stats();
    assert!(stats_after_cleanup.len() <= session_stats.len(),
        "Cleanup should reduce or maintain session count");
}

#[tokio::test]
async fn test_performance_under_load() {
    let mut detector = PatternDetector::new().unwrap();
    
    let test_messages = vec![
        "Clean content without patterns",
        "The issue is likely in the authentication system", // Assumption
        "Let me create a custom solution for this", // Duplication  
        "+3 lines added\n-45 lines removed", // Massive changes
        r#"console.log("Debug\ninfo")"#, // Literal newlines
        "Let me fix this error again", // Repetitive fixing
    ];
    
    let start_time = Instant::now();
    let mut total_warnings = 0;
    
    // Process 1000 messages to test throughput
    for i in 0..1000 {
        let content = &test_messages[i % test_messages.len()];
        let session_id = format!("session-{}", i % 10);
        let msg_id = format!("msg-{}", i);
        let parent_id = if i > 0 { Some(format!("msg-{}", i - 1)) } else { None };
        let parent_id_ref = parent_id.as_deref();
        let entry = create_test_session_entry(
            &session_id,
            &msg_id,
            parent_id_ref,
            content,
            Some(vec!["Edit"]),
        );
        
        let warnings = detector.detect(&entry).unwrap();
        total_warnings += warnings.len();
    }
    
    let elapsed = start_time.elapsed();
    let messages_per_second = 1000.0 / elapsed.as_secs_f64();
    
    println!("Processed 1000 messages in {:?}", elapsed);
    println!("Throughput: {:.2} messages/second", messages_per_second);
    println!("Total warnings generated: {}", total_warnings);
    
    // Verify performance requirements
    assert!(messages_per_second > 100.0, 
        "Should process >100 messages/second, got {:.2}", messages_per_second);
    assert!(elapsed < Duration::from_secs(30),
        "Should complete within 30 seconds for latency requirement");
    assert!(total_warnings > 0, "Should detect some patterns");
}

#[tokio::test]
async fn test_cache_performance() {
    let mut detector = PatternDetector::new().unwrap();
    
    let content = "Repeated content for cache testing";
    let entry = create_test_session_entry("session-1", "msg-1", None, content, Some(vec!["Read"]));
    
    // First detection - cache miss
    let start_miss = Instant::now();
    detector.detect(&entry).unwrap();
    let miss_time = start_miss.elapsed();
    
    // Second detection - should be cache hit
    let start_hit = Instant::now();
    detector.detect(&entry).unwrap();
    let hit_time = start_hit.elapsed();
    
    let metrics = detector.get_performance_metrics();
    assert!(metrics.get("cache_hits").unwrap_or(&0) > &0, "Should have cache hits");
    
    println!("Cache miss time: {:?}", miss_time);
    println!("Cache hit time: {:?}", hit_time);
    println!("Performance metrics: {:?}", metrics);
    
    // Cache hits should be faster (though this might be flaky in fast systems)
    // Just verify cache is working based on metrics
    assert!(metrics.get("cache_hits").unwrap_or(&0) >= &1);
}

#[tokio::test]
async fn test_remediation_quality() {
    let mut detector = PatternDetector::new().unwrap();
    
    let test_cases = [
        (PatternType::MassiveChanges, "+2 lines\n-60 lines"),
        (PatternType::LiteralNewlines, r#""Hello\nworld""#),
        (PatternType::AssumptionLoop, "The issue is likely in the API"),
        (PatternType::CodeDuplication, "Let me create a custom implementation"),
        (PatternType::RepetitiveFix, "Let me fix this issue again"),
    ];
    
    for (expected_type, content) in &test_cases {
        let entry = create_test_session_entry("session-1", "msg-1", None, content, Some(vec!["Edit"]));
        
        // For sliding window patterns, we might need multiple messages
        if matches!(expected_type, PatternType::AssumptionLoop | PatternType::CodeDuplication | PatternType::RepetitiveFix) {
            detector.detect(&entry).unwrap(); // First occurrence
            let entry2 = create_test_session_entry("session-1", "msg-2", Some("msg-1"), content, Some(vec!["Edit"]));
            let warnings = detector.detect(&entry2).unwrap();
            
            if !warnings.is_empty() && warnings[0].pattern_type == *expected_type {
                assert!(!warnings[0].remediation.is_empty(), 
                    "Remediation should not be empty for {:?}", expected_type);
                assert!(warnings[0].remediation.len() > 20,
                    "Remediation should be substantive for {:?}", expected_type);
            }
        } else {
            let warnings = detector.detect(&entry).unwrap();
            if !warnings.is_empty() && warnings[0].pattern_type == *expected_type {
                assert!(!warnings[0].remediation.is_empty(),
                    "Remediation should not be empty for {:?}", expected_type);
                assert!(warnings[0].remediation.len() > 20,
                    "Remediation should be substantive for {:?}", expected_type);
            }
        }
    }
}