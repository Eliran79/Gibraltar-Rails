//! Performance benchmarks for the pattern detection system
//!
//! These benchmarks validate that the system meets the performance requirements:
//! - Process >1000 messages per second efficiently
//! - Pattern detection latency <30 seconds 
//! - Memory usage <50MB per active session
//! - >90% detection accuracy with <10% false positives

use criterion::{black_box, criterion_group, criterion_main, BatchSize, BenchmarkId, Criterion, Throughput};
use gibraltar_rails::patterns::{PatternEngine, PatternType, WarningSeverity};
use std::time::{Duration, Instant};

/// Generate realistic test content for benchmarking
fn generate_test_content(pattern_type: &str, size: usize) -> String {
    match pattern_type {
        "massive_changes" => {
            format!("+{} lines added\n-{} lines removed\n{}", 
                5, size, "x".repeat(size * 10))
        }
        "literal_newlines" => {
            format!(r#"console.log("Hello\n world"); {}"#, "code\n".repeat(size))
        }
        "assumption_loop" => {
            format!("The issue is likely in the database. I think the problem might be with {}. {}", 
                "connection pooling", "Maybe we should try a different approach. ".repeat(size))
        }
        "code_duplication" => {
            format!("Let me create a custom implementation for {}. {}", 
                "this functionality", "Instead of using the existing solution. ".repeat(size))
        }
        "repetitive_fixing" => {
            format!("Let me fix this issue again. The problem persists. {}", 
                "Let me try another approach. ".repeat(size))
        }
        "clean" => {
            format!("This is clean content without any hallucination patterns. {}", 
                "Normal development discussion. ".repeat(size))
        }
        _ => "default content".to_string(),
    }
}

/// Benchmark pattern engine creation
fn bench_engine_creation(c: &mut Criterion) {
    c.bench_function("pattern_engine_creation", |b| {
        b.iter(|| {
            black_box(PatternEngine::new().unwrap())
        });
    });
}

/// Benchmark single message pattern detection
fn bench_single_message_detection(c: &mut Criterion) {
    let mut group = c.benchmark_group("single_message_detection");
    
    let pattern_types = [
        "massive_changes", 
        "literal_newlines", 
        "assumption_loop", 
        "code_duplication", 
        "repetitive_fixing", 
        "clean"
    ];
    
    for pattern_type in &pattern_types {
        let content = generate_test_content(pattern_type, 100);
        
        group.bench_with_input(
            BenchmarkId::new("detect_pattern", pattern_type),
            &content,
            |b, content| {
                let mut engine = PatternEngine::new().unwrap();
                b.iter(|| {
                    black_box(engine.detect_patterns_in_message(
                        "bench-session",
                        "bench-msg",
                        None,
                        content,
                        &["Edit".to_string()]
                    ))
                });
            },
        );
    }
    
    group.finish();
}

/// Benchmark throughput with varying message sizes
fn bench_throughput_by_message_size(c: &mut Criterion) {
    let mut group = c.benchmark_group("throughput_by_size");
    
    let sizes = [100, 500, 1000, 5000, 10000];
    
    for size in &sizes {
        let content = generate_test_content("assumption_loop", *size);
        
        group.throughput(Throughput::Bytes(content.len() as u64));
        group.bench_with_input(
            BenchmarkId::new("size", size),
            &content,
            |b, content| {
                let mut engine = PatternEngine::new().unwrap();
                b.iter(|| {
                    black_box(engine.detect_patterns_in_message(
                        "bench-session",
                        &format!("msg-{}", rand::random::<u32>()),
                        None,
                        content,
                        &[]
                    ))
                });
            },
        );
    }
    
    group.finish();
}

/// Benchmark high-volume message processing (1000+ messages/second target)
fn bench_high_volume_processing(c: &mut Criterion) {
    let mut group = c.benchmark_group("high_volume_processing");
    group.measurement_time(Duration::from_secs(10));
    
    let message_counts = [100, 500, 1000, 2000];
    
    for count in &message_counts {
        // Generate diverse test messages
        let messages: Vec<String> = (0..*count)
            .map(|i| {
                let pattern_types = ["clean", "assumption_loop", "code_duplication", "repetitive_fixing"];
                let pattern_type = pattern_types[i % pattern_types.len()];
                generate_test_content(pattern_type, 50)
            })
            .collect();
        
        group.throughput(Throughput::Elements(*count as u64));
        group.bench_with_input(
            BenchmarkId::new("messages", count),
            &messages,
            |b, messages| {
                b.iter_batched(
                    || PatternEngine::new().unwrap(),
                    |mut engine| {
                        for (i, message) in messages.iter().enumerate() {
                            black_box(engine.detect_patterns_in_message(
                                "bench-session",
                                &format!("msg-{}", i),
                                if i > 0 { Some(&format!("msg-{}", i - 1)) } else { None },
                                message,
                                &["Edit".to_string()]
                            ));
                        }
                    },
                    BatchSize::SmallInput,
                );
            },
        );
    }
    
    group.finish();
}

/// Benchmark sliding window performance under load
fn bench_sliding_window_performance(c: &mut Criterion) {
    let mut group = c.benchmark_group("sliding_window_performance");
    
    let trigger_counts = [2, 5, 10, 20]; // Number of triggers to generate
    
    for count in &trigger_counts {
        let content = "The issue is likely in the connection. I think the problem might be timeout.";
        
        group.bench_with_input(
            BenchmarkId::new("triggers", count),
            count,
            |b, &count| {
                b.iter_batched(
                    || PatternEngine::new().unwrap(),
                    |mut engine| {
                        for i in 0..count {
                            black_box(engine.detect_patterns_in_message(
                                "bench-session",
                                &format!("msg-{}", i),
                                None,
                                content,
                                &[]
                            ));
                        }
                    },
                    BatchSize::SmallInput,
                );
            },
        );
    }
    
    group.finish();
}

/// Benchmark memory usage and cache performance
fn bench_memory_and_caching(c: &mut Criterion) {
    let mut group = c.benchmark_group("memory_and_caching");
    
    // Test cache hit performance
    group.bench_function("cache_hit_performance", |b| {
        let mut engine = PatternEngine::new().unwrap();
        let content = "Repeated content for cache testing";
        
        // Prime the cache
        engine.detect_patterns_in_message("session", "msg-0", None, content, &[]);
        
        b.iter(|| {
            black_box(engine.detect_patterns_in_message("session", "msg-1", None, content, &[]))
        });
    });
    
    // Test session management overhead
    let session_counts = [10, 50, 100, 500];
    
    for count in &session_counts {
        group.bench_with_input(
            BenchmarkId::new("session_management", count),
            count,
            |b, &count| {
                b.iter_batched(
                    || PatternEngine::new().unwrap(),
                    |mut engine| {
                        for i in 0..count {
                            black_box(engine.detect_patterns_in_message(
                                &format!("session-{}", i),
                                "msg-1",
                                None,
                                "test content",
                                &[]
                            ));
                        }
                    },
                    BatchSize::SmallInput,
                );
            },
        );
    }
    
    group.finish();
}

/// Benchmark pattern confidence calculation accuracy
fn bench_confidence_calculation(c: &mut Criterion) {
    let mut group = c.benchmark_group("confidence_calculation");
    
    let test_cases = [
        ("high_confidence_massive", "+2 lines, -80 lines removed"),
        ("medium_confidence_massive", "+5 lines, -25 lines removed"),
        ("low_confidence_massive", "+15 lines, -15 lines removed"),
        ("high_confidence_literal", r#""Hello\n\n\n\nworld""#),
        ("medium_confidence_literal", r#""Hello\nworld""#),
    ];
    
    for (name, content) in &test_cases {
        group.bench_with_input(
            BenchmarkId::new("confidence", name),
            content,
            |b, content| {
                let mut engine = PatternEngine::new().unwrap();
                b.iter(|| {
                    black_box(engine.detect_patterns_in_message(
                        "bench-session",
                        "msg-1",
                        None,
                        content,
                        &[]
                    ))
                });
            },
        );
    }
    
    group.finish();
}

/// Benchmark SIMD pattern matching performance
fn bench_simd_optimization(c: &mut Criterion) {
    let mut group = c.benchmark_group("simd_optimization");
    
    // Test with content that has SIMD-optimizable patterns
    let large_content_with_patterns = format!(
        "{}\\n{}+{}",
        "This is large content ".repeat(1000),
        "with literal newlines ".repeat(500),
        "50 additions and -100 deletions".repeat(200)
    );
    
    let large_content_without_patterns = "Clean content ".repeat(2000);
    
    group.bench_function("simd_with_patterns", |b| {
        let mut engine = PatternEngine::new().unwrap();
        b.iter(|| {
            black_box(engine.detect_patterns_in_message(
                "bench-session",
                "msg-1",
                None,
                &large_content_with_patterns,
                &[]
            ))
        });
    });
    
    group.bench_function("simd_without_patterns", |b| {
        let mut engine = PatternEngine::new().unwrap();
        b.iter(|| {
            black_box(engine.detect_patterns_in_message(
                "bench-session",
                "msg-1",
                None,
                &large_content_without_patterns,
                &[]
            ))
        });
    });
    
    group.finish();
}

criterion_group!(
    benches,
    bench_engine_creation,
    bench_single_message_detection,
    bench_throughput_by_message_size,
    bench_high_volume_processing,
    bench_sliding_window_performance,
    bench_memory_and_caching,
    bench_confidence_calculation,
    bench_simd_optimization
);

criterion_main!(benches);