//! Performance benchmarks for Gibraltar-Rails streaming algorithms
//! 
//! Run with: cargo bench --bench streaming_benchmarks
//! 
//! Targets:
//! - JSONL parsing: >10,000 lines/second
//! - Pattern detection: >1,000 messages/second  
//! - Memory usage: <50MB for 100MB files
//! - Latency: <30 seconds for pattern detection

use criterion::{black_box, criterion_group, criterion_main, Criterion, BenchmarkId, Throughput};
use gibraltar_rails::streaming::{parser, detector, session};
use std::io::Write;
use tempfile::NamedTempFile;
use rand::{Rng, SeedableRng};

/// Generate sample JSONL data for benchmarking
fn generate_sample_jsonl(num_lines: usize, avg_line_size: usize) -> Vec<u8> {
    let mut rng = rand::rngs::StdRng::seed_from_u64(42);
    let mut data = Vec::with_capacity(num_lines * avg_line_size);
    
    for i in 0..num_lines {
        // Generate realistic Claude Code JSONL entry
        let entry_type = if i % 2 == 0 { "user" } else { "assistant" };
        let content_size = rng.gen_range(100..avg_line_size);
        let content: String = (0..content_size)
            .map(|_| rng.gen_range(b'a'..=b'z') as char)
            .collect();
        
        let json = format!(
            r#"{{"uuid":"uuid-{}","parentUuid":{},"sessionId":"session-1","version":"1.0.0","timestamp":"2024-01-01T00:00:{}Z","cwd":"/test","gitBranch":"main","userType":"external","type":"{}","isSidechain":false,"message":{{"role":"{}","content":"{}"}}}}"#,
            i,
            if i > 0 { format!("\"uuid-{}\"", i - 1) } else { "null".to_string() },
            i % 60,
            entry_type,
            entry_type,
            content
        );
        
        data.extend_from_slice(json.as_bytes());
        data.push(b'\n');
    }
    
    data
}

/// Generate sample messages with patterns
fn generate_messages_with_patterns(count: usize) -> Vec<String> {
    let patterns = vec![
        "The issue is likely in the database connection",
        "Let me try a different approach",
        "Let me create a new implementation",
        "Let me fix this issue",
        "The problem persists",
        "Normal message without patterns",
    ];
    
    let mut rng = rand::rngs::StdRng::seed_from_u64(42);
    (0..count)
        .map(|_| patterns[rng.gen_range(0..patterns.len())].to_string())
        .collect()
}

/// Benchmark JSONL parsing throughput
fn bench_jsonl_parsing(c: &mut Criterion) {
    let mut group = c.benchmark_group("jsonl_parsing");
    
    for size in [1000, 10000, 100000] {
        let data = generate_sample_jsonl(size, 500);
        group.throughput(Throughput::Elements(size as u64));
        group.throughput(Throughput::Bytes(data.len() as u64));
        
        group.bench_with_input(
            BenchmarkId::from_parameter(size),
            &data,
            |b, data| {
                b.to_async(tokio::runtime::Runtime::new().unwrap())
                    .iter(|| async {
                        let parser = parser::StreamingJsonlParser::new().unwrap();
                        let reader = std::io::Cursor::new(black_box(data));
                        let mut count = 0;
                        
                        parser.process_stream(reader, |_entry| {
                            count += 1;
                            Ok(())
                        }).await.unwrap();
                        
                        count
                    });
            }
        );
    }
    
    group.finish();
}

/// Benchmark pattern detection performance
fn bench_pattern_detection(c: &mut Criterion) {
    let mut group = c.benchmark_group("pattern_detection");
    
    for message_count in [100, 1000, 10000] {
        let messages = generate_messages_with_patterns(message_count);
        group.throughput(Throughput::Elements(message_count as u64));
        
        group.bench_with_input(
            BenchmarkId::from_parameter(message_count),
            &messages,
            |b, messages| {
                b.iter(|| {
                    let mut detector = detector::PatternDetector::new().unwrap();
                    let mut warning_count = 0;
                    
                    for message in messages {
                        if let Some(warnings) = detector.detect_in_content(black_box(message)) {
                            warning_count += warnings.len();
                        }
                    }
                    
                    warning_count
                });
            }
        );
    }
    
    group.finish();
}

