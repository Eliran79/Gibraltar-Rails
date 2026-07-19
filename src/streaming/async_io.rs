//! Async I/O integration with tokio runtime for high-performance file operations
//!
//! This module provides async abstractions over file system operations with
//! proper backpressure handling, resource management, and concurrent processing.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncSeekExt, BufReader};
use tokio::fs::File;
use tokio::sync::{mpsc, Semaphore, RwLock, Notify};
use tokio::time::{interval, timeout};
use crossbeam::queue::SegQueue;
use dashmap::DashMap;

use crate::errors::GibraltarRailsError;
use super::file_handler::JsonlLine;

/// Configuration for async I/O operations
#[derive(Debug, Clone)]
pub struct AsyncIoConfig {
    /// Maximum concurrent file operations
    pub max_concurrent_ops: usize,
    /// Buffer size for async reads
    pub read_buffer_size: usize,
    /// Channel buffer size for streaming
    pub channel_buffer_size: usize,
    /// Timeout for individual file operations
    pub operation_timeout: Duration,
    /// Backpressure threshold (items in queue)
    pub backpressure_threshold: usize,
    /// Enable read-ahead for sequential access
    pub enable_readahead: bool,
    /// Read-ahead buffer size
    pub readahead_size: usize,
    /// Maximum memory usage for buffers
    pub max_buffer_memory: usize,
}

impl Default for AsyncIoConfig {
    fn default() -> Self {
        Self {
            max_concurrent_ops: 50,
            read_buffer_size: 64 * 1024, // 64KB
            channel_buffer_size: 1000,
            operation_timeout: Duration::from_secs(30),
            backpressure_threshold: 10000,
            enable_readahead: true,
            readahead_size: 256 * 1024, // 256KB
            max_buffer_memory: 10 * 1024 * 1024, // 10MB
        }
    }
}

/// Async file stream processor with backpressure handling
pub struct AsyncFileProcessor {
    /// Configuration
    config: AsyncIoConfig,
    /// Semaphore for limiting concurrent operations
    semaphore: Arc<Semaphore>,
    /// Active streaming sessions
    active_streams: Arc<DashMap<PathBuf, StreamSession>>,
    /// Memory usage tracker
    memory_tracker: Arc<RwLock<MemoryTracker>>,
    /// Backpressure notification
    backpressure_notify: Arc<Notify>,
}

/// Individual streaming session for a file
#[derive(Debug)]
struct StreamSession {
    /// File path
    path: PathBuf,
    /// Current file handle
    file: Arc<RwLock<Option<File>>>,
    /// Current position in file
    position: Arc<RwLock<u64>>,
    /// Session start time
    started_at: Instant,
    /// Lines processed
    lines_processed: Arc<RwLock<u64>>,
    /// Event sender for this session
    sender: mpsc::Sender<StreamEvent>,
    /// Session active flag
    active: Arc<RwLock<bool>>,
}

/// Memory usage tracking
#[derive(Debug, Default)]
struct MemoryTracker {
    /// Current buffer memory usage
    buffer_memory: usize,
    /// Number of active buffers
    active_buffers: usize,
    /// Peak memory usage
    peak_memory: usize,
    /// Memory allocations
    total_allocations: u64,
}

/// Events in the async streaming pipeline
#[derive(Debug)]
pub enum StreamEvent {
    /// New line read from file
    Line(JsonlLine),
    /// End of file reached
    EndOfFile(PathBuf),
    /// Error occurred
    Error(PathBuf, String),
    /// File was rotated/renamed
    FileRotated(PathBuf, PathBuf),
}

/// Async file reader with read-ahead and buffering
pub struct AsyncFileReader {
    /// Underlying file
    file: BufReader<File>,
    /// Current position
    position: u64,
    /// Read-ahead buffer
    readahead_buffer: Option<Vec<u8>>,
    /// Buffer position
    buffer_position: usize,
    /// File size
    file_size: Option<u64>,
}

