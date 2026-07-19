//! JSONL file handling for Claude Code session files
//!
//! This module provides specialized file handling for Claude Code JSONL files with:
//! - Full file reading on modification events (Claude Code overwrites files)
//! - Memory-mapped file access for large files
//! - Deduplication handling for Claude Code's conversation history bug
//! - Concurrent reader/writer coordination
//! - Cross-platform file locking strategies
//!
//! Note: Claude Code does NOT append to files - it completely overwrites them
//! with duplicated conversation history, so traditional tail-following doesn't work.

use std::collections::{HashMap, VecDeque};
use std::fs::File;
use std::io::{BufRead, BufReader, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use memmap2::{Mmap, MmapOptions};
use tokio::sync::{Mutex, RwLock, Semaphore};
use tokio::time::{interval, sleep};
use dashmap::DashMap;

use crate::errors::GibraltarRailsError;

/// Configuration for JSONL file handling
#[derive(Debug, Clone)]
pub struct FileHandlerConfig {
    /// Buffer size for reading files
    pub buffer_size: usize,
    /// Maximum file size for memory mapping
    pub mmap_threshold: u64,
    /// Polling interval for file changes
    pub poll_interval: Duration,
    /// Maximum number of concurrent file operations
    pub max_concurrent_operations: usize,
    /// Enable memory-mapped file access
    pub enable_mmap: bool,
    /// Enable file locking (may impact performance)
    pub enable_file_locking: bool,
    /// Maximum lines to buffer for tail-following
    pub max_buffer_lines: usize,
    /// Retry attempts for file access
    pub retry_attempts: usize,
    /// Retry delay between attempts
    pub retry_delay: Duration,
}

impl Default for FileHandlerConfig {
    fn default() -> Self {
        Self {
            buffer_size: 64 * 1024, // 64KB
            mmap_threshold: 10 * 1024 * 1024, // 10MB
            poll_interval: Duration::from_millis(100),
            max_concurrent_operations: 50,
            enable_mmap: true,
            enable_file_locking: false, // Disabled for performance
            max_buffer_lines: 10000,
            retry_attempts: 3,
            retry_delay: Duration::from_millis(50),
        }
    }
}

/// High-performance JSONL file handler with advanced features
pub struct JsonlFileHandler {
    /// Configuration settings
    config: FileHandlerConfig,
    /// Active file sessions
    active_sessions: Arc<DashMap<PathBuf, FileSession>>,
    /// Concurrency control
    semaphore: Arc<Semaphore>,
    /// Memory-mapped files cache
    mmap_cache: Arc<RwLock<HashMap<PathBuf, Arc<Mmap>>>>,
    /// File metadata cache
    metadata_cache: Arc<RwLock<HashMap<PathBuf, FileMetadata>>>,
    /// Tail following sessions
    tail_sessions: Arc<DashMap<PathBuf, TailSession>>,
}

/// Individual file handling session
#[derive(Debug)]
struct FileSession {
    /// File path
    path: PathBuf,
    /// Current file handle
    file: Arc<Mutex<Option<File>>>,
    /// Current read position
    position: Arc<Mutex<u64>>,
    /// Session start time
    started_at: Instant,
    /// Lines read counter
    lines_read: Arc<Mutex<u64>>,
    /// Last modification time
    last_modified: Arc<Mutex<Option<std::time::SystemTime>>>,
}

/// Cached file metadata
#[derive(Debug, Clone)]
struct FileMetadata {
    /// File size in bytes
    size: u64,
    /// Last modification time
    modified: std::time::SystemTime,
    /// File device/inode (for detecting moves/renames)
    #[cfg(unix)]
    device: u64,
    #[cfg(unix)]
    inode: u64,
    /// Cached at timestamp
    cached_at: Instant,
}

/// Tail-following session for actively growing files
#[derive(Debug)]
struct TailSession {
    /// File path being tailed
    path: PathBuf,
    /// Current tail position
    position: u64,
    /// Lines buffer
    buffer: VecDeque<String>,
    /// Maximum buffer size
    max_buffer_size: usize,
    /// Last activity
    last_activity: Instant,
    /// Follow mode active
    following: bool,
}

/// File reading strategy based on file characteristics
#[derive(Debug, Clone, Copy)]
enum ReadingStrategy {
    /// Standard buffered reading
    Buffered,
    /// Memory-mapped file access
    MemoryMapped,
    /// Tail-following for growing files
    TailFollowing,
}

/// JSONL line with metadata
#[derive(Debug, Clone)]
pub struct JsonlLine {
    /// Raw line content
    pub content: String,
    /// Line number in file
    pub line_number: u64,
    /// Byte offset in file
    pub byte_offset: u64,
    /// Line length in bytes
    pub byte_length: u64,
    /// Timestamp when line was read
    pub read_at: Instant,
}

impl JsonlFileHandler {
    /// Create a new JSONL file handler with default configuration
    pub fn new() -> Result<Self, GibraltarRailsError> {
        Self::with_config(FileHandlerConfig::default())
    }

    /// Create a new JSONL file handler with custom configuration
    pub fn with_config(config: FileHandlerConfig) -> Result<Self, GibraltarRailsError> {
        Ok(Self {
            semaphore: Arc::new(Semaphore::new(config.max_concurrent_operations)),
            config,
            active_sessions: Arc::new(DashMap::new()),
            mmap_cache: Arc::new(RwLock::new(HashMap::new())),
            metadata_cache: Arc::new(RwLock::new(HashMap::new())),
            tail_sessions: Arc::new(DashMap::new()),
        })
    }

    /// Read all lines from a JSONL file efficiently
    pub async fn read_all_lines<P: AsRef<Path>>(
        &self,
        file_path: P,
    ) -> Result<Vec<JsonlLine>, GibraltarRailsError> {
        let path = file_path.as_ref().to_path_buf();
        
        // Acquire semaphore permit
        let _permit = self.semaphore.acquire().await
            .map_err(|e| GibraltarRailsError::FileHandling(
                format!("Failed to acquire file operation permit: {}", e)
            ))?;

        // For Claude Code files, always read the entire file and deduplicate
        self.read_claude_session_file(&path).await
    }
    
    /// Read a Claude Code session file with deduplication
    /// Claude Code overwrites files with duplicated conversation history
    pub async fn read_claude_session_file<P: AsRef<Path>>(
        &self,
        file_path: P,
    ) -> Result<Vec<JsonlLine>, GibraltarRailsError> {
        let path = file_path.as_ref().to_path_buf();
        
        // Determine optimal reading strategy based on file size
        let metadata = self.get_file_metadata(&path).await?;
        let strategy = if self.config.enable_mmap && metadata.size >= self.config.mmap_threshold {
            ReadingStrategy::MemoryMapped
        } else {
            ReadingStrategy::Buffered
        };
        
        // Read all lines
        let all_lines = match strategy {
            ReadingStrategy::MemoryMapped => self.read_lines_mmap(&path).await?,
            _ => self.read_lines_buffered(&path).await?,
        };
        
        // Deduplicate by UUID (Claude Code bug)
        self.deduplicate_lines(all_lines)
    }
    
    /// Deduplicate JSONL lines by UUID to handle Claude Code's conversation history bug
    fn deduplicate_lines(&self, lines: Vec<JsonlLine>) -> Result<Vec<JsonlLine>, GibraltarRailsError> {
        let mut seen_uuids = std::collections::HashSet::new();
        let mut deduplicated = Vec::new();
        
        for line in lines {
            // Try to parse as JSON to extract UUID
            match serde_json::from_str::<serde_json::Value>(&line.content) {
                Ok(json) => {
                    if let Some(uuid) = json.get("uuid").and_then(|v| v.as_str()) {
                        // Only keep the first occurrence of each UUID
                        if seen_uuids.insert(uuid.to_string()) {
                            deduplicated.push(line);
                        } else {
                            log::debug!("Skipping duplicate UUID: {}", uuid);
                        }
                    } else {
                        // No UUID, keep the line
                        deduplicated.push(line);
                    }
                }
                Err(_) => {
                    // Not valid JSON, keep the line anyway
                    deduplicated.push(line);
                }
            }
        }
        
        let original_count = seen_uuids.len() + (deduplicated.len() - seen_uuids.len());
        let deduplicated_count = deduplicated.len();
        
        if original_count != deduplicated_count {
            log::info!("Deduplicated {} lines to {} lines", original_count, deduplicated_count);
        }
        
        Ok(deduplicated)
    }

    /// Start tail-following a JSONL file for new lines
    pub async fn start_tail_following<P: AsRef<Path>, F>(
        &self,
        file_path: P,
        callback: F,
    ) -> Result<(), GibraltarRailsError>
    where
        F: Fn(JsonlLine) -> Result<(), GibraltarRailsError> + Send + Sync + 'static,
    {
        let path = file_path.as_ref().to_path_buf();
        
        // Check if file exists and get initial metadata
        let metadata = self.get_file_metadata(&path).await?;
        let initial_size = metadata.size;

        // Create tail session
        let tail_session = TailSession {
            path: path.clone(),
            position: initial_size, // Start from end of file
            buffer: VecDeque::with_capacity(self.config.max_buffer_lines),
            max_buffer_size: self.config.max_buffer_lines,
            last_activity: Instant::now(),
            following: true,
        };

        self.tail_sessions.insert(path.clone(), tail_session);

        // Spawn tail-following task
        let handler = self.clone();
        let callback = Arc::new(callback);
        tokio::spawn(async move {
            handler.tail_following_loop(path, callback).await;
        });

        Ok(())
    }

    /// Stop tail-following a file
    pub async fn stop_tail_following<P: AsRef<Path>>(&self, file_path: P) {
        let path = file_path.as_ref().to_path_buf();
        
        if let Some((_, mut session)) = self.tail_sessions.remove(&path) {
            session.following = false;
            log::info!("Stopped tail-following: {:?}", path);
        }
    }

    /// Read new lines from a file since last position
    pub async fn read_new_lines<P: AsRef<Path>>(
        &self,
        file_path: P,
        last_position: u64,
    ) -> Result<(Vec<JsonlLine>, u64), GibraltarRailsError> {
        let path = file_path.as_ref().to_path_buf();
        
        // Open file with retry logic
        let file = self.open_file_with_retry(&path).await?;
        let mut reader = BufReader::with_capacity(self.config.buffer_size, file);
        
        // Seek to last position
        reader.seek(SeekFrom::Start(last_position))
            .map_err(|e| GibraltarRailsError::FileHandling(
                format!("Failed to seek to position {} in {:?}: {}", last_position, path, e)
            ))?;

        let mut lines = Vec::new();
        let mut current_position = last_position;
        let mut line_number = 0; // We don't track absolute line numbers in this mode
        
        loop {
            let mut line = String::new();
            let bytes_read = reader.read_line(&mut line)
                .map_err(|e| GibraltarRailsError::FileHandling(
                    format!("Failed to read line from {:?}: {}", path, e)
                ))?;
            
            if bytes_read == 0 {
                break; // EOF
            }
            
            // Remove trailing newline
            if line.ends_with('\n') {
                line.pop();
                if line.ends_with('\r') {
                    line.pop();
                }
            }
            
            if !line.is_empty() {
                let jsonl_line = JsonlLine {
                    content: line,
                    line_number,
                    byte_offset: current_position,
                    byte_length: bytes_read as u64,
                    read_at: Instant::now(),
                };
                lines.push(jsonl_line);
            }
            
            current_position += bytes_read as u64;
            line_number += 1;
        }
        
        Ok((lines, current_position))
    }

    /// Handle file rotation (when files are renamed/moved)
    pub async fn handle_file_rotation<P: AsRef<Path>>(
        &self,
        old_path: P,
        new_path: P,
    ) -> Result<(), GibraltarRailsError> {
        let old_path = old_path.as_ref().to_path_buf();
        let new_path = new_path.as_ref().to_path_buf();
        
        log::info!("Handling file rotation: {:?} -> {:?}", old_path, new_path);
        
        // Update active sessions
        if let Some((_, session)) = self.active_sessions.remove(&old_path) {
            let mut new_session = session;
            new_session.path = new_path.clone();
            self.active_sessions.insert(new_path.clone(), new_session);
        }
        
        // Update tail sessions
        if let Some((_, mut tail_session)) = self.tail_sessions.remove(&old_path) {
            tail_session.path = new_path.clone();
            // Reset position to start following from beginning of new file
            tail_session.position = 0;
            self.tail_sessions.insert(new_path.clone(), tail_session);
        }
        
        // Clear caches for old path
        {
            let mut mmap_cache = self.mmap_cache.write().await;
            mmap_cache.remove(&old_path);
            
            let mut metadata_cache = self.metadata_cache.write().await;
            metadata_cache.remove(&old_path);
        }
        
        Ok(())
    }

    /// Determine the optimal reading strategy for a file
    async fn determine_reading_strategy(&self, path: &Path) -> Result<ReadingStrategy, GibraltarRailsError> {
        let metadata = self.get_file_metadata(path).await?;
        
        // Use memory-mapped access for large files
        if self.config.enable_mmap && metadata.size >= self.config.mmap_threshold {
            return Ok(ReadingStrategy::MemoryMapped);
        }
        
        // Use tail-following for actively growing files
        if self.is_file_growing(path, &metadata).await? {
            return Ok(ReadingStrategy::TailFollowing);
        }
        
        // Default to buffered reading
        Ok(ReadingStrategy::Buffered)
    }

    /// Read lines using memory-mapped file access
    async fn read_lines_mmap(&self, path: &Path) -> Result<Vec<JsonlLine>, GibraltarRailsError> {
        // Get or create memory mapping
        let mmap = self.get_or_create_mmap(path).await?;
        
        let mut lines = Vec::new();
        let mut line_number = 0;
        let mut byte_offset = 0;
        
        // Parse lines from memory-mapped data
        for line_data in mmap.split(|&b| b == b'\n') {
            if line_data.is_empty() {
                continue;
            }
            
            // Convert bytes to string (with error handling)
            let line_content = match std::str::from_utf8(line_data) {
                Ok(s) => s.trim_end_matches('\r').to_string(),
                Err(_) => {
                    // Skip invalid UTF-8 lines
                    byte_offset += line_data.len() + 1; // +1 for newline
                    continue;
                }
            };
            
            let jsonl_line = JsonlLine {
                content: line_content,
                line_number,
                byte_offset: byte_offset as u64,
                byte_length: line_data.len() as u64,
                read_at: Instant::now(),
            };
            lines.push(jsonl_line);
            
            line_number += 1;
            byte_offset += line_data.len() + 1; // +1 for newline
        }
        
        Ok(lines)
    }

    /// Read lines using buffered file I/O
    async fn read_lines_buffered(&self, path: &Path) -> Result<Vec<JsonlLine>, GibraltarRailsError> {
        let file = self.open_file_with_retry(path).await?;
        let reader = BufReader::with_capacity(self.config.buffer_size, file);
        
        let mut lines = Vec::new();
        let mut line_number = 0;
        let mut byte_offset = 0;
        
        for line_result in reader.lines() {
            let line = line_result.map_err(|e| GibraltarRailsError::FileHandling(
                format!("Failed to read line from {:?}: {}", path, e)
            ))?;
            
            let byte_length = line.len() as u64 + 1; // +1 for newline
            
            let jsonl_line = JsonlLine {
                content: line,
                line_number,
                byte_offset,
                byte_length,
                read_at: Instant::now(),
            };
            lines.push(jsonl_line);
            
            line_number += 1;
            byte_offset += byte_length;
        }
        
        Ok(lines)
    }

    /// Read lines using tail-following strategy
    async fn read_lines_tail(&self, path: &Path) -> Result<Vec<JsonlLine>, GibraltarRailsError> {
        // For tail reading, we read from current position to end
        let metadata = self.get_file_metadata(path).await?;
        let current_size = metadata.size;
        
        // Start from beginning if this is the first read
        let (lines, _) = self.read_new_lines(path, 0).await?;
        
        // Update tail session if it exists
        if let Some(mut tail_session) = self.tail_sessions.get_mut(path) {
            tail_session.position = current_size;
            tail_session.last_activity = Instant::now();
        }
        
        Ok(lines)
    }

    /// Get or create memory mapping for a file
    async fn get_or_create_mmap(&self, path: &Path) -> Result<Arc<Mmap>, GibraltarRailsError> {
        // Check cache first
        {
            let cache = self.mmap_cache.read().await;
            if let Some(mmap) = cache.get(path) {
                return Ok(mmap.clone());
            }
        }
        
        // Create new memory mapping
        let file = self.open_file_with_retry(path).await?;
        let mmap = unsafe {
            MmapOptions::new()
                .map(&file)
                .map_err(|e| GibraltarRailsError::FileHandling(
                    format!("Failed to memory-map file {:?}: {}", path, e)
                ))?
        };
        
        let mmap = Arc::new(mmap);
        
        // Cache the mapping
        {
            let mut cache = self.mmap_cache.write().await;
            cache.insert(path.to_path_buf(), mmap.clone());
        }
        
        Ok(mmap)
    }

    /// Open file with retry logic for handling temporary access issues
    async fn open_file_with_retry(&self, path: &Path) -> Result<File, GibraltarRailsError> {
        let mut attempts = 0;
        
        loop {
            match File::open(path) {
                Ok(file) => return Ok(file),
                Err(e) => {
                    attempts += 1;
                    if attempts >= self.config.retry_attempts {
                        return Err(GibraltarRailsError::FileHandling(
                            format!("Failed to open file {:?} after {} attempts: {}", path, attempts, e)
                        ));
                    }
                    
                    log::warn!("Failed to open file {:?} (attempt {}): {}. Retrying...", path, attempts, e);
                    sleep(self.config.retry_delay).await;
                }
            }
        }
    }

    /// Get file metadata with caching
    async fn get_file_metadata(&self, path: &Path) -> Result<FileMetadata, GibraltarRailsError> {
        // Check cache first
        {
            let cache = self.metadata_cache.read().await;
            if let Some(metadata) = cache.get(path) {
                // Check if cache is still fresh (within 1 second)
                if metadata.cached_at.elapsed() < Duration::from_secs(1) {
                    return Ok(metadata.clone());
                }
            }
        }
        
        // Get fresh metadata
        let std_metadata = tokio::fs::metadata(path).await
            .map_err(|e| GibraltarRailsError::FileHandling(
                format!("Failed to get metadata for {:?}: {}", path, e)
            ))?;
        
        let file_metadata = FileMetadata {
            size: std_metadata.len(),
            modified: std_metadata.modified().unwrap_or(std::time::SystemTime::UNIX_EPOCH),
            #[cfg(unix)]
            device: {
                use std::os::unix::fs::MetadataExt;
                std_metadata.dev()
            },
            #[cfg(unix)]
            inode: {
                use std::os::unix::fs::MetadataExt;
                std_metadata.ino()
            },
            cached_at: Instant::now(),
        };
        
        // Update cache
        {
            let mut cache = self.metadata_cache.write().await;
            cache.insert(path.to_path_buf(), file_metadata.clone());
        }
        
        Ok(file_metadata)
    }

    /// Check if a file is actively growing
    async fn is_file_growing(&self, path: &Path, metadata: &FileMetadata) -> Result<bool, GibraltarRailsError> {
        // Check if we have previous metadata
        {
            let cache = self.metadata_cache.read().await;
            if let Some(cached_metadata) = cache.get(path) {
                if cached_metadata.cached_at.elapsed() < Duration::from_secs(5) {
                    // File is considered growing if size increased recently
                    return Ok(metadata.size > cached_metadata.size);
                }
            }
        }
        
        // For new files, assume they might be growing if recently modified
        let recent_threshold = Duration::from_secs(60);
        if let Ok(elapsed) = metadata.modified.elapsed() {
            Ok(elapsed < recent_threshold)
        } else {
            Ok(false)
        }
    }

    /// Tail-following main loop
    async fn tail_following_loop<F>(
        &self,
        path: PathBuf,
        callback: Arc<F>,
    ) where
        F: Fn(JsonlLine) -> Result<(), GibraltarRailsError> + Send + Sync + 'static,
    {
        let mut interval = interval(self.config.poll_interval);
        
        loop {
            interval.tick().await;
            
            // Check if session is still active
            let session_active = self.tail_sessions.get(&path)
                .is_some_and(|session| session.following);
            
            if !session_active {
                break;
            }
            
            // Get current tail position
            let current_position = self.tail_sessions.get(&path)
                .map_or(0, |session| session.position);
            
            // Read new lines
            match self.read_new_lines(&path, current_position).await {
                Ok((lines, new_position)) => {
                    // Update position
                    if let Some(mut session) = self.tail_sessions.get_mut(&path) {
                        session.position = new_position;
                        session.last_activity = Instant::now();
                    }
                    
                    // Process each line
                    for line in lines {
                        if let Err(e) = callback(line) {
                            log::error!("Tail callback error for {:?}: {}", path, e);
                        }
                    }
                }
                Err(e) => {
                    log::error!("Error reading new lines from {:?}: {}", path, e);
                    
                    // Back off on errors to avoid spam
                    sleep(Duration::from_secs(1)).await;
                }
            }
        }
    }
}

impl Clone for JsonlFileHandler {
    fn clone(&self) -> Self {
        Self {
            config: self.config.clone(),
            active_sessions: self.active_sessions.clone(),
            semaphore: self.semaphore.clone(),
            mmap_cache: self.mmap_cache.clone(),
            metadata_cache: self.metadata_cache.clone(),
            tail_sessions: self.tail_sessions.clone(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::NamedTempFile;
    use std::io::Write;

    #[tokio::test]
    async fn test_file_handler_creation() {
        let handler = JsonlFileHandler::new();
        assert!(handler.is_ok());
    }

    #[tokio::test]
    async fn test_reading_jsonl_lines() {
        // Create temporary JSONL file
        let mut temp_file = NamedTempFile::new().unwrap();
        writeln!(temp_file, r#"{{"type": "message", "content": "test1"}}"#).unwrap();
        writeln!(temp_file, r#"{{"type": "message", "content": "test2"}}"#).unwrap();
        temp_file.flush().unwrap();
        
        let handler = JsonlFileHandler::new().unwrap();
        let lines = handler.read_all_lines(temp_file.path()).await.unwrap();
        
        assert_eq!(lines.len(), 2);
        assert!(lines[0].content.contains("test1"));
        assert!(lines[1].content.contains("test2"));
        assert_eq!(lines[0].line_number, 0);
        assert_eq!(lines[1].line_number, 1);
    }

    #[tokio::test]
    async fn test_reading_strategy_selection() {
        let handler = JsonlFileHandler::new().unwrap();
        
        // Create small file - should use buffered reading
        let small_file = NamedTempFile::new().unwrap();
        let strategy = handler.determine_reading_strategy(small_file.path()).await.unwrap();
        assert!(matches!(strategy, ReadingStrategy::Buffered));
    }

    #[tokio::test]
    async fn test_new_lines_reading() {
        let mut temp_file = NamedTempFile::new().unwrap();
        writeln!(temp_file, r#"{{"initial": "line"}}"#).unwrap();
        temp_file.flush().unwrap();
        
        let handler = JsonlFileHandler::new().unwrap();
        
        // Read initial lines
        let (lines, position) = handler.read_new_lines(temp_file.path(), 0).await.unwrap();
        assert_eq!(lines.len(), 1);
        assert!(position > 0);
        
        // Add more lines
        writeln!(temp_file, r#"{{"new": "line"}}"#).unwrap();
        temp_file.flush().unwrap();
        
        // Read new lines only
        let (new_lines, new_position) = handler.read_new_lines(temp_file.path(), position).await.unwrap();
        assert_eq!(new_lines.len(), 1);
        assert!(new_position > position);
        assert!(new_lines[0].content.contains("new"));
    }

    #[tokio::test]
    async fn test_file_metadata_caching() {
        let temp_file = NamedTempFile::new().unwrap();
        let handler = JsonlFileHandler::new().unwrap();
        
        // First call should cache metadata
        let metadata1 = handler.get_file_metadata(temp_file.path()).await.unwrap();
        
        // Second call should use cache
        let metadata2 = handler.get_file_metadata(temp_file.path()).await.unwrap();
        
        assert_eq!(metadata1.size, metadata2.size);
    }

    #[tokio::test]
    async fn test_retry_logic() {
        let handler = JsonlFileHandler::with_config(FileHandlerConfig {
            retry_attempts: 2,
            retry_delay: Duration::from_millis(1),
            ..Default::default()
        }).unwrap();
        
        // Try to open non-existent file
        let result = handler.open_file_with_retry(Path::new("/nonexistent/file")).await;
        assert!(result.is_err());
    }
}