/// Benchmark sliding window operations
fn bench_sliding_window(c: &mut Criterion) {
    let mut group = c.benchmark_group("sliding_window");
    
    for window_size in [10, 50, 100] {
        group.bench_with_input(
            BenchmarkId::from_parameter(window_size),
            &window_size,
            |b, &size| {
                b.iter(|| {
                    let mut window = detector::SlidingWindow::new(size);
                    
                    for i in 0..size * 2 {
                        window.push(format!("Message {}", i));
                        let _ = window.check_patterns();
                    }
                    
                    window.len()
                });
            }
        );
    }
    
    group.finish();
}

/// Benchmark memory pool allocations
fn bench_memory_pool(c: &mut Criterion) {
    let mut group = c.benchmark_group("memory_pool");
    
    for alloc_size in [1024, 4096, 16384] {
        group.throughput(Throughput::Bytes(alloc_size as u64));
        
        group.bench_with_input(
            BenchmarkId::from_parameter(alloc_size),
            &alloc_size,
            |b, &size| {
                let pool = session::MemoryPool::new();
                
                b.iter(|| {
                    let buffer = pool.allocate(black_box(size));
                    drop(buffer); // Return to pool
                });
            }
        );
    }
    
    group.finish();
}

/// Benchmark concurrent session processing
fn bench_concurrent_sessions(c: &mut Criterion) {
    let mut group = c.benchmark_group("concurrent_sessions");
    
    for num_sessions in [1, 5, 10] {
        let mut files = Vec::new();
        
        // Create temporary JSONL files
        for _ in 0..num_sessions {
            let mut file = NamedTempFile::new().unwrap();
            let data = generate_sample_jsonl(1000, 500);
            file.write_all(&data).unwrap();
            files.push(file);
        }
        
        let paths: Vec<_> = files.iter()
            .map(|f| f.path().to_path_buf())
            .collect();
        
        group.bench_with_input(
            BenchmarkId::from_parameter(num_sessions),
            &paths,
            |b, paths| {
                b.to_async(tokio::runtime::Runtime::new().unwrap())
                    .iter(|| async {
                        let processor = gibraltar_rails::streaming::StreamingProcessor::new().unwrap();
                        
                        let handles: Vec<_> = paths.iter()
                            .map(|path| {
                                let processor = processor.clone();
                                let path = path.clone();
                                tokio::spawn(async move {
                                    processor.process_session(path).await
                                })
                            })
                            .collect();
                        
                        for handle in handles {
                            let _ = handle.await;
                        }
                    });
            }
        );
    }
    
    group.finish();
}

/// Benchmark regex pattern compilation and caching
fn bench_regex_caching(c: &mut Criterion) {
    let mut group = c.benchmark_group("regex_caching");
    
    let patterns = vec![
        r"(?:the )?issue is likely (?:in|with|caused by)",
        r"(?:let me|I'll) (?:try|attempt) (?:a different|another) approach",
        r"\+(\d{2,}).*-(\d{2,})",
        r#""\\n"(?!["])"#,
    ];
    
    group.bench_function("compile_uncached", |b| {
        b.iter(|| {
            for pattern in &patterns {
                let _ = regex::Regex::new(black_box(pattern));
            }
        });
    });
    
    group.bench_function("compile_cached", |b| {
        let cache = detector::PatternCache::new();
        
        b.iter(|| {
            for pattern in &patterns {
                let _ = cache.get_or_compile(black_box(pattern));
            }
        });
    });
    
    group.finish();
}

/// Benchmark file monitoring with debouncing
fn bench_file_monitoring(c: &mut Criterion) {
    let mut group = c.benchmark_group("file_monitoring");
    
    group.bench_function("debounce_100ms", |b| {
        b.to_async(tokio::runtime::Runtime::new().unwrap())
            .iter(|| async {
                let debouncer = monitor::EventDebouncer::new(100);
                
                for i in 0..100 {
                    debouncer.process_event(
                        format!("/test/file_{}.jsonl", i % 10)
                    ).await;
                }
                
                debouncer.pending_count()
            });
    });
    
    group.finish();
}