/// Stream processor for handling file events asynchronously
pub struct StreamProcessor {
    /// Input event queue
    event_queue: Arc<SegQueue<StreamEvent>>,
    /// Processing workers
    workers: Vec<tokio::task::JoinHandle<()>>,
    /// Configuration
    config: AsyncIoConfig,
    /// Statistics
    stats: Arc<RwLock<ProcessingStats>>,
}

/// Processing statistics
#[derive(Debug, Default)]
struct ProcessingStats {
    /// Events processed
    events_processed: u64,
    /// Processing errors
    processing_errors: u64,
    /// Average processing time
    avg_processing_time: Duration,
    /// Current queue size
    queue_size: usize,
    /// Peak queue size
    peak_queue_size: usize,
}

impl AsyncFileProcessor {
    /// Create new async file processor
    pub fn new() -> Result<Self, GibraltarRailsError> {
        Self::with_config(AsyncIoConfig::default())
    }

    /// Create new async file processor with custom config
    pub fn with_config(config: AsyncIoConfig) -> Result<Self, GibraltarRailsError> {
        Ok(Self {
            semaphore: Arc::new(Semaphore::new(config.max_concurrent_ops)),
            config,
            active_streams: Arc::new(DashMap::new()),
            memory_tracker: Arc::new(RwLock::new(MemoryTracker::default())),
            backpressure_notify: Arc::new(Notify::new()),
        })
    }

    /// Start streaming a file asynchronously
    pub async fn start_streaming<F>(
        &self,
        file_path: PathBuf,
        callback: F,
    ) -> Result<(), GibraltarRailsError>
    where
        F: Fn(StreamEvent) -> Result<(), GibraltarRailsError> + Send + Sync + 'static,
    {
        // Check if we're already streaming this file
        if self.active_streams.contains_key(&file_path) {
            return Err(GibraltarRailsError::AsyncIo(
                format!("File is already being streamed: {:?}", file_path)
            ));
        }

        // Acquire processing permit
        let permit = self.semaphore.clone().acquire_owned().await
            .map_err(|e| GibraltarRailsError::AsyncIo(
                format!("Failed to acquire processing permit: {}", e)
            ))?;

        // Create event channel
        let (sender, mut receiver) = mpsc::channel(self.config.channel_buffer_size);

        // Create stream session
        let session = StreamSession {
            path: file_path.clone(),
            file: Arc::new(RwLock::new(None)),
            position: Arc::new(RwLock::new(0)),
            started_at: Instant::now(),
            lines_processed: Arc::new(RwLock::new(0)),
            sender: sender.clone(),
            active: Arc::new(RwLock::new(true)),
        };

        self.active_streams.insert(file_path.clone(), session);

        // Spawn file reading task
        let file_reader_task = {
            let file_path = file_path.clone();
            let sender = sender.clone();
            let config = self.config.clone();
            let memory_tracker = self.memory_tracker.clone();
            let session = self.active_streams.get(&file_path).unwrap();
            let session_file = session.file.clone();
            let session_position = session.position.clone();
            let session_active = session.active.clone();

            tokio::spawn(async move {
                if let Err(e) = Self::file_reading_loop(
                    file_path.clone(),
                    session_file,
                    session_position,
                    session_active,
                    sender.clone(),
                    config,
                    memory_tracker,
                ).await {
                    let _ = sender.send(StreamEvent::Error(
                        file_path, 
                        format!("File reading error: {}", e)
                    )).await;
                }
            })
        };

        // Spawn event processing task
        let event_processor_task = {
            let callback = Arc::new(callback);
            let file_path = file_path.clone();
            let backpressure_notify = self.backpressure_notify.clone();
            let config = self.config.clone();

            tokio::spawn(async move {
                let mut queue_size = 0;

                while let Some(event) = receiver.recv().await {
                    queue_size += 1;

                    // Handle backpressure
                    if queue_size > config.backpressure_threshold {
                        log::warn!("Backpressure detected for file: {:?}", file_path);
                        backpressure_notify.notified().await;
                        queue_size = 0; // Reset after backpressure handling
                    }

                    // Process event with timeout
                    let process_result = timeout(
                        config.operation_timeout,
                        Self::process_event(&event, &callback)
                    ).await;

                    match process_result {
                        Ok(Ok(())) => {
                            queue_size -= 1;
                        }
                        Ok(Err(e)) => {
                            log::error!("Event processing error: {}", e);
                            queue_size -= 1;
                        }
                        Err(_) => {
                            log::error!("Event processing timeout for: {:?}", file_path);
                            queue_size -= 1;
                        }
                    }

                    // Check if we should stop
                    if matches!(event, StreamEvent::EndOfFile(_) | StreamEvent::Error(_, _)) {
                        break;
                    }
                }
            })
        };

        // Hold permit until tasks complete
        tokio::spawn(async move {
            let _ = tokio::try_join!(file_reader_task, event_processor_task);
            drop(permit); // Release permit
        });

        Ok(())
    }

