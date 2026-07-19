# Gibraltar-Rails Pattern Detection

This section provides comprehensive documentation on the Gibraltar-Rails pattern detection system, including the core patterns, detection engine, and sliding window management.

## Pattern Detection Overview

Gibraltar-Rails uses deterministic, regex-based pattern detection with hardcoded thresholds to identify Claude Code hallucination patterns. This ensures:
- **Consistency** - Same inputs always produce same results
- **Transparency** - Users can understand exactly what triggers warnings
- **Maintainability** - No AI models or complex configuration to manage
- **Performance** - Fast, low-resource pattern matching
- **Reliability** - No dependency on external services or models

## Core Hallucination Patterns

### [Pattern Catalog](catalog/)
Individual documentation for each pattern:
- **Massive Changes** - Detects large code deletions with minimal additions
- **Literal Newlines** - Identifies syntactic hallucinations
- **Assumption Loops** - Recognizes repetitive debugging assumptions
- **Code Duplication** - Finds unnecessary recreation of existing functionality
- **Repetitive Fixing** - Identifies persistent debugging loops

## Pattern Detection Philosophy

### Non-Intrusive Detection
- Patterns detect **behavior**, not content quality
- Focus on **systemic issues**, not isolated mistakes
- Alert to **patterns of concern**, not individual instances

### Developer Autonomy
- Provide **information**, not interruption
- Enable **choice** in how to respond
- Support **learning** rather than enforcement

## Navigation
- **Previous**: [Architecture](../architecture/index.md)
- **Next**: [Integration](../integration/index.md)
- **Related**: [Pattern Details](../plan/patterns.md)