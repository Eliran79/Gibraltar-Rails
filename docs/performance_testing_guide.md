# Gibraltar-Rails Performance Testing & Profiling Guide

## Overview

This guide provides comprehensive instructions for testing and validating the performance of Gibraltar-Rails' streaming message processing algorithms against the specified targets.

## Performance Targets

| Metric | Target | Measurement Method |
|--------|--------|-------------------|
| Memory Usage | <50MB RAM per session | RSS monitoring, heap profiling |
| CPU Usage | <5% during active monitoring | perf, flamegraph |
| Message Throughput | >1,000 messages/second | Benchmark suite |
| JSONL Parsing | >10,000 lines/second | Benchmark suite |
| Detection Latency | <30 seconds | End-to-end testing |
| Concurrent Sessions | 10+ active sessions | Load testing |
| File Size Support | Up to 100MB | Integration tests |

## Running Benchmarks

### 1. Quick Performance Check

```bash
# Run all benchmarks with default settings
cargo bench

# Run specific benchmark group
cargo bench -- jsonl_parsing
cargo bench -- pattern_detection
cargo bench -- memory_usage
```

### 2. Detailed Performance Analysis

```bash
# Generate HTML reports with graphs
cargo bench --bench streaming_benchmarks -- --save-baseline baseline

# Compare against baseline
cargo bench --bench streaming_benchmarks -- --baseline baseline

# Profile specific scenarios
cargo bench -- --profile-time 10
```

### 3. Memory Profiling

#### Using Valgrind (Linux)

```bash
# Install valgrind
sudo apt-get install valgrind

# Run with massif for heap profiling
valgrind --tool=massif --massif-out-file=massif.out \
    target/release/gibraltar-rails watch ~/.claude/projects/

# Visualize results
ms_print massif.out > memory_profile.txt

# Or use massif-visualizer for GUI
massif-visualizer massif.out
```

#### Using Instruments (macOS)

```bash
# Build with debug symbols
cargo build --release

# Open Instruments
instruments -t "Allocations" target/release/gibraltar-rails

# Or use command line
xcrun xctrace record --template 'Allocations' \
    --launch target/release/gibraltar-rails watch ~/.claude/projects/
```

#### Using heaptrack (Linux)

```bash
# Install heaptrack
sudo apt-get install heaptrack

# Run with heaptrack
heaptrack target/release/gibraltar-rails watch ~/.claude/projects/

# Analyze results
heaptrack_gui heaptrack.gibraltar-rails.*.gz
```

### 4. CPU Profiling

#### Using perf (Linux)

```bash
# Record CPU profile
sudo perf record -F 99 -g target/release/gibraltar-rails watch ~/.claude/projects/

# Generate report
sudo perf report

# Generate flamegraph
sudo perf script | flamegraph.pl > flamegraph.svg
```

#### Using cargo-flamegraph

```bash
# Install flamegraph
cargo install flamegraph

# Generate flamegraph
cargo flamegraph --release -- watch ~/.claude/projects/

# Open generated flamegraph.svg
```

### 5. Load Testing

#### Simulate Multiple Sessions

```bash
# Create test script
cat > load_test.sh << 'EOF'
#!/bin/bash

# Generate test JSONL files
for i in {1..10}; do
    python3 -c "
import json
import random
import uuid
from datetime import datetime

for j in range(10000):
    entry = {
        'uuid': str(uuid.uuid4()),
        'parentUuid': None if j == 0 else str(uuid.uuid4()),
        'sessionId': f'session-$i',
        'version': '1.0.0',
        'timestamp': datetime.now().isoformat(),
        'cwd': '/test',
        'gitBranch': 'main',
        'userType': 'external',
        'type': 'assistant' if j % 2 else 'user',
        'isSidechain': False,
        'message': {
            'role': 'assistant' if j % 2 else 'user',
            'content': 'Test message ' * random.randint(10, 100)
        }
    }
    print(json.dumps(entry))
" > test_session_$i.jsonl &
done

wait

# Run Gibraltar-Rails on all files
time target/release/gibraltar-rails watch .
EOF

chmod +x load_test.sh
./load_test.sh
```

#### Stress Testing with k6

```javascript
// stress_test.js
import { check } from 'k6';
import { Counter } from 'k6/metrics';

const messageCount = new Counter('messages_processed');

export let options = {
    stages: [
        { duration: '2m', target: 100 }, // Ramp up
        { duration: '5m', target: 100 }, // Stay at 100 messages/sec
        { duration: '2m', target: 200 }, // Scale up
        { duration: '5m', target: 200 }, // Stay at 200 messages/sec
        { duration: '2m', target: 0 },   // Ramp down
    ],
    thresholds: {
        'messages_processed': ['rate>1000'],
        'memory_usage': ['max<52428800'], // 50MB in bytes
        'cpu_usage': ['p95<5'],
    },
};

export default function() {
    // Simulate message processing
    const result = processMessage();
    check(result, {
        'processed successfully': (r) => r.success === true,
        'latency under 30s': (r) => r.latency < 30000,
    });
    messageCount.add(1);
}
```

## Performance Validation Tests

### 1. Memory Constraint Test

```rust
#[test]
fn test_memory_under_50mb() {
    // Generate 100MB test file
    let test_file = generate_large_jsonl(100_000_000);
    
    // Process with memory monitoring
    let start_mem = get_memory_usage();
    process_file(&test_file);
    let peak_mem = get_peak_memory_usage();
    
    assert!(peak_mem - start_mem < 50_000_000, 
            "Memory usage {} exceeds 50MB limit", peak_mem - start_mem);
}
```

### 2. Throughput Test