    /// Stop streaming a file
    pub async fn stop_streaming(&self, file_path: &Path) -> Result<(), GibraltarRailsError> {
        if let Some((_, session)) = self.active_streams.remove(file_path) {
            let mut active = session.active.write().await;
            *active = false;
            log::info!("Stopped streaming file: {:?}", file_path);
        }
        Ok(())
    }

    /// Get streaming statistics
    pub async fn get_stats(&self) -> StreamingStats {
        let memory_tracker = self.memory_tracker.read().await;
        
        StreamingStats {
            active_streams: self.active_streams.len(),
            total_memory_usage: memory_tracker.buffer_memory,
            peak_memory_usage: memory_tracker.peak_memory,
            active_buffers: memory_tracker.active_buffers,
        }
    }

    /// File reading loop implementation
    async fn file_reading_loop(
        file_path: PathBuf,
        session_file: Arc<RwLock<Option<File>>>,
        session_position: Arc<RwLock<u64>>,
        session_active: Arc<RwLock<bool>>,
        sender: mpsc::Sender<StreamEvent>,
        config: AsyncIoConfig,
        memory_tracker: Arc<RwLock<MemoryTracker>>,
    ) -> Result<(), GibraltarRailsError> {
        let mut polling_interval = interval(Duration::from_millis(100));

        loop {
            // Check if session is still active
            {
                let active = session_active.read().await;
                if !*active {
                    break;
                }
            }

            // Open file if not already open
            {
                let mut file_guard = session_file.write().await;
                if file_guard.is_none() {
                    match File::open(&file_path).await {
                        Ok(file) => {
                            *file_guard = Some(file);
                        }
                        Err(e) => {
                            log::warn!("Failed to open file {:?}: {}", file_path, e);
                            polling_interval.tick().await;
                            continue;
                        }
                    }
                }
            }

            // Read new content
            let mut file_reader = {
                let mut file_guard = session_file.write().await;
                let file = file_guard.take().unwrap();
                let position = *session_position.read().await;

                AsyncFileReader::new(file, position, config.enable_readahead, config.readahead_size)?
            };

            let lines_result = Self::read_lines_async(&mut file_reader, &file_path, &config).await;

            // Update position and put file back
            {
                *session_position.write().await = file_reader.position;
                let mut file_guard = session_file.write().await;
                *file_guard = Some(file_reader.into_file());
            }

            match lines_result {
                Ok(lines) => {
                    // Track memory usage
                    {
                        let mut tracker = memory_tracker.write().await;
                        let memory_used = lines.iter().map(|l| l.content.len()).sum::<usize>();
                        tracker.buffer_memory += memory_used;
                        tracker.active_buffers += lines.len();
                        
                        if tracker.buffer_memory > tracker.peak_memory {
                            tracker.peak_memory = tracker.buffer_memory;
                        }
                    }

                    // Send lines
                    for line in lines {
                        if sender.send(StreamEvent::Line(line)).await.is_err() {
                            // Channel closed, stop processing
                            return Ok(());
                        }
                    }
                }
                Err(e) => {
                    log::error!("Error reading lines from {:?}: {}", file_path, e);
                    let _ = sender.send(StreamEvent::Error(file_path.clone(), e.to_string())).await;
                    break;
                }
            }

            polling_interval.tick().await;
        }

        let _ = sender.send(StreamEvent::EndOfFile(file_path)).await;
        Ok(())
    }

