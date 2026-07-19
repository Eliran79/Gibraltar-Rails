//! Comprehensive benchmarks for cross-platform file system monitoring
//!
//! This benchmark suite tests the performance of file system monitoring
//! across different platforms, file sizes, and concurrent scenarios.

use criterion::{black_box, criterion_group, criterion_main, BenchmarkId, Criterion, Throughput};
use std::fs::{self, File};
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tempfile::TempDir;
use tokio::runtime::Runtime;

use gibraltar_rails::streaming::monitor::{FileMonitor, MonitorConfig};
use gibraltar_rails::streaming::file_handler::{JsonlFileHandler, FileHandlerConfig};
use gibraltar_rails::streaming::async_io::{AsyncFileProcessor, AsyncIoConfig};
use gibraltar_rails::platform::PlatformUtils;

/// Test file sizes for benchmarking
const FILE_SIZES: &[usize] = &[
    1024,           // 1KB
    64 * 1024,      // 64KB
    1024 * 1024,    // 1MB
    10 * 1024 * 1024,  // 10MB
    100 * 1024 * 1024, // 100MB
];

/// Number of files for concurrent testing
const FILE_COUNTS: &[usize] = &[1, 5, 10, 20, 50];

/// JSONL line template
const JSONL_LINE_TEMPLATE: &str = r#"{"type": "message", "content": "This is test content for benchmarking file system monitoring performance", "timestamp": "2024-01-01T00:00:00Z", "session_id": "bench-session-{}", "line_number": {}}"#;

fn bench_file_monitoring(c: &mut Criterion) {
    let rt = Runtime::new().unwrap();
    
    let mut group = c.benchmark_group("file_monitoring");
    
    for &file_size in FILE_SIZES {
        group.throughput(Throughput::Bytes(file_size as u64));
        
        group.bench_with_input(
            BenchmarkId::new("watch_directory", file_size),
            &file_size,
            |b, &size| {
                b.to_async(&rt).iter(|| async {
                    bench_directory_watching(size).await
                });
            },
        );
        
        group.bench_with_input(
            BenchmarkId::new("event_processing", file_size),
            &file_size,
            |b, &size| {
                b.to_async(&rt).iter(|| async {
                    bench_event_processing(size).await
                });
            },
        );
    }
    
    group.finish();
}

fn bench_file_reading(c: &mut Criterion) {
    let rt = Runtime::new().unwrap();
    
    let mut group = c.benchmark_group("file_reading");
    
    for &file_size in FILE_SIZES {
        group.throughput(Throughput::Bytes(file_size as u64));
        
        group.bench_with_input(
            BenchmarkId::new("buffered_reading", file_size),
            &file_size,
            |b, &size| {
                b.to_async(&rt).iter(|| async {
                    bench_buffered_reading(size).await
                });
            },
        );
        
        if file_size >= 10 * 1024 * 1024 { // Only test mmap for larger files
            group.bench_with_input(
                BenchmarkId::new("memory_mapped_reading", file_size),
                &file_size,
                |b, &size| {
                    b.to_async(&rt).iter(|| async {
                        bench_memory_mapped_reading(size).await
                    });
                },
            );
        }
        
        group.bench_with_input(
            BenchmarkId::new("tail_following", file_size),
            &file_size,
            |b, &size| {
                b.to_async(&rt).iter(|| async {
                    bench_tail_following(size).await
                });
            },
        );
    }
    
    group.finish();
}

fn bench_concurrent_operations(c: &mut Criterion) {
    let rt = Runtime::new().unwrap();
    
    let mut group = c.benchmark_group("concurrent_operations");
    
    for &file_count in FILE_COUNTS {
        group.bench_with_input(
            BenchmarkId::new("concurrent_monitoring", file_count),
            &file_count,
            |b, &count| {
                b.to_async(&rt).iter(|| async {
                    bench_concurrent_monitoring(count).await
                });
            },
        );
        
        group.bench_with_input(
            BenchmarkId::new("concurrent_reading", file_count),
            &file_count,
            |b, &count| {
                b.to_async(&rt).iter(|| async {
                    bench_concurrent_reading(count).await
                });
            },
        );
    }
    
    group.finish();
}

fn bench_platform_specific(c: &mut Criterion) {
    let rt = Runtime::new().unwrap();
    let platform_info = PlatformUtils::detect_platform();
    
    let mut group = c.benchmark_group("platform_specific");
    
    group.bench_function("path_validation", |b| {
        b.iter(|| {
            let test_path = Path::new("test/path/file.jsonl");
            black_box(PlatformUtils::validate_path(test_path, &platform_info)).unwrap();
        });
    });
    
    group.bench_function("path_normalization", |b| {
        b.iter(|| {
            let test_path = Path::new("test/path/../normalized/file.jsonl");
            black_box(PlatformUtils::normalize_path(test_path, &platform_info));
        });
    });
    
    group.bench_function("platform_detection", |b| {
        b.iter(|| {
            black_box(PlatformUtils::detect_platform());
        });
    });
    
    group.finish();
}

