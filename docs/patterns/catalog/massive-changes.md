# Massive Changes Pattern

**Pattern Type**: Code Structure Hallucination  
**Severity**: Critical  
**Detection**: Large code deletions with minimal additions

## Problem Description
Claude Code occasionally suggests massive deletions with minimal additions, often due to hallucination about code structure or missing context.

## Detection Pattern
```rust
const MASSIVE_CHANGES_PATTERN: &str = r"\+(\d{2,}).*-(\d{2,})";

impl MassiveChangesDetector {
    fn detect(&self, content: &str) -> Option<Warning> {
        // Detect code diffs with >50 deletions and <10 additions
        if let Some(caps) = MASSIVE_CHANGES_PATTERN.captures(content) {
            let additions: usize = caps[1].parse().unwrap_or(0);
            let deletions: usize = caps[2].parse().unwrap_or(0);
            
            if deletions > 50 && additions < 10 {
                return Some(Warning::new(
                    "massive_changes",
                    format!("Large code removal detected: +{} -{}", additions, deletions),
                    Severity::Critical
                ));
            }
        }
        None
    }
}
```

## Examples of Triggering Content
- Git diff output: `+5 additions, -127 deletions`
- Code change summaries mentioning large removals
- File replacement operations with minimal new content

## Navigation
- **Previous**: [Pattern Catalog](../catalog/)
- **Next**: [Other Patterns](../catalog/)
- **Related**: [Pattern Detection Engine](../index.md)