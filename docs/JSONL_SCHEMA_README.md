# Claude Code Session JSONL Schema Analysis

## Overview
This document provides a comprehensive analysis of Claude Code session logs for the Gibraltar-Rails hallucination detection system.

## Key Findings

### Data Structure
- Highly structured JSON Lines (JSONL) format
- Nested message content with multiple types
- Extensive metadata tracking
- Message tree reconstruction via `parentUuid`

### Hallucination Detection Capabilities
1. **Massive Changes Detection**
   - Track token count variations
   - Analyze content shift between messages
   - Detect abrupt context switches

2. **Assumption Loop Identification**
   - Regex-based pattern matching
   - Track repetitive problem-solving attempts
   - Identify recursive communication patterns

3. **Code Duplication Analysis**
   - Compare consecutive message contents
   - Track tool interaction patterns
   - Detect unnecessary code regeneration

### Performance Metrics
- Average session file size: 3-15 MB
- Multiple models per session
- Comprehensive token usage tracking
- Service tier variations

### Technical Challenges
- Large file processing
- Complex nested content types
- Efficient parsing and pattern matching
- Maintaining low computational overhead

## Recommended Next Steps
1. Implement streaming JSONL parser
2. Develop regex-based pattern detection
3. Create token usage analysis module
4. Build message tree reconstruction algorithm
5. Implement sliding window detection

## Sample Detection Pseudocode
```rust
fn detect_hallucination_patterns(session_log: Vec<ClaudeSessionEntry>) {
    let mut pattern_detector = PatternDetector::new();
    
    for message in session_log {
        pattern_detector.analyze_message(message);
        
        if pattern_detector.has_massive_changes() {
            log_hallucination_warning();
        }
        
        if pattern_detector.detects_assumption_loop() {
            generate_mitigation_recommendation();
        }
    }
}
```

## Versioning
- Analysis Date: 2025-09-05
- Schema Version: 1.0
- Compatible with Claude Code v1.0.70+

## Contact
Gibraltar-Rails Monitoring System
Gibraltar Research Team