    /// Process a single stream event
    async fn process_event<F>(
        event: &StreamEvent,
        callback: &Arc<F>,
    ) -> Result<(), GibraltarRailsError>
    where
        F: Fn(StreamEvent) -> Result<(), GibraltarRailsError> + Send + Sync + 'static,
    {
        match event {
            StreamEvent::Line(line) => {
                callback(StreamEvent::Line(line.clone()))?;
            }
            StreamEvent::EndOfFile(path) => {
                callback(StreamEvent::EndOfFile(path.clone()))?;
            }
            StreamEvent::Error(path, error) => {
                callback(StreamEvent::Error(path.clone(), error.clone()))?;
            }
            StreamEvent::FileRotated(old_path, new_path) => {
                callback(StreamEvent::FileRotated(old_path.clone(), new_path.clone()))?;
            }
        }
        Ok(())
    }

    /// Read lines asynchronously from file reader
    async fn read_lines_async(
        reader: &mut AsyncFileReader,
        file_path: &Path,
        config: &AsyncIoConfig,
    ) -> Result<Vec<JsonlLine>, GibraltarRailsError> {
        let mut lines = Vec::new();
        let mut line_number = 0;
        let start_position = reader.position;

        // Read lines with timeout
        let read_result = timeout(
            config.operation_timeout,
            Self::read_lines_inner(reader, &mut lines, &mut line_number, start_position)
        ).await;

        match read_result {
            Ok(Ok(())) => Ok(lines),
            Ok(Err(e)) => Err(e),
            Err(_) => Err(GibraltarRailsError::AsyncIo(
                format!("Timeout reading from file: {:?}", file_path)
            )),
        }
    }

    /// Inner line reading implementation
    async fn read_lines_inner(
        reader: &mut AsyncFileReader,
        lines: &mut Vec<JsonlLine>,
        line_number: &mut u64,
        start_position: u64,
    ) -> Result<(), GibraltarRailsError> {
        let mut buffer = String::new();
        let mut current_position = start_position;

        loop {
            buffer.clear();
            
            match reader.read_line(&mut buffer).await {
                Ok(0) => break, // EOF
                Ok(bytes_read) => {
                    // Remove trailing newline
                    if buffer.ends_with('\n') {
                        buffer.pop();
                        if buffer.ends_with('\r') {
                            buffer.pop();
                        }
                    }

                    if !buffer.is_empty() {
                        let line = JsonlLine {
                            content: buffer.clone(),
                            line_number: *line_number,
                            byte_offset: current_position,
                            byte_length: bytes_read as u64,
                            read_at: Instant::now(),
                        };
                        lines.push(line);
                    }

                    *line_number += 1;
                    current_position += bytes_read as u64;
                }
                Err(e) => {
                    return Err(GibraltarRailsError::AsyncIo(
                        format!("Failed to read line: {}", e)
                    ));
                }
            }
        }

        Ok(())
    }
}

impl AsyncFileReader {
    /// Create new async file reader
    pub fn new(
        file: File,
        initial_position: u64,
        enable_readahead: bool,
        readahead_size: usize,
    ) -> Result<Self, GibraltarRailsError> {
        let reader = BufReader::with_capacity(64 * 1024, file);
        
        // Seek to initial position
        if initial_position > 0 {
            // Note: We'll need to handle this in async context
        }

        let readahead_buffer = if enable_readahead {
            Some(Vec::with_capacity(readahead_size))
        } else {
            None
        };

        Ok(Self {
            file: reader,
            position: initial_position,
            readahead_buffer,
            buffer_position: 0,
            file_size: None,
        })
    }