/// Memory usage benchmark
fn bench_memory_usage(c: &mut Criterion) {
    let mut group = c.benchmark_group("memory_usage");
    group.sample_size(10); // Reduce sample size for memory benchmarks
    
    for file_size_mb in [1, 10, 50] {
        let num_lines = file_size_mb * 1024 * 2; // Roughly 500 bytes per line
        let data = generate_sample_jsonl(num_lines, 500);
        
        group.bench_with_input(
            BenchmarkId::new("process_file", format!("{}MB", file_size_mb)),
            &data,
            |b, data| {
                b.to_async(tokio::runtime::Runtime::new().unwrap())
                    .iter(|| async {
                        let parser = parser::StreamingJsonlParser::new().unwrap();
                        let reader = std::io::Cursor::new(black_box(data));
                        
                        let start_mem = get_current_memory_usage();
                        
                        parser.process_stream(reader, |_entry| {
                            Ok(())
                        }).await.unwrap();
                        
                        let end_mem = get_current_memory_usage();
                        end_mem - start_mem
                    });
            }
        );
    }
    
    group.finish();
}

/// Get current process memory usage in bytes
fn get_current_memory_usage() -> usize {
    #[cfg(target_os = "linux")]
    {
        use std::fs;
        let status = fs::read_to_string("/proc/self/status").unwrap();
        for line in status.lines() {
            if line.starts_with("VmRSS:") {
                let parts: Vec<_> = line.split_whitespace().collect();
                if parts.len() >= 2 {
                    return parts[1].parse::<usize>().unwrap_or(0) * 1024;
                }
            }
        }
    }
    
    0 // Default for non-Linux platforms
}

/// Benchmark SIMD pattern matching (if available)
#[cfg(target_arch = "x86_64")]
fn bench_simd_matching(c: &mut Criterion) {
    use std::arch::x86_64::*;
    
    let mut group = c.benchmark_group("simd_matching");
    
    let haystack = vec![b'a'; 10000];
    let needle = b"pattern";
    
    group.bench_function("scalar_search", |b| {
        b.iter(|| {
            memmem::find(black_box(&haystack), black_box(needle))
        });
    });
    
    if is_x86_feature_detected!("avx2") {
        group.bench_function("simd_search", |b| {
            b.iter(|| {
                unsafe {
                    simd_find_pattern(black_box(&haystack), black_box(needle))
                }
            });
        });
    }
    
    group.finish();
}

#[cfg(target_arch = "x86_64")]
unsafe fn simd_find_pattern(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    use std::arch::x86_64::*;
    
    if needle.is_empty() || haystack.len() < needle.len() {
        return None;
    }
    
    let first = _mm256_set1_epi8(needle[0] as i8);
    let mut offset = 0;
    
    while offset + 32 <= haystack.len() - needle.len() + 1 {
        let chunk = _mm256_loadu_si256(haystack.as_ptr().add(offset) as *const _);
        let cmp = _mm256_cmpeq_epi8(chunk, first);
        let mask = _mm256_movemask_epi8(cmp);
        
        if mask != 0 {
            for i in 0..32 {
                if mask & (1 << i) != 0 {
                    let pos = offset + i;
                    if pos + needle.len() <= haystack.len() {
                        if &haystack[pos..pos + needle.len()] == needle {
                            return Some(pos);
                        }
                    }
                }
            }
        }
        
        offset += 32;
    }
    
    None
}

criterion_group!(
    benches,
    bench_jsonl_parsing,
    bench_pattern_detection,
    bench_sliding_window,
    bench_memory_pool,
    bench_concurrent_sessions,
    bench_regex_caching,
    bench_file_monitoring,
    bench_memory_usage,
);

#[cfg(target_arch = "x86_64")]
criterion_group!(
    simd_benches,
    bench_simd_matching,
);

#[cfg(not(target_arch = "x86_64"))]
criterion_main!(benches);

#[cfg(target_arch = "x86_64")]
criterion_main!(benches, simd_benches);