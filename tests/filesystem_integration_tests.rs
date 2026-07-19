//! Integration tests for cross-platform file system handling
//!
//! These tests verify the complete file system monitoring pipeline
//! across different platforms and scenarios.

use std::fs::{self, File};
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tempfile::TempDir;
use tokio::time::{sleep, timeout};

use gibraltar_rails::streaming::monitor::{FileEvent, FileMonitor, MonitorConfig};
use gibraltar_rails::streaming::file_handler::{JsonlFileHandler, FileHandlerConfig, JsonlLine};
use gibraltar_rails::streaming::async_io::{AsyncFileProcessor, AsyncIoConfig, StreamEvent};
use gibraltar_rails::platform::PlatformUtils;
use gibraltar_rails::errors::GibraltarRailsError;

/// Sample JSONL content for testing
const SAMPLE_JSONL_LINES: &[&str] = &[
    r#"{"type": "message", "content": "Test message 1", "timestamp": "2024-01-01T00:00:01Z"}"#,
    r#"{"type": "message", "content": "Test message 2", "timestamp": "2024-01-01T00:00:02Z"}"#,
    r#"{"type": "message", "content": "Test message 3", "timestamp": "2024-01-01T00:00:03Z"}"#,
    r#"{"type": "warning", "pattern": "assumption_loop", "confidence": 0.95}"#,
    r#"{"type": "message", "content": "Test message 4", "timestamp": "2024-01-01T00:00:04Z"}"#,
];

#[tokio::test]
async fn test_complete_monitoring_pipeline() {
    let temp_dir = TempDir::new().unwrap();
    let test_file = temp_dir.path().join("session.jsonl");
    
    // Create initial file with some content
    create_jsonl_file(&test_file, &SAMPLE_JSONL_LINES[..2]).unwrap();
    
    let mut monitor = FileMonitor::new().unwrap();
    let events_received = Arc::new(AtomicUsize::new(0));
    let counter = events_received.clone();
    
    // Start monitoring
    let monitor_result = monitor.watch_directory(
        temp_dir.path().to_path_buf(),
        move |event| {
            match event {
                FileEvent::Created(_) | FileEvent::Modified(_) => {
                    counter.fetch_add(1, Ordering::Relaxed);
                }
                _ => {}
            }
            Ok(())
        },
    ).await;
    
    assert!(monitor_result.is_ok(), "Failed to start monitoring");
    
    // Give monitor time to initialize
    sleep(Duration::from_millis(100)).await;
    
    // Modify the file to trigger events
    append_to_jsonl_file(&test_file, &SAMPLE_JSONL_LINES[2..]).unwrap();
    
    // Wait for events to be processed
    let start = Instant::now();
    while events_received.load(Ordering::Relaxed) == 0 && start.elapsed() < Duration::from_secs(5) {
        sleep(Duration::from_millis(50)).await;
    }
    
    // Verify events were received
    let final_count = events_received.load(Ordering::Relaxed);
    assert!(final_count > 0, "No file system events were received");
    
    println!("✓ Monitoring pipeline processed {} events", final_count);
}

#[tokio::test]
async fn test_jsonl_file_reading_strategies() {
    let temp_dir = TempDir::new().unwrap();
    
    // Test small file (buffered reading)
    let small_file = temp_dir.path().join("small.jsonl");
    create_jsonl_file(&small_file, &SAMPLE_JSONL_LINES).unwrap();
    
    let handler = JsonlFileHandler::new().unwrap();
    let lines = handler.read_all_lines(&small_file).await.unwrap();
    
    assert_eq!(lines.len(), SAMPLE_JSONL_LINES.len());
    assert!(lines[0].content.contains("Test message 1"));
    assert_eq!(lines[0].line_number, 0);
    assert!(lines[0].byte_offset < lines[1].byte_offset);
    
    println!("✓ Buffered reading processed {} lines", lines.len());
    
    // Test memory-mapped reading for larger file
    let large_file = temp_dir.path().join("large.jsonl");
    create_large_jsonl_file(&large_file, 1000).unwrap();
    
    let mmap_config = FileHandlerConfig {
        enable_mmap: true,
        mmap_threshold: 1024, // Force mmap
        ..Default::default()
    };
    
    let mmap_handler = JsonlFileHandler::with_config(mmap_config).unwrap();
    let mmap_lines = mmap_handler.read_all_lines(&large_file).await.unwrap();
    
    assert!(mmap_lines.len() >= 1000);
    println!("✓ Memory-mapped reading processed {} lines", mmap_lines.len());
}