    /// Read a line asynchronously
    pub async fn read_line(&mut self, buffer: &mut String) -> tokio::io::Result<usize> {
        if self.position > 0 && self.buffer_position == 0 {
            // Seek to position on first read
            self.file.seek(tokio::io::SeekFrom::Start(self.position)).await?;
        }

        let bytes_read = self.file.read_line(buffer).await?;
        self.position += bytes_read as u64;
        Ok(bytes_read)
    }

    /// Get the underlying file
    pub fn into_file(self) -> File {
        self.file.into_inner()
    }
}

/// Statistics for async streaming operations
#[derive(Debug, Clone)]
pub struct StreamingStats {
    /// Number of active streams
    pub active_streams: usize,
    /// Total memory usage for buffers
    pub total_memory_usage: usize,
    /// Peak memory usage
    pub peak_memory_usage: usize,
    /// Number of active buffers
    pub active_buffers: usize,
}

impl Clone for AsyncFileProcessor {
    fn clone(&self) -> Self {
        Self {
            config: self.config.clone(),
            semaphore: self.semaphore.clone(),
            active_streams: self.active_streams.clone(),
            memory_tracker: self.memory_tracker.clone(),
            backpressure_notify: self.backpressure_notify.clone(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::NamedTempFile;
    use tokio::io::AsyncWriteExt;

    #[tokio::test]
    async fn test_async_processor_creation() {
        let processor = AsyncFileProcessor::new();
        assert!(processor.is_ok());
    }

    #[tokio::test]
    async fn test_file_streaming() {
        let mut temp_file = NamedTempFile::new().unwrap();
        tokio::fs::write(&temp_file, b"line1\nline2\nline3\n").await.unwrap();

        let processor = AsyncFileProcessor::new().unwrap();
        let lines_received = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let counter = lines_received.clone();

        let result = processor.start_streaming(
            temp_file.path().to_path_buf(),
            move |event| {
                if matches!(event, StreamEvent::Line(_)) {
                    counter.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                }
                Ok(())
            },
        ).await;

        assert!(result.is_ok());

        // Give some time for processing
        tokio::time::sleep(Duration::from_millis(200)).await;

        let count = lines_received.load(std::sync::atomic::Ordering::Relaxed);
        assert!(count > 0);
    }

    #[tokio::test]
    async fn test_backpressure_handling() {
        let config = AsyncIoConfig {
            backpressure_threshold: 10, // Low threshold for testing
            ..Default::default()
        };

        let processor = AsyncFileProcessor::with_config(config).unwrap();
        assert!(processor.config.backpressure_threshold == 10);
    }

    #[tokio::test]
    async fn test_concurrent_streaming() {
        let processor = AsyncFileProcessor::new().unwrap();
        
        // Create multiple temp files
        let temp_files: Vec<_> = (0..3).map(|_| NamedTempFile::new().unwrap()).collect();
        
        // Start streaming all files concurrently
        let mut handles = Vec::new();
        
        for temp_file in &temp_files {
            tokio::fs::write(&temp_file, b"test content\n").await.unwrap();
            
            let processor = processor.clone();
            let path = temp_file.path().to_path_buf();
            
            let handle = tokio::spawn(async move {
                processor.start_streaming(path, |_| Ok(())).await
            });
            
            handles.push(handle);
        }
        
        // Wait for all to complete
        for handle in handles {
            let result = handle.await.unwrap();
            assert!(result.is_ok());
        }
    }

    #[tokio::test]
    async fn test_memory_tracking() {
        let processor = AsyncFileProcessor::new().unwrap();
        let stats = processor.get_stats().await;
        
        // Should start with zero usage
        assert_eq!(stats.active_streams, 0);
        assert_eq!(stats.total_memory_usage, 0);
    }
}