fn bench_async_io(c: &mut Criterion) {
    let rt = Runtime::new().unwrap();
    
    let mut group = c.benchmark_group("async_io");
    
    for &file_size in &FILE_SIZES[..3] { // Test smaller files for async I/O
        group.throughput(Throughput::Bytes(file_size as u64));
        
        group.bench_with_input(
            BenchmarkId::new("async_streaming", file_size),
            &file_size,
            |b, &size| {
                b.to_async(&rt).iter(|| async {
                    bench_async_streaming(size).await
                });
            },
        );
        
        group.bench_with_input(
            BenchmarkId::new("backpressure_handling", file_size),
            &file_size,
            |b, &size| {
                b.to_async(&rt).iter(|| async {
                    bench_backpressure_handling(size).await
                });
            },
        );
    }
    
    group.finish();
}

async fn bench_directory_watching(file_size: usize) -> Duration {
    let temp_dir = TempDir::new().unwrap();
    let test_file = create_test_jsonl_file(temp_dir.path(), "test.jsonl", file_size).await;
    
    let mut monitor = FileMonitor::new().unwrap();
    let events_received = Arc::new(AtomicUsize::new(0));
    let counter = events_received.clone();
    
    let start = Instant::now();
    
    monitor.watch_directory(
        temp_dir.path().to_path_buf(),
        move |_event| {
            counter.fetch_add(1, Ordering::Relaxed);
            Ok(())
        },
    ).await.unwrap();
    
    // Simulate file modification
    tokio::fs::write(&test_file, "new content\n").await.unwrap();
    
    // Wait for event processing
    tokio::time::sleep(Duration::from_millis(100)).await;
    
    start.elapsed()
}