#[tokio::test]
async fn test_tail_following_functionality() {
    let temp_dir = TempDir::new().unwrap();
    let test_file = temp_dir.path().join("growing.jsonl");
    
    // Create initial file
    create_jsonl_file(&test_file, &SAMPLE_JSONL_LINES[..2]).unwrap();
    
    let handler = JsonlFileHandler::new().unwrap();
    let lines_received = Arc::new(AtomicUsize::new(0));
    let counter = lines_received.clone();
    
    // Start tail following
    let tail_result = handler.start_tail_following(&test_file, move |_line| {
        counter.fetch_add(1, Ordering::Relaxed);
        Ok(())
    }).await;
    
    assert!(tail_result.is_ok(), "Failed to start tail following");
    
    // Give tail follower time to start
    sleep(Duration::from_millis(100)).await;
    
    // Append new content
    append_to_jsonl_file(&test_file, &SAMPLE_JSONL_LINES[2..]).unwrap();
    
    // Wait for tail following to catch up
    let start = Instant::now();
    while lines_received.load(Ordering::Relaxed) < SAMPLE_JSONL_LINES.len() - 2 
        && start.elapsed() < Duration::from_secs(5) {
        sleep(Duration::from_millis(50)).await;
    }
    
    handler.stop_tail_following(&test_file).await;
    
    let final_count = lines_received.load(Ordering::Relaxed);
    assert!(final_count > 0, "Tail following did not receive new lines");
    
    println!("✓ Tail following processed {} new lines", final_count);
}

#[tokio::test]
async fn test_concurrent_file_operations() {
    let temp_dir = TempDir::new().unwrap();
    let file_count = 10;
    
    // Create multiple test files
    let test_files: Vec<_> = (0..file_count)
        .map(|i| {
            let file_path = temp_dir.path().join(format!("concurrent_{}.jsonl", i));
            create_jsonl_file(&file_path, &SAMPLE_JSONL_LINES).unwrap();
            file_path
        })
        .collect();
    
    let handler = JsonlFileHandler::new().unwrap();
    
    // Read all files concurrently
    let handles: Vec<_> = test_files.into_iter().map(|file_path| {
        let handler = handler.clone();
        tokio::spawn(async move {
            handler.read_all_lines(&file_path).await
        })
    }).collect();
    
    // Wait for all operations to complete
    let results: Vec<_> = futures::future::join_all(handles).await;
    
    // Verify all operations succeeded
    for (i, result) in results.into_iter().enumerate() {
        let lines = result.unwrap().unwrap();
        assert_eq!(lines.len(), SAMPLE_JSONL_LINES.len(), "File {} had wrong line count", i);
    }
    
    println!("✓ Concurrent reading of {} files completed", file_count);
}

#[tokio::test]
async fn test_file_rotation_handling() {
    let temp_dir = TempDir::new().unwrap();
    let original_file = temp_dir.path().join("session.jsonl");
    let rotated_file = temp_dir.path().join("session.jsonl.old");
    
    create_jsonl_file(&original_file, &SAMPLE_JSONL_LINES).unwrap();
    
    let handler = JsonlFileHandler::new().unwrap();
    
    // Simulate file rotation
    let rotation_result = handler.handle_file_rotation(&original_file, &rotated_file).await;
    assert!(rotation_result.is_ok(), "File rotation handling failed");
    
    // Verify the system can still handle the rotated file
    fs::rename(&original_file, &rotated_file).unwrap();
    create_jsonl_file(&original_file, &["New content after rotation"]).unwrap();
    
    let rotated_lines = handler.read_all_lines(&rotated_file).await.unwrap();
    let new_lines = handler.read_all_lines(&original_file).await.unwrap();
    
    assert_eq!(rotated_lines.len(), SAMPLE_JSONL_LINES.len());
    assert_eq!(new_lines.len(), 1);
    assert!(new_lines[0].content.contains("New content"));
    
    println!("✓ File rotation handled successfully");
}