```rust
#[test]
fn test_message_throughput() {
    let messages = generate_messages(10000);
    let start = Instant::now();
    
    for message in messages {
        detector.process(message);
    }
    
    let elapsed = start.elapsed();
    let throughput = 10000.0 / elapsed.as_secs_f64();
    
    assert!(throughput > 1000.0, 
            "Throughput {} msgs/sec below 1000 target", throughput);
}
```

### 3. Latency Test

```rust
#[test]
fn test_detection_latency() {
    let pattern_message = "The issue is likely in the configuration";
    let start = Instant::now();
    
    // Process message with pattern
    let warnings = detector.process(pattern_message);
    
    let latency = start.elapsed();
    assert!(latency < Duration::from_secs(30),
            "Detection latency {:?} exceeds 30 seconds", latency);
    assert!(!warnings.is_empty(), "Pattern should be detected");
}
```

## Continuous Performance Monitoring

### 1. CI/CD Integration

```yaml
# .github/workflows/performance.yml
name: Performance Tests

on:
  push:
    branches: [main]
  pull_request:

jobs:
  benchmark:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v3
      
      - name: Run benchmarks
        run: |
          cargo bench --bench streaming_benchmarks -- --output-format bencher | tee output.txt
          
      - name: Store benchmark result
        uses: benchmark-action/github-action-benchmark@v1
        with:
          tool: 'cargo'
          output-file-path: output.txt
          github-token: ${{ secrets.GITHUB_TOKEN }}
          auto-push: true
          
      - name: Check performance regression
        run: |
          cargo bench --bench streaming_benchmarks -- --baseline main
```

### 2. Production Monitoring

```rust
// Built-in metrics collection
impl StreamingProcessor {
    pub fn export_metrics(&self) -> Metrics {
        Metrics {
            messages_processed: self.metrics.messages_processed.load(Ordering::Relaxed),
            current_memory_mb: get_current_memory() / 1_000_000,
            cpu_usage_percent: get_cpu_usage(),
            active_sessions: self.sessions.len(),
            warnings_generated: self.warnings.count(),
            avg_processing_time_ms: self.metrics.avg_latency_ms(),
            p99_latency_ms: self.metrics.p99_latency_ms(),
        }
    }
}
```

### 3. Grafana Dashboard Configuration

```json
{
  "dashboard": {
    "title": "Gibraltar-Rails Performance",
    "panels": [
      {
        "title": "Memory Usage",
        "targets": [{
          "expr": "gibraltar-rails_memory_bytes / 1000000"
        }],
        "alert": {
          "conditions": [{
            "evaluator": {
              "params": [50],
              "type": "gt"
            }
          }]
        }
      },
      {
        "title": "Message Throughput",
        "targets": [{
          "expr": "rate(gibraltar-rails_messages_total[1m])"
        }],
        "alert": {
          "conditions": [{
            "evaluator": {
              "params": [1000],
              "type": "lt"
            }
          }]
        }
      },
      {
        "title": "CPU Usage",
        "targets": [{
          "expr": "gibraltar-rails_cpu_usage_percent"
        }],
        "alert": {
          "conditions": [{
            "evaluator": {
              "params": [5],
              "type": "gt"
            }
          }]
        }
      }
    ]
  }
}
```

## Performance Optimization Checklist

### Before Release

- [ ] Run full benchmark suite
- [ ] Memory usage stays under 50MB for 100MB files
- [ ] CPU usage remains below 5% during monitoring
- [ ] Message throughput exceeds 1000/second
- [ ] Pattern detection latency under 30 seconds
- [ ] No memory leaks detected (valgrind/heaptrack clean)
- [ ] Flamegraphs show no unexpected hot spots
- [ ] Load test with 10+ concurrent sessions passes
- [ ] Benchmark regression tests pass
- [ ] Production metrics dashboard configured

### Optimization Techniques Applied

- [x] Zero-copy string processing
- [x] SIMD pattern matching (x86_64)
- [x] Memory pooling for allocations
- [x] Async I/O with tokio
- [x] Lock-free data structures (SegQueue)
- [x] Bloom filters for fast negative matches
- [x] LRU caching for compiled regexes
- [x] Ring buffers for bounded memory
- [x] Incremental processing (no full file loads)
- [x] Debouncing for file system events

## Troubleshooting Performance Issues

### High Memory Usage

1. Check for memory leaks:
   ```bash
   valgrind --leak-check=full target/release/gibraltar-rails
   ```

2. Profile heap allocations:
   ```bash
   heaptrack target/release/gibraltar-rails
   ```

3. Review large allocations in code

### High CPU Usage

1. Generate flamegraph:
   ```bash
   cargo flamegraph --release
   ```

2. Look for hot loops or inefficient regex patterns

3. Check for busy-waiting or spin locks

### Low Throughput

1. Run specific benchmarks:
   ```bash
   cargo bench -- pattern_detection
   ```

2. Profile I/O operations:
   ```bash
   strace -c target/release/gibraltar-rails
   ```

3. Check for lock contention or blocking operations

## Reporting Performance Issues

When reporting performance problems, please include:

1. Output of `cargo bench` for relevant benchmarks
2. System specifications (CPU, RAM, OS)
3. Sample JSONL file characteristics (size, line count)
4. Memory/CPU usage graphs if available
5. Reproduction steps

## References

- [Rust Performance Book](https://nnethercote.github.io/perf-book/)
- [Criterion.rs Documentation](https://bheisler.github.io/criterion.rs/book/)
- [Flamegraph Tutorial](https://www.brendangregg.com/flamegraphs.html)
- [Tokio Performance Tuning](https://tokio.rs/tokio/tutorial)
- [SIMD in Rust](https://rust-lang.github.io/packed_simd/perf-guide/)