async fn bench_event_processing(file_size: usize) -> Duration {
    let temp_dir = TempDir::new().unwrap();
    create_test_jsonl_file(temp_dir.path(), "test.jsonl", file_size).await;
    
    let config = MonitorConfig {
        debounce_duration: Duration::from_millis(10),
        max_events_per_file: 1000,
        ..Default::default()
    };
    
    let mut monitor = FileMonitor::with_config(config).unwrap();
    let events_processed = Arc::new(AtomicUsize::new(0));
    let counter = events_processed.clone();
    
    let start = Instant::now();
    
    // Process multiple file events
    for i in 0..100 {
        let test_file = temp_dir.path().join(format!("test_{}.jsonl", i));
        tokio::fs::write(&test_file, format!("content {}\n", i)).await.unwrap();
    }
    
    monitor.watch_directory(
        temp_dir.path().to_path_buf(),
        move |_event| {
            counter.fetch_add(1, Ordering::Relaxed);
            Ok(())
        },
    ).await.unwrap();
    
    // Wait for all events to be processed
    while events_processed.load(Ordering::Relaxed) < 100 {
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    
    start.elapsed()
}

async fn bench_buffered_reading(file_size: usize) -> Duration {
    let temp_dir = TempDir::new().unwrap();
    let test_file = create_test_jsonl_file(temp_dir.path(), "test.jsonl", file_size).await;
    
    let handler = JsonlFileHandler::new().unwrap();
    
    let start = Instant::now();
    let lines = handler.read_all_lines(&test_file).await.unwrap();
    let duration = start.elapsed();
    
    // Ensure the result is used
    black_box(lines.len());
    
    duration
}

async fn bench_memory_mapped_reading(file_size: usize) -> Duration {
    let temp_dir = TempDir::new().unwrap();
    let test_file = create_test_jsonl_file(temp_dir.path(), "test.jsonl", file_size).await;
    
    let config = FileHandlerConfig {
        enable_mmap: true,
        mmap_threshold: 1024, // Force mmap for all test files
        ..Default::default()
    };
    
    let handler = JsonlFileHandler::with_config(config).unwrap();
    
    let start = Instant::now();
    let lines = handler.read_all_lines(&test_file).await.unwrap();
    let duration = start.elapsed();
    
    black_box(lines.len());
    
    duration
}

async fn bench_tail_following(file_size: usize) -> Duration {
    let temp_dir = TempDir::new().unwrap();
    let test_file = create_test_jsonl_file(temp_dir.path(), "test.jsonl", file_size / 2).await;
    
    let handler = JsonlFileHandler::new().unwrap();
    let lines_received = Arc::new(AtomicUsize::new(0));
    let counter = lines_received.clone();
    
    // Start tail following
    handler.start_tail_following(&test_file, move |_line| {
        counter.fetch_add(1, Ordering::Relaxed);
        Ok(())
    }).await.unwrap();
    
    let start = Instant::now();
    
    // Append more content to trigger tail following
    append_to_jsonl_file(&test_file, file_size / 2).await;
    
    // Wait for tail following to catch up
    tokio::time::sleep(Duration::from_millis(200)).await;
    
    handler.stop_tail_following(&test_file).await;
    
    start.elapsed()
}

async fn bench_concurrent_monitoring(file_count: usize) -> Duration {
    let temp_dirs: Vec<_> = (0..file_count).map(|_| TempDir::new().unwrap()).collect();
    let mut monitor = FileMonitor::new().unwrap();
    
    let start = Instant::now();
    
    // Start monitoring all directories concurrently
    let mut handles = Vec::new();
    for temp_dir in &temp_dirs {
        create_test_jsonl_file(temp_dir.path(), "test.jsonl", 1024).await;
        
        let temp_dir_path = temp_dir.path().to_path_buf();
        let handle = tokio::spawn(async move {
            // Simulate file activity
            let test_file = temp_dir_path.join("test.jsonl");
            for i in 0..10 {
                tokio::fs::write(&test_file, format!("update {}\n", i)).await.unwrap();
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        });
        handles.push(handle);
    }
    
    // Start monitoring
    for temp_dir in &temp_dirs {
        monitor.watch_directory(
            temp_dir.path().to_path_buf(),
            move |_event| Ok(()),
        ).await.unwrap();
    }
    
    // Wait for all file activities to complete
    for handle in handles {
        handle.await.unwrap();
    }
    
    start.elapsed()
}

async fn bench_concurrent_reading(file_count: usize) -> Duration {
    let temp_dir = TempDir::new().unwrap();
    let test_files: Vec<_> = (0..file_count).map(|i| {
        temp_dir.path().join(format!("test_{}.jsonl", i))
    }).collect();
    
    // Create test files
    for file_path in &test_files {
        create_test_jsonl_file_at(file_path, 1024).await;
    }
    
    let handler = JsonlFileHandler::new().unwrap();
    
    let start = Instant::now();
    
    // Read all files concurrently
    let handles: Vec<_> = test_files.into_iter().map(|file_path| {
        let handler = handler.clone();
        tokio::spawn(async move {
            handler.read_all_lines(&file_path).await.unwrap()
        })
    }).collect();
    
    // Wait for all reads to complete
    let results: Vec<_> = futures::future::join_all(handles).await;
    let total_lines: usize = results.into_iter()
        .map(|r| r.unwrap().len())
        .sum();
    
    black_box(total_lines);
    
    start.elapsed()
}

async fn bench_async_streaming(file_size: usize) -> Duration {
    let temp_dir = TempDir::new().unwrap();
    let test_file = create_test_jsonl_file(temp_dir.path(), "test.jsonl", file_size).await;
    
    let processor = AsyncFileProcessor::new().unwrap();
    let events_received = Arc::new(AtomicUsize::new(0));
    let counter = events_received.clone();
    
    let start = Instant::now();
    
    processor.start_streaming(
        test_file,
        move |_event| {
            counter.fetch_add(1, Ordering::Relaxed);
            Ok(())
        },
    ).await.unwrap();
    
    // Wait for processing to complete
    tokio::time::sleep(Duration::from_millis(100)).await;
    
    start.elapsed()
}

async fn bench_backpressure_handling(file_size: usize) -> Duration {
    let temp_dir = TempDir::new().unwrap();
    let test_file = create_test_jsonl_file(temp_dir.path(), "test.jsonl", file_size).await;
    
    let config = AsyncIoConfig {
        backpressure_threshold: 10, // Low threshold to trigger backpressure
        channel_buffer_size: 5,
        ..Default::default()
    };
    
    let processor = AsyncFileProcessor::with_config(config).unwrap();
    let events_received = Arc::new(AtomicUsize::new(0));
    let counter = events_received.clone();
    
    let start = Instant::now();
    
    processor.start_streaming(
        test_file,
        move |_event| {
            counter.fetch_add(1, Ordering::Relaxed);
            // Simulate slow processing to trigger backpressure
            std::thread::sleep(Duration::from_millis(1));
            Ok(())
        },
    ).await.unwrap();
    
    // Wait for backpressure handling
    tokio::time::sleep(Duration::from_millis(500)).await;
    
    start.elapsed()
}

async fn create_test_jsonl_file(dir: &Path, filename: &str, size: usize) -> PathBuf {
    let file_path = dir.join(filename);
    create_test_jsonl_file_at(&file_path, size).await;
    file_path
}

async fn create_test_jsonl_file_at(file_path: &Path, size: usize) {
    let file = File::create(file_path).unwrap();
    let mut writer = BufWriter::new(file);
    
    let line_size = JSONL_LINE_TEMPLATE.len() + 20; // Extra space for formatting
    let line_count = size / line_size;
    
    for i in 0..line_count {
        let line = format!(JSONL_LINE_TEMPLATE, i, i);
        writeln!(writer, "{}", line).unwrap();
    }
    
    writer.flush().unwrap();
}

async fn append_to_jsonl_file(file_path: &Path, additional_size: usize) {
    let mut file = fs::OpenOptions::new()
        .append(true)
        .open(file_path)
        .unwrap();
    
    let line_size = JSONL_LINE_TEMPLATE.len() + 20;
    let line_count = additional_size / line_size;
    
    for i in 1000..(1000 + line_count) { // Use different range for appended lines
        let line = format!(JSONL_LINE_TEMPLATE, i, i);
        writeln!(file, "{}", line).unwrap();
    }
    
    file.flush().unwrap();
}

criterion_group!(
    benches,
    bench_file_monitoring,
    bench_file_reading,
    bench_concurrent_operations,
    bench_platform_specific,
    bench_async_io
);
criterion_main!(benches);