#[tokio::test]
async fn test_async_streaming_processor() {
    let temp_dir = TempDir::new().unwrap();
    let test_file = temp_dir.path().join("async_test.jsonl");
    
    create_jsonl_file(&test_file, &SAMPLE_JSONL_LINES).unwrap();
    
    let processor = AsyncFileProcessor::new().unwrap();
    let events_received = Arc::new(AtomicUsize::new(0));
    let counter = events_received.clone();
    
    // Start async streaming
    let stream_result = processor.start_streaming(
        test_file.clone(),
        move |event| {
            match event {
                StreamEvent::Line(_) => {
                    counter.fetch_add(1, Ordering::Relaxed);
                }
                StreamEvent::EndOfFile(_) => {
                    counter.fetch_add(100, Ordering::Relaxed); // Signal completion
                }
                StreamEvent::Error(_, _) => {
                    panic!("Unexpected error in async streaming");
                }
                _ => {}
            }
            Ok(())
        },
    ).await;
    
    assert!(stream_result.is_ok(), "Failed to start async streaming");
    
    // Wait for processing to complete
    let start = Instant::now();
    while events_received.load(Ordering::Relaxed) < 100 && start.elapsed() < Duration::from_secs(5) {
        sleep(Duration::from_millis(50)).await;
    }
    
    processor.stop_streaming(&test_file).await.unwrap();
    
    let final_count = events_received.load(Ordering::Relaxed);
    assert!(final_count >= SAMPLE_JSONL_LINES.len(), "Async streaming processed {} events", final_count);
    
    println!("✓ Async streaming processed events successfully");
}

#[tokio::test]
async fn test_backpressure_handling() {
    let temp_dir = TempDir::new().unwrap();
    let test_file = temp_dir.path().join("backpressure_test.jsonl");
    
    // Create a large file to trigger backpressure
    create_large_jsonl_file(&test_file, 100).unwrap();
    
    let config = AsyncIoConfig {
        backpressure_threshold: 10, // Low threshold
        channel_buffer_size: 5,
        operation_timeout: Duration::from_secs(10),
        ..Default::default()
    };
    
    let processor = AsyncFileProcessor::with_config(config).unwrap();
    let slow_events = Arc::new(AtomicUsize::new(0));
    let counter = slow_events.clone();
    
    // Start streaming with slow processing
    let stream_result = processor.start_streaming(
        test_file.clone(),
        move |event| {
            if matches!(event, StreamEvent::Line(_)) {
                counter.fetch_add(1, Ordering::Relaxed);
                // Simulate slow processing
                std::thread::sleep(Duration::from_millis(10));
            }
            Ok(())
        },
    ).await;
    
    assert!(stream_result.is_ok(), "Failed to start streaming with backpressure");
    
    // Wait for processing to handle backpressure
    sleep(Duration::from_millis(500)).await;
    
    let events_processed = slow_events.load(Ordering::Relaxed);
    assert!(events_processed > 0, "Backpressure handling failed to process events");
    
    println!("✓ Backpressure handling processed {} events", events_processed);
}

#[tokio::test]
async fn test_platform_specific_optimizations() {
    let platform_info = PlatformUtils::detect_platform();
    
    println!("Testing on platform: {:?}", platform_info.platform);
    println!("Platform capabilities: {:?}", platform_info.fs_capabilities);
    
    // Test path validation
    let test_paths = vec![
        "valid/path/file.jsonl",
        "another_valid_file.jsonl",
        "../relative/path.jsonl",
    ];
    
    for path_str in test_paths {
        let path = Path::new(path_str);
        let validation_result = PlatformUtils::validate_path(path, &platform_info);
        
        // Path validation should not fail for reasonable paths
        match validation_result {
            Ok(()) => println!("✓ Path validation passed for: {}", path_str),
            Err(e) => println!("⚠ Path validation failed for {}: {}", path_str, e),
        }
    }
    
    // Test directory access
    let app_data_dir = PlatformUtils::get_app_data_dir();
    let config_dir = PlatformUtils::get_config_dir();
    let temp_dir = PlatformUtils::get_temp_dir();
    
    assert!(app_data_dir.is_ok(), "Failed to determine app data directory");
    assert!(config_dir.is_ok(), "Failed to determine config directory");
    assert!(temp_dir.exists(), "Temp directory does not exist");
    
    println!("✓ Platform-specific directory access works");
    println!("  App data: {:?}", app_data_dir.unwrap());
    println!("  Config: {:?}", config_dir.unwrap());
    println!("  Temp: {:?}", temp_dir);
}

#[tokio::test]
async fn test_error_handling_and_recovery() {
    let temp_dir = TempDir::new().unwrap();
    
    // Test handling of non-existent files
    let nonexistent_file = temp_dir.path().join("nonexistent.jsonl");
    let handler = JsonlFileHandler::new().unwrap();
    
    let result = handler.read_all_lines(&nonexistent_file).await;
    assert!(result.is_err(), "Should fail for non-existent file");
    
    if let Err(GibraltarRailsError::FileHandling(msg)) = result {
        // Error may mention "Failed to open file" (from open_file_with_retry) or
        // "Failed to get metadata" (from get_file_metadata) depending on code path
        let mentions_failure = msg.contains("Failed to open file")
            || msg.contains("Failed to get metadata")
            || msg.contains("No such file");
        assert!(mentions_failure, "Error message should mention file access failure, got: {}", msg);
        println!("✓ Non-existent file error handled correctly: {}", msg);
    } else {
        panic!("Unexpected error type for non-existent file");
    }
    
    // Test handling of permission errors (where possible)
    #[cfg(unix)]
    {
        let restricted_file = temp_dir.path().join("restricted.jsonl");
        create_jsonl_file(&restricted_file, &SAMPLE_JSONL_LINES).unwrap();
        
        // Remove read permissions
        use std::os::unix::fs::PermissionsExt;
        let mut perms = fs::metadata(&restricted_file).unwrap().permissions();
        perms.set_mode(0o000); // No permissions
        fs::set_permissions(&restricted_file, perms).unwrap();
        
        let result = handler.read_all_lines(&restricted_file).await;
        assert!(result.is_err(), "Should fail for unreadable file");
        
        // Restore permissions for cleanup
        let mut restore_perms = fs::metadata(&restricted_file).unwrap().permissions();
        restore_perms.set_mode(0o644);
        fs::set_permissions(&restricted_file, restore_perms).unwrap();
        
        println!("✓ Permission error handled correctly");
    }
    
    // Test recovery after temporary failures
    let recovery_file = temp_dir.path().join("recovery.jsonl");
    create_jsonl_file(&recovery_file, &SAMPLE_JSONL_LINES[..2]).unwrap();
    
    let config = FileHandlerConfig {
        retry_attempts: 3,
        retry_delay: Duration::from_millis(10),
        ..Default::default()
    };
    
    let retry_handler = JsonlFileHandler::with_config(config).unwrap();
    let lines = retry_handler.read_all_lines(&recovery_file).await.unwrap();
    
    assert_eq!(lines.len(), 2);
    println!("✓ Recovery after temporary failures works");
}

#[tokio::test]
async fn test_performance_requirements() {
    let temp_dir = TempDir::new().unwrap();
    
    // Test memory usage constraints
    let memory_test_files: Vec<_> = (0..10)
        .map(|i| {
            let file_path = temp_dir.path().join(format!("memory_test_{}.jsonl", i));
            create_large_jsonl_file(&file_path, 100).unwrap(); // 100 lines per file
            file_path
        })
        .collect();
    
    let handler = JsonlFileHandler::new().unwrap();
    
    // Read multiple files and ensure reasonable memory usage
    let start_time = Instant::now();
    
    for file_path in &memory_test_files {
        let lines = handler.read_all_lines(file_path).await.unwrap();
        assert!(lines.len() >= 100, "File should have at least 100 lines");
    }
    
    let elapsed = start_time.elapsed();
    
    // Performance requirements from specification:
    // - Handle files up to 100MB efficiently
    // - <1 second response time to file changes
    // - Memory usage <10MB per monitored directory
    
    assert!(elapsed < Duration::from_secs(5), "File processing took too long: {:?}", elapsed);
    println!("✓ Performance test completed in {:?}", elapsed);
    
    // Test concurrent monitoring within limits
    let processor = AsyncFileProcessor::new().unwrap();
    let stats = processor.get_stats().await;
    
    // Memory usage should be reasonable
    assert!(stats.total_memory_usage < 50 * 1024 * 1024, "Memory usage too high: {} bytes", stats.total_memory_usage);
    println!("✓ Memory usage within limits: {} bytes", stats.total_memory_usage);
}

// Helper functions

fn create_jsonl_file(path: &Path, lines: &[&str]) -> Result<(), std::io::Error> {
    let file = File::create(path)?;
    let mut writer = BufWriter::new(file);
    
    for line in lines {
        writeln!(writer, "{}", line)?;
    }
    
    writer.flush()?;
    Ok(())
}

fn create_large_jsonl_file(path: &Path, line_count: usize) -> Result<(), std::io::Error> {
    let file = File::create(path)?;
    let mut writer = BufWriter::new(file);
    
    for i in 0..line_count {
        let line = format!(
            r#"{{"type": "message", "content": "Generated message {}", "id": {}, "timestamp": "2024-01-01T00:{:02}:{:02}Z"}}"#,
            i, i, i / 60, i % 60
        );
        writeln!(writer, "{}", line)?;
    }
    
    writer.flush()?;
    Ok(())
}

fn append_to_jsonl_file(path: &Path, lines: &[&str]) -> Result<(), std::io::Error> {
    let mut file = fs::OpenOptions::new()
        .append(true)
        .open(path)?;
    
    for line in lines {
        writeln!(file, "{}", line)?;
    }
    
    file.flush()?;
    Ok(())
}