# High-Performance Streaming Message Processing Algorithms for Gibraltar-Rails

## Executive Summary

This document specifies high-performance algorithms for real-time processing of Claude Code JSONL session files in the Gibraltar-Rails monitoring system. The design prioritizes memory efficiency (<50MB RAM), low CPU usage (<5%), and real-time pattern detection (<30 seconds latency) while handling sessions up to 100MB and 10+ concurrent projects.

## 1. Streaming JSONL Parser

### 1.1 Architecture Overview

```rust
/// Zero-copy streaming JSONL parser with incremental processing
pub struct StreamingJsonlParser {
    // Ring buffer for efficient memory management
    buffer: RingBuffer<u8>,
    // Line assembly buffer with pre-allocated capacity
    line_buffer: Vec<u8>,
    // JSON deserializer with borrowed data
    deserializer: serde_json::Deserializer<IoRead<BufReader>>,
    // Performance metrics
    metrics: ParserMetrics,
}

struct RingBuffer<T> {
    data: Vec<T>,
    head: usize,
    tail: usize,
    capacity: usize,
}

struct ParserMetrics {
    bytes_processed: AtomicU64,
    lines_parsed: AtomicU64,
    parse_errors: AtomicU64,
    avg_line_size: AtomicU64,
}
```

### 1.2 Memory-Efficient Line Processing

```rust
impl StreamingJsonlParser {
    const BUFFER_SIZE: usize = 65536; // 64KB ring buffer
    const MAX_LINE_SIZE: usize = 1048576; // 1MB max line
    
    pub async fn process_stream<R: AsyncRead + Unpin>(
        &mut self,
        reader: R,
        callback: impl Fn(SessionEntry) -> Result<()>
    ) -> Result<()> {
        let mut reader = BufReader::with_capacity(Self::BUFFER_SIZE, reader);
        let mut line_buffer = BytesMut::with_capacity(4096);
        
        loop {
            // Read next line with zero-copy optimization
            let bytes_read = reader.read_until(b'\n', &mut line_buffer).await?;
            if bytes_read == 0 { break; }
            
            // Parse JSON directly from bytes (avoid UTF-8 validation overhead)
            match serde_json::from_slice::<SessionEntry>(&line_buffer[..bytes_read-1]) {
                Ok(entry) => {
                    self.metrics.lines_parsed.fetch_add(1, Ordering::Relaxed);
                    callback(entry)?;
                }
                Err(e) if e.is_eof() => {
                    // Partial message, keep in buffer for next read
                    continue;
                }
                Err(e) => {
                    self.metrics.parse_errors.fetch_add(1, Ordering::Relaxed);
                    // Log error but continue processing
                    log::warn!("Parse error: {}, continuing", e);
                }
            }
            
            // Clear line buffer for reuse
            line_buffer.clear();
            
            // Update metrics
            self.metrics.bytes_processed.fetch_add(bytes_read as u64, Ordering::Relaxed);
        }
        
        Ok(())
    }
}
```

### 1.3 Async I/O with Tokio

```rust
/// Concurrent session processing with bounded parallelism
pub struct ConcurrentSessionProcessor {
    // Semaphore to limit concurrent sessions
    semaphore: Arc<Semaphore>,
    // Worker pool for CPU-bound pattern detection
    worker_pool: Arc<ThreadPool>,
    // Session state cache
    session_cache: Arc<DashMap<String, SessionState>>,
}

impl ConcurrentSessionProcessor {
    const MAX_CONCURRENT_SESSIONS: usize = 10;
    const WORKER_THREADS: usize = 4;
    
    pub async fn process_sessions(&self, session_paths: Vec<PathBuf>) -> Result<()> {
        let mut handles = Vec::new();
        
        for path in session_paths {
            let permit = self.semaphore.acquire().await?;
            let processor = self.clone();
            
            let handle = tokio::spawn(async move {
                let _permit = permit; // Hold permit for session lifetime
                processor.process_single_session(path).await
            });
            
            handles.push(handle);
        }
        
        // Wait for all sessions with error collection
        let results = futures::future::join_all(handles).await;
        for result in results {
            result??; // Propagate any errors
        }
        
        Ok(())
    }
}
```

### 1.4 Performance Characteristics

- **Memory Usage**: O(1) per line with 64KB buffer
- **Throughput**: >10,000 lines/second on modern hardware
- **Latency**: <1ms per line parsing
- **Error Recovery**: Continues on malformed lines
- **Backpressure**: Automatic with async/await

## 2. Real-time Pattern Detection Pipeline

### 2.1 Sliding Window Algorithm

```rust
/// High-performance sliding window for pattern detection
pub struct SlidingWindowDetector {
    // Circular buffer for message history
    message_window: CircularBuffer<MessageEntry>,
    // Pre-compiled regex patterns with caching
    pattern_cache: Arc<PatternCache>,
    // Bloom filter for fast negative matches
    bloom_filter: BloomFilter,
    // Window statistics for adaptive thresholds
    window_stats: WindowStatistics,
}

struct CircularBuffer<T> {
    data: Vec<Option<T>>,
    head: usize,
    size: usize,
    capacity: usize,
}

impl<T> CircularBuffer<T> {
    fn push(&mut self, item: T) {
        self.data[self.head] = Some(item);
        self.head = (self.head + 1) % self.capacity;
        self.size = self.size.min(self.capacity);
    }
    
    fn iter_window(&self, window_size: usize) -> impl Iterator<Item = &T> {
        let start = (self.head + self.capacity - window_size.min(self.size)) % self.capacity;
        (0..window_size.min(self.size))
            .map(move |i| {
                let idx = (start + i) % self.capacity;
                self.data[idx].as_ref().unwrap()
            })
    }
}

impl SlidingWindowDetector {
    const WINDOW_SIZES: &'static [usize] = &[5, 10, 20, 50];
    const BLOOM_FILTER_SIZE: usize = 1 << 20; // 1MB
    const BLOOM_FILTER_HASHES: usize = 7;
    
    pub fn detect_patterns(&mut self, message: &MessageEntry) -> Vec<PatternMatch> {
        let mut matches = Vec::new();
        
        // Fast path: Check bloom filter first
        if !self.bloom_filter.might_contain(&message.content_hash) {
            return matches;
        }
        
        // Add message to window
        self.message_window.push(message.clone());
        
        // Check each window size in parallel
        let window_checks: Vec<_> = Self::WINDOW_SIZES
            .par_iter()
            .map(|&window_size| {
                self.check_window_patterns(window_size)
            })
            .collect();
        
        // Aggregate results
        for window_matches in window_checks {
            matches.extend(window_matches);
        }
        
        // Update statistics for adaptive thresholds
        self.window_stats.update(&matches);
        
        matches
    }
    
    fn check_window_patterns(&self, window_size: usize) -> Vec<PatternMatch> {
        let mut matches = Vec::new();
        let messages: Vec<_> = self.message_window.iter_window(window_size).collect();
        
        // Pattern-specific detection strategies
        matches.extend(self.detect_assumption_loops(&messages, window_size));
        matches.extend(self.detect_repetitive_patterns(&messages, window_size));
        matches.extend(self.detect_code_duplication(&messages, window_size));
        
        matches
    }
}
```

### 2.2 Efficient Regex Compilation and Caching

```rust
/// Lazy regex compilation with LRU caching
pub struct PatternCache {
    // Compiled regex patterns
    compiled: DashMap<String, Arc<Regex>>,
    // LRU tracking for cache eviction
    lru: Mutex<LruCache<String, ()>>,
    // Pattern complexity analyzer
    complexity: PatternComplexityAnalyzer,
}

impl PatternCache {
    const CACHE_SIZE: usize = 100;
    
    pub fn get_or_compile(&self, pattern: &str) -> Result<Arc<Regex>> {
        // Check cache first
        if let Some(regex) = self.compiled.get(pattern) {
            self.lru.lock().unwrap().get(pattern); // Update LRU
            return Ok(regex.clone());
        }
        
        // Analyze pattern complexity for optimization hints
        let complexity = self.complexity.analyze(pattern);
        
        // Compile with optimizations based on complexity
        let mut builder = RegexBuilder::new(pattern);
        if complexity.is_simple {
            builder.size_limit(1 << 16); // Smaller DFA for simple patterns
        }
        if complexity.has_backreferences {
            builder.dfa_size_limit(1 << 20); // Larger DFA for complex patterns
        }
        
        let regex = Arc::new(builder.build()?);
        
        // Update cache with LRU eviction
        self.compiled.insert(pattern.to_string(), regex.clone());
        let mut lru = self.lru.lock().unwrap();
        if lru.len() >= Self::CACHE_SIZE {
            if let Some((evict_key, _)) = lru.pop_lru() {
                self.compiled.remove(&evict_key);
            }
        }
        lru.put(pattern.to_string(), ());
        
        Ok(regex)
    }
}
```

### 2.3 State Machine for Context Tracking

```rust
/// Finite state machine for conversation flow analysis
pub struct ConversationStateMachine {
    current_state: ConversationState,
    state_history: VecDeque<StateTransition>,
    pattern_context: PatternContext,
    loop_detector: LoopDetector,
}

#[derive(Debug, Clone)]
enum ConversationState {
    Normal,
    AssumptionMode { depth: usize },
    DebuggingLoop { iterations: usize },
    ErrorRecovery { attempts: usize },
    CodeGeneration { lines_generated: usize },
}

struct StateTransition {
    from: ConversationState,
    to: ConversationState,
    trigger: String,
    timestamp: Instant,
}

impl ConversationStateMachine {
    pub fn process_message(&mut self, message: &MessageEntry) -> StateUpdate {
        let new_state = self.compute_next_state(message);
        let is_loop = self.loop_detector.detect(&self.state_history);
        
        // Record transition
        self.state_history.push_back(StateTransition {
            from: self.current_state.clone(),
            to: new_state.clone(),
            trigger: message.extract_trigger(),
            timestamp: Instant::now(),
        });
        
        // Keep bounded history
        if self.state_history.len() > 100 {
            self.state_history.pop_front();
        }
        
        self.current_state = new_state;
        
        StateUpdate {
            new_state: self.current_state.clone(),
            is_loop,
            context: self.pattern_context.clone(),
        }
    }
    
    fn compute_next_state(&self, message: &MessageEntry) -> ConversationState {
        match &self.current_state {
            ConversationState::Normal => {
                if message.contains_assumption_language() {
                    ConversationState::AssumptionMode { depth: 1 }
                } else if message.contains_error_indicators() {
                    ConversationState::ErrorRecovery { attempts: 1 }
                } else {
                    ConversationState::Normal
                }
            }
            ConversationState::AssumptionMode { depth } => {
                if message.contains_assumption_language() {
                    ConversationState::AssumptionMode { depth: depth + 1 }
                } else if message.contains_success_indicators() {
                    ConversationState::Normal
                } else {
                    ConversationState::DebuggingLoop { iterations: 1 }
                }
            }
            // ... other state transitions
            _ => self.current_state.clone()
        }
    }
}
```

### 2.4 Incremental Pattern Matching

```rust
/// Incremental pattern matcher for streaming updates
pub struct IncrementalMatcher {
    // Partial match state for each pattern
    partial_matches: HashMap<PatternId, PartialMatch>,
    // Token buffer for accumulation
    token_buffer: TokenBuffer,
    // Match history for deduplication
    match_history: BloomFilter,
}

struct PartialMatch {
    pattern_id: PatternId,
    matched_tokens: Vec<Token>,
    remaining_pattern: String,
    confidence: f32,
}

impl IncrementalMatcher {
    pub fn process_increment(&mut self, content: &str) -> Vec<CompleteMatch> {
        let new_tokens = self.token_buffer.tokenize(content);
        let mut complete_matches = Vec::new();
        
        // Update existing partial matches
        for (pattern_id, partial) in self.partial_matches.iter_mut() {
            match partial.try_extend(&new_tokens) {
                MatchResult::Complete(m) => {
                    complete_matches.push(m);
                }
                MatchResult::Partial => {
                    // Continue accumulating
                }
                MatchResult::Failed => {
                    // Pattern broken, will be removed
                }
            }
        }
        
        // Remove failed matches
        self.partial_matches.retain(|_, p| !p.is_failed());
        
        // Start new partial matches
        for pattern in &self.patterns {
            if let Some(partial) = pattern.start_match(&new_tokens) {
                self.partial_matches.insert(pattern.id, partial);
            }
        }
        
        // Deduplicate matches
        complete_matches.retain(|m| {
            let hash = m.content_hash();
            !self.match_history.contains(hash) && self.match_history.insert(hash)
        });
        
        complete_matches
    }
}
```

## 3. Session State Management

### 3.1 Efficient Data Structures

```rust
/// Memory-efficient session state with fast lookups
pub struct SessionStateManager {
    // Primary session storage with UUID indexing
    sessions: Arc<DashMap<SessionId, SessionState>>,
    // Message UUID to session mapping
    message_index: Arc<DashMap<MessageId, SessionId>>,
    // Parent-child relationship index
    parent_child_index: Arc<DashMap<MessageId, Vec<MessageId>>>,
    // LRU cache for hot sessions
    hot_sessions: Arc<Mutex<LruCache<SessionId, Arc<SessionState>>>>,
    // Memory pressure monitor
    memory_monitor: MemoryMonitor,
}

#[derive(Clone)]
struct SessionState {
    id: SessionId,
    // Compact message storage
    messages: CompactMessageStore,
    // Pattern detection state
    pattern_state: PatternDetectionState,
    // Session metadata
    metadata: SessionMetadata,
    // Last access time for LRU
    last_accessed: AtomicU64,
}

/// Compact message storage with compression
struct CompactMessageStore {
    // Compressed message content
    compressed_blocks: Vec<CompressedBlock>,
    // Index for fast random access
    block_index: BTreeMap<usize, BlockMetadata>,
    // Total message count
    message_count: usize,
}

impl CompactMessageStore {
    const BLOCK_SIZE: usize = 100; // Messages per block
    const COMPRESSION_THRESHOLD: usize = 1024; // Compress if > 1KB
    
    pub fn append(&mut self, message: &MessageEntry) {
        let block_id = self.message_count / Self::BLOCK_SIZE;
        
        // Get or create block
        let block = self.compressed_blocks
            .get_mut(block_id)
            .or_insert_with(|| CompressedBlock::new());
        
        // Add message to block
        block.add_message(message);
        
        // Compress block if it exceeds threshold
        if block.uncompressed_size() > Self::COMPRESSION_THRESHOLD {
            block.compress();
        }
        
        self.message_count += 1;
    }
    
    pub fn get_range(&self, start: usize, end: usize) -> Vec<MessageEntry> {
        let start_block = start / Self::BLOCK_SIZE;
        let end_block = end / Self::BLOCK_SIZE;
        
        let mut messages = Vec::with_capacity(end - start);
        
        for block_id in start_block..=end_block {
            if let Some(block) = self.compressed_blocks.get(block_id) {
                let block_messages = block.decompress();
                
                // Calculate range within block
                let block_start = if block_id == start_block {
                    start % Self::BLOCK_SIZE
                } else {
                    0
                };
                let block_end = if block_id == end_block {
                    end % Self::BLOCK_SIZE
                } else {
                    Self::BLOCK_SIZE
                };
                
                messages.extend(
                    block_messages[block_start..block_end.min(block_messages.len())].iter().cloned()
                );
            }
        }
        
        messages
    }
}
```

### 3.2 Memory Management with Bounded Queues

```rust
/// Memory-bounded queue with automatic eviction
pub struct BoundedMessageQueue {
    // Ring buffer for messages
    messages: VecDeque<MessageEntry>,
    // Current memory usage in bytes
    current_size: AtomicUsize,
    // Maximum memory limit
    max_size: usize,
    // Eviction statistics
    eviction_stats: EvictionStats,
}

impl BoundedMessageQueue {
    const MAX_MEMORY_MB: usize = 50;
    const EVICTION_BATCH_SIZE: usize = 10;
    
    pub fn push(&mut self, message: MessageEntry) -> Result<()> {
        let message_size = message.estimated_size();
        
        // Check if we need to evict
        while self.current_size.load(Ordering::Relaxed) + message_size > self.max_size {
            self.evict_oldest_batch();
        }
        
        // Add message
        self.messages.push_back(message);
        self.current_size.fetch_add(message_size, Ordering::Relaxed);
        
        Ok(())
    }
    
    fn evict_oldest_batch(&mut self) {
        let mut evicted_size = 0;
        let mut evicted_count = 0;
        
        for _ in 0..Self::EVICTION_BATCH_SIZE {
            if let Some(message) = self.messages.pop_front() {
                evicted_size += message.estimated_size();
                evicted_count += 1;
            } else {
                break;
            }
        }
        
        self.current_size.fetch_sub(evicted_size, Ordering::Relaxed);
        self.eviction_stats.record_eviction(evicted_count, evicted_size);
    }
}
```

### 3.3 Session Correlation and UUID Tracking

```rust
/// High-performance UUID-based message correlation
pub struct MessageCorrelator {
    // Trie structure for efficient UUID prefix matching
    uuid_trie: UuidTrie,
    // Parent-child relationship cache
    relationship_cache: Arc<DashMap<MessageId, MessageRelation>>,
    // Thread-local UUID parser for performance
    uuid_parser: thread_local::ThreadLocal<UuidParser>,
}

struct UuidTrie {
    root: TrieNode,
    depth: usize,
}

impl UuidTrie {
    const PREFIX_DEPTH: usize = 8; // Use first 8 chars for indexing
    
    pub fn insert(&mut self, uuid: &Uuid, data: MessageMetadata) {
        let prefix = &uuid.to_string()[..Self::PREFIX_DEPTH];
        self.root.insert(prefix, uuid, data);
    }
    
    pub fn find_related(&self, uuid: &Uuid) -> Vec<MessageMetadata> {
        let prefix = &uuid.to_string()[..Self::PREFIX_DEPTH];
        self.root.find_prefix(prefix)
    }
}

impl MessageCorrelator {
    pub fn correlate_message(&self, message: &MessageEntry) -> MessageRelation {
        // Check cache first
        if let Some(cached) = self.relationship_cache.get(&message.uuid) {
            return cached.clone();
        }
        
        // Parse UUIDs efficiently with thread-local parser
        let parser = self.uuid_parser.get_or(|| UuidParser::new());
        let message_uuid = parser.parse(&message.uuid)?;
        let parent_uuid = message.parent_uuid.as_ref()
            .and_then(|p| parser.parse(p).ok());
        
        // Find related messages using trie
        let related = self.uuid_trie.find_related(&message_uuid);
        
        let relation = MessageRelation {
            message_id: message_uuid,
            parent_id: parent_uuid,
            children: self.find_children(&message_uuid),
            siblings: self.find_siblings(&parent_uuid),
            session_id: message.session_id.clone(),
        };
        
        // Cache the result
        self.relationship_cache.insert(message.uuid.clone(), relation.clone());
        
        relation
    }
}
```

## 4. File System Monitoring Integration

### 4.1 Integration with Notify Crate

```rust
/// High-performance file system monitor with debouncing
pub struct FileSystemMonitor {
    // Notify watcher instance
    watcher: RecommendedWatcher,
    // Event debouncer
    debouncer: EventDebouncer,
    // File tail followers
    tail_followers: Arc<DashMap<PathBuf, TailFollower>>,
    // Event processing pipeline
    event_pipeline: Arc<EventPipeline>,
}

struct EventDebouncer {
    // Pending events by file path
    pending: DashMap<PathBuf, PendingEvent>,
    // Debounce duration
    debounce_duration: Duration,
    // Timer wheel for efficient scheduling
    timer_wheel: TimerWheel,
}

impl EventDebouncer {
    const DEFAULT_DEBOUNCE_MS: u64 = 100;
    
    pub async fn process_event(&self, event: notify::Event) -> Option<ProcessedEvent> {
        match event.kind {
            EventKind::Modify(ModifyKind::Data(_)) => {
                // Debounce data modifications
                self.debounce_modify(event.paths[0].clone()).await
            }
            EventKind::Create(_) => {
                // Process creates immediately
                Some(ProcessedEvent::Created(event.paths[0].clone()))
            }
            EventKind::Remove(_) => {
                // Process removes immediately
                Some(ProcessedEvent::Removed(event.paths[0].clone()))
            }
            _ => None
        }
    }
    
    async fn debounce_modify(&self, path: PathBuf) -> Option<ProcessedEvent> {
        let now = Instant::now();
        
        match self.pending.entry(path.clone()) {
            Entry::Occupied(mut entry) => {
                // Update existing pending event
                entry.get_mut().last_update = now;
                entry.get_mut().update_count += 1;
                None // Still debouncing
            }
            Entry::Vacant(entry) => {
                // New event, start debouncing
                entry.insert(PendingEvent {
                    path: path.clone(),
                    first_update: now,
                    last_update: now,
                    update_count: 1,
                });
                
                // Schedule debounce timeout
                let debouncer = self.clone();
                tokio::spawn(async move {
                    tokio::time::sleep(Duration::from_millis(Self::DEFAULT_DEBOUNCE_MS)).await;
                    debouncer.flush_pending(path).await;
                });
                
                None
            }
        }
    }
}
```

### 4.2 Tail-Following for Active Files

```rust
/// Efficient tail follower for growing JSONL files
pub struct TailFollower {
    // File handle with seek capability
    file: tokio::fs::File,
    // Current file position
    position: AtomicU64,
    // Buffer for partial lines
    partial_buffer: Mutex<Vec<u8>>,
    // File metadata cache
    metadata_cache: FileMetadataCache,
    // Read statistics
    read_stats: ReadStatistics,
}

impl TailFollower {
    const POLL_INTERVAL_MS: u64 = 50;
    const MAX_READ_SIZE: usize = 65536; // 64KB per read
    
    pub async fn follow<F>(&mut self, mut callback: F) -> Result<()>
    where
        F: FnMut(Vec<String>) -> Result<()>
    {
        let mut interval = tokio::time::interval(Duration::from_millis(Self::POLL_INTERVAL_MS));
        let mut read_buffer = BytesMut::with_capacity(Self::MAX_READ_SIZE);
        
        loop {
            interval.tick().await;
            
            // Check if file has grown
            let current_size = self.metadata_cache.get_size().await?;
            let last_position = self.position.load(Ordering::Relaxed);
            
            if current_size <= last_position {
                continue; // No new data
            }
            
            // Seek to last position
            self.file.seek(SeekFrom::Start(last_position)).await?;
            
            // Read new data
            let bytes_to_read = (current_size - last_position).min(Self::MAX_READ_SIZE as u64);
            read_buffer.resize(bytes_to_read as usize, 0);
            
            let bytes_read = self.file.read(&mut read_buffer).await?;
            if bytes_read == 0 {
                continue;
            }
            
            // Process complete lines
            let mut lines = Vec::new();
            let mut partial = self.partial_buffer.lock().unwrap();
            
            // Combine with partial buffer
            let mut combined = Vec::with_capacity(partial.len() + bytes_read);
            combined.extend_from_slice(&partial);
            combined.extend_from_slice(&read_buffer[..bytes_read]);
            
            // Extract complete lines
            let mut last_newline = 0;
            for (i, &byte) in combined.iter().enumerate() {
                if byte == b'\n' {
                    let line = String::from_utf8_lossy(&combined[last_newline..i]).to_string();
                    lines.push(line);
                    last_newline = i + 1;
                }
            }
            
            // Save remaining partial line
            partial.clear();
            if last_newline < combined.len() {
                partial.extend_from_slice(&combined[last_newline..]);
            }
            
            // Update position
            self.position.fetch_add(bytes_read as u64, Ordering::Relaxed);
            
            // Process lines
            if !lines.is_empty() {
                self.read_stats.record_read(bytes_read, lines.len());
                callback(lines)?;
            }
        }
    }
}
```

### 4.3 Handling File Rotation and Concurrent Access

```rust
/// Robust file handler with rotation detection
pub struct RotationAwareFileHandler {
    // Current file path
    path: PathBuf,
    // Inode tracking for rotation detection
    inode_tracker: InodeTracker,
    // Lock coordinator for concurrent access
    lock_coordinator: FileLockCoordinator,
    // Rotation detection strategy
    rotation_detector: RotationDetector,
}

#[cfg(unix)]
struct InodeTracker {
    current_inode: AtomicU64,
    path: PathBuf,
}

#[cfg(unix)]
impl InodeTracker {
    pub async fn check_rotation(&self) -> Result<bool> {
        use std::os::unix::fs::MetadataExt;
        
        let metadata = tokio::fs::metadata(&self.path).await?;
        let new_inode = metadata.ino();
        let old_inode = self.current_inode.load(Ordering::Relaxed);
        
        if new_inode != old_inode {
            self.current_inode.store(new_inode, Ordering::Relaxed);
            Ok(true) // File rotated
        } else {
            Ok(false)
        }
    }
}

struct FileLockCoordinator {
    // Shared/exclusive lock management
    locks: Arc<RwLock<HashMap<PathBuf, LockState>>>,
    // Lock acquisition timeout
    timeout: Duration,
}

impl FileLockCoordinator {
    pub async fn acquire_shared(&self, path: &Path) -> Result<SharedLockGuard> {
        let deadline = Instant::now() + self.timeout;
        
        loop {
            // Try to acquire shared lock
            let mut locks = self.locks.write().await;
            let state = locks.entry(path.to_path_buf()).or_default();
            
            if state.can_acquire_shared() {
                state.add_shared_reader();
                return Ok(SharedLockGuard {
                    path: path.to_path_buf(),
                    coordinator: self.clone(),
                });
            }
            
            // Wait and retry
            if Instant::now() >= deadline {
                return Err(Error::LockTimeout);
            }
            
            drop(locks);
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    }
}

impl RotationAwareFileHandler {
    pub async fn handle_with_rotation<F>(&mut self, mut handler: F) -> Result<()>
    where
        F: FnMut(&mut TailFollower) -> Result<()>
    {
        let mut follower = TailFollower::new(&self.path).await?;
        
        loop {
            // Acquire shared lock for reading
            let _lock = self.lock_coordinator.acquire_shared(&self.path).await?;
            
            // Check for rotation
            if self.inode_tracker.check_rotation().await? {
                log::info!("File rotation detected for {:?}", self.path);
                
                // Reopen file
                follower = TailFollower::new(&self.path).await?;
                
                // Optionally process rotated file
                if let Some(rotated_path) = self.rotation_detector.find_rotated(&self.path).await? {
                    self.process_rotated_file(rotated_path).await?;
                }
            }
            
            // Continue processing
            handler(&mut follower)?;
        }
    }
}
```

## 5. Warning Generation System

### 5.1 Non-blocking Warning Output

```rust
/// Lock-free warning writer with async I/O
pub struct NonBlockingWarningWriter {
    // Lock-free queue for warnings
    warning_queue: Arc<SegQueue<Warning>>,
    // Background writer task
    writer_task: JoinHandle<()>,
    // Write statistics
    write_stats: Arc<WriteStatistics>,
    // Backpressure monitor
    backpressure: Arc<BackpressureMonitor>,
}

impl NonBlockingWarningWriter {
    const BATCH_SIZE: usize = 50;
    const FLUSH_INTERVAL_MS: u64 = 100;
    
    pub fn new(output_path: PathBuf) -> Result<Self> {
        let queue = Arc::new(SegQueue::new());
        let stats = Arc::new(WriteStatistics::default());
        let backpressure = Arc::new(BackpressureMonitor::new());
        
        // Spawn background writer
        let writer_task = {
            let queue = queue.clone();
            let stats = stats.clone();
            let backpressure = backpressure.clone();
            
            tokio::spawn(async move {
                let mut file = OpenOptions::new()
                    .create(true)
                    .append(true)
                    .open(&output_path)
                    .await
                    .expect("Failed to open warning file");
                
                let mut interval = tokio::time::interval(
                    Duration::from_millis(Self::FLUSH_INTERVAL_MS)
                );
                
                let mut batch = Vec::with_capacity(Self::BATCH_SIZE);
                
                loop {
                    // Collect batch of warnings
                    batch.clear();
                    for _ in 0..Self::BATCH_SIZE {
                        if let Some(warning) = queue.pop() {
                            batch.push(warning);
                        } else {
                            break;
                        }
                    }
                    
                    // Write batch if not empty
                    if !batch.is_empty() {
                        let json = serde_json::to_string(&batch).unwrap();
                        file.write_all(json.as_bytes()).await.unwrap();
                        file.write_all(b"\n").await.unwrap();
                        file.flush().await.unwrap();
                        
                        stats.record_write(batch.len());
                        backpressure.update_pressure(queue.len());
                    }
                    
                    // Wait for next interval or more warnings
                    interval.tick().await;
                }
            })
        };
        
        Ok(Self {
            warning_queue: queue,
            writer_task,
            write_stats: stats,
            backpressure,
        })
    }
    
    pub fn write_warning(&self, warning: Warning) -> Result<()> {
        // Check backpressure
        if self.backpressure.should_drop() {
            self.write_stats.record_drop();
            return Err(Error::BackpressureDropped);
        }
        
        // Non-blocking push to queue
        self.warning_queue.push(warning);
        Ok(())
    }
}
```

### 5.2 Batch Processing with Deduplication

```rust
/// Intelligent warning deduplication and batching
pub struct WarningBatcher {
    // Deduplication cache with TTL
    dedup_cache: TtlCache<WarningHash, Instant>,
    // Batch accumulator
    current_batch: Mutex<Vec<Warning>>,
    // Batch configuration
    config: BatchConfig,
    // Deduplication statistics
    dedup_stats: DeduplicationStats,
}

#[derive(Clone, Hash, PartialEq, Eq)]
struct WarningHash {
    pattern_type: String,
    content_hash: u64,
    session_id: String,
}

impl WarningBatcher {
    const DEDUP_WINDOW_SECS: u64 = 300; // 5 minutes
    const MAX_BATCH_SIZE: usize = 100;
    const MAX_BATCH_AGE_MS: u64 = 1000;
    
    pub async fn add_warning(&self, warning: Warning) -> Result<()> {
        // Compute warning hash
        let hash = WarningHash {
            pattern_type: warning.pattern_type.clone(),
            content_hash: xxh3_64(&warning.content),
            session_id: warning.session_id.clone(),
        };
        
        // Check deduplication cache
        let now = Instant::now();
        if let Some(last_seen) = self.dedup_cache.get(&hash) {
            if now.duration_since(*last_seen) < Duration::from_secs(Self::DEDUP_WINDOW_SECS) {
                self.dedup_stats.record_duplicate();
                return Ok(()); // Duplicate, skip
            }
        }
        
        // Update cache
        self.dedup_cache.insert(hash, now, Duration::from_secs(Self::DEDUP_WINDOW_SECS));
        
        // Add to batch
        let mut batch = self.current_batch.lock().unwrap();
        batch.push(warning);
        
        // Check if batch should be flushed
        if batch.len() >= Self::MAX_BATCH_SIZE {
            self.flush_batch_locked(batch).await?;
        }
        
        Ok(())
    }
    
    async fn flush_batch_locked(&self, mut batch: MutexGuard<Vec<Warning>>) -> Result<()> {
        if batch.is_empty() {
            return Ok(());
        }
        
        // Sort and group warnings for better readability
        batch.sort_by_key(|w| (w.pattern_type.clone(), w.severity, w.timestamp));
        
        // Group by pattern type
        let grouped = batch.iter().fold(
            HashMap::new(),
            |mut acc, warning| {
                acc.entry(warning.pattern_type.clone())
                    .or_insert_with(Vec::new)
                    .push(warning.clone());
                acc
            }
        );
        
        // Write grouped warnings
        self.write_grouped_warnings(grouped).await?;
        
        // Clear batch
        batch.clear();
        
        Ok(())
    }
}
```

### 5.3 Rate Limiting and Throttling

```rust
/// Token bucket rate limiter for warning generation
pub struct WarningRateLimiter {
    // Token bucket for rate limiting
    token_bucket: Arc<Mutex<TokenBucket>>,
    // Sliding window for burst detection
    sliding_window: Arc<SlidingWindowCounter>,
    // Throttling configuration
    config: ThrottleConfig,
    // Rate limit statistics
    stats: Arc<RateLimitStats>,
}

struct TokenBucket {
    tokens: f64,
    max_tokens: f64,
    refill_rate: f64,
    last_refill: Instant,
}

impl TokenBucket {
    pub fn try_consume(&mut self, tokens: f64) -> bool {
        self.refill();
        
        if self.tokens >= tokens {
            self.tokens -= tokens;
            true
        } else {
            false
        }
    }
    
    fn refill(&mut self) {
        let now = Instant::now();
        let elapsed = now.duration_since(self.last_refill).as_secs_f64();
        
        self.tokens = (self.tokens + elapsed * self.refill_rate).min(self.max_tokens);
        self.last_refill = now;
    }
}

impl WarningRateLimiter {
    const MAX_WARNINGS_PER_SECOND: f64 = 10.0;
    const BURST_CAPACITY: f64 = 50.0;
    const SLIDING_WINDOW_SECS: u64 = 60;
    
    pub fn should_allow(&self, warning: &Warning) -> bool {
        // Check token bucket
        let mut bucket = self.token_bucket.lock().unwrap();
        let token_cost = self.calculate_token_cost(warning);
        
        if !bucket.try_consume(token_cost) {
            self.stats.record_rate_limited();
            return false;
        }
        
        // Check sliding window for burst detection
        let window_count = self.sliding_window.increment();
        if window_count > self.config.max_burst_warnings {
            self.stats.record_burst_throttled();
            // Enter throttle mode
            self.enter_throttle_mode();
            return false;
        }
        
        true
    }
    
    fn calculate_token_cost(&self, warning: &Warning) -> f64 {
        // Higher cost for critical warnings
        match warning.severity {
            WarningSeverity::Critical => 5.0,
            WarningSeverity::Warning => 2.0,
            WarningSeverity::Info => 1.0,
        }
    }
    
    fn enter_throttle_mode(&self) {
        // Reduce token refill rate temporarily
        let mut bucket = self.token_bucket.lock().unwrap();
        bucket.refill_rate *= 0.5; // Half the rate
        
        // Schedule recovery
        let bucket_ref = self.token_bucket.clone();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_secs(30)).await;
            let mut bucket = bucket_ref.lock().unwrap();
            bucket.refill_rate *= 2.0; // Restore rate
        });
    }
}
```

## 6. Performance Optimizations

### 6.1 Zero-Copy String Processing

```rust
/// Zero-copy string operations using memory mapping
pub struct ZeroCopyProcessor {
    // Memory-mapped file
    mmap: Mmap,
    // String interner for deduplication
    interner: StringInterner,
    // Borrowed string cache
    string_cache: Arc<DashMap<usize, &'static str>>,
}

impl ZeroCopyProcessor {
    pub fn process_content(&self, start: usize, end: usize) -> Result<ContentView<'_>> {
        // Validate bounds
        if end > self.mmap.len() {
            return Err(Error::OutOfBounds);
        }
        
        // Create zero-copy view
        let bytes = &self.mmap[start..end];
        
        // Find message boundaries without copying
        let messages = self.parse_messages_zero_copy(bytes)?;
        
        Ok(ContentView {
            bytes,
            messages,
            processor: self,
        })
    }
    
    fn parse_messages_zero_copy(&self, bytes: &[u8]) -> Result<Vec<MessageView<'_>>> {
        let mut messages = Vec::new();
        let mut offset = 0;
        
        while offset < bytes.len() {
            // Find next newline
            let newline_pos = memchr::memchr(b'\n', &bytes[offset..])
                .map(|p| offset + p)
                .unwrap_or(bytes.len());
            
            // Parse JSON without allocating
            let line_bytes = &bytes[offset..newline_pos];
            if !line_bytes.is_empty() {
                let message = self.parse_message_borrowed(line_bytes)?;
                messages.push(message);
            }
            
            offset = newline_pos + 1;
        }
        
        Ok(messages)
    }
}
```

### 6.2 SIMD Pattern Matching

```rust
/// SIMD-accelerated pattern matching
pub struct SimdPatternMatcher {
    // Compiled patterns with SIMD hints
    patterns: Vec<SimdPattern>,
    // CPU feature detection
    cpu_features: CpuFeatures,
}

struct SimdPattern {
    needle: Vec<u8>,
    mask: Vec<u8>,
    simd_enabled: bool,
}

impl SimdPatternMatcher {
    #[cfg(target_arch = "x86_64")]
    pub fn find_pattern(&self, haystack: &[u8], pattern: &SimdPattern) -> Option<usize> {
        if !pattern.simd_enabled || !is_x86_feature_detected!("avx2") {
            return self.find_pattern_scalar(haystack, pattern);
        }
        
        unsafe {
            self.find_pattern_avx2(haystack, pattern)
        }
    }
    
    #[cfg(target_arch = "x86_64")]
    unsafe fn find_pattern_avx2(&self, haystack: &[u8], pattern: &SimdPattern) -> Option<usize> {
        use std::arch::x86_64::*;
        
        let needle = &pattern.needle;
        if needle.is_empty() || haystack.len() < needle.len() {
            return None;
        }
        
        // Load first byte of needle for SIMD comparison
        let first = _mm256_set1_epi8(needle[0] as i8);
        
        let mut offset = 0;
        while offset + 32 <= haystack.len() - needle.len() + 1 {
            // Load 32 bytes from haystack
            let chunk = _mm256_loadu_si256(haystack.as_ptr().add(offset) as *const _);
            
            // Compare with first byte of needle
            let cmp = _mm256_cmpeq_epi8(chunk, first);
            let mask = _mm256_movemask_epi8(cmp);
            
            if mask != 0 {
                // Found potential matches, check them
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
        
        // Handle remaining bytes with scalar search
        self.find_pattern_scalar(&haystack[offset..], pattern)
            .map(|p| p + offset)
    }
    
    fn find_pattern_scalar(&self, haystack: &[u8], pattern: &SimdPattern) -> Option<usize> {
        // Fallback to standard memchr-based search
        memmem::find(haystack, &pattern.needle)
    }
}
```

### 6.3 Memory Pool Management

```rust
/// Memory pool for frequent allocations
pub struct MemoryPool {
    // Pools organized by size class
    pools: [ObjectPool; 16],
    // Allocation statistics
    stats: AllocationStats,
    // Memory pressure callback
    pressure_callback: Option<Box<dyn Fn() + Send + Sync>>,
}

struct ObjectPool {
    size_class: usize,
    free_list: SegQueue<Box<[u8]>>,
    allocated: AtomicUsize,
    high_water_mark: AtomicUsize,
}

impl MemoryPool {
    const SIZE_CLASSES: [usize; 16] = [
        64, 128, 256, 512, 1024, 2048, 4096, 8192,
        16384, 32768, 65536, 131072, 262144, 524288, 1048576, 2097152
    ];
    
    pub fn allocate(&self, size: usize) -> PooledBuffer {
        // Find appropriate size class
        let class_idx = self.size_class_for(size);
        let pool = &self.pools[class_idx];
        
        // Try to get from free list
        let buffer = pool.free_list.pop()
            .unwrap_or_else(|| {
                // Allocate new buffer
                let size = Self::SIZE_CLASSES[class_idx];
                vec![0u8; size].into_boxed_slice()
            });
        
        pool.allocated.fetch_add(1, Ordering::Relaxed);
        self.stats.record_allocation(size);
        
        PooledBuffer {
            buffer,
            size,
            pool: self,
            class_idx,
        }
    }
    
    fn return_to_pool(&self, buffer: Box<[u8]>, class_idx: usize) {
        let pool = &self.pools[class_idx];
        
        // Check if we should keep this buffer
        let allocated = pool.allocated.fetch_sub(1, Ordering::Relaxed);
        if allocated < pool.high_water_mark.load(Ordering::Relaxed) * 2 {
            pool.free_list.push(buffer);
        }
        // Otherwise let it be deallocated
    }
    
    fn size_class_for(&self, size: usize) -> usize {
        Self::SIZE_CLASSES.iter()
            .position(|&s| s >= size)
            .unwrap_or(Self::SIZE_CLASSES.len() - 1)
    }
}

pub struct PooledBuffer {
    buffer: Box<[u8]>,
    size: usize,
    pool: *const MemoryPool,
    class_idx: usize,
}

impl Drop for PooledBuffer {
    fn drop(&mut self) {
        unsafe {
            (*self.pool).return_to_pool(
                std::mem::take(&mut self.buffer),
                self.class_idx
            );
        }
    }
}
```

### 6.4 Performance Metrics Collection

```rust
/// Comprehensive performance metrics collector
pub struct MetricsCollector {
    // Histogram for latency tracking
    latency_histogram: Arc<Mutex<HdrHistogram>>,
    // Counter metrics
    counters: Arc<DashMap<String, AtomicU64>>,
    // Gauge metrics
    gauges: Arc<DashMap<String, AtomicU64>>,
    // Export interval
    export_interval: Duration,
    // Metrics sink
    sink: Arc<dyn MetricsSink>,
}

impl MetricsCollector {
    pub fn record_latency(&self, operation: &str, duration: Duration) {
        let micros = duration.as_micros() as u64;
        
        // Update histogram
        self.latency_histogram.lock().unwrap()
            .record(micros)
            .unwrap_or_else(|_| {
                log::warn!("Latency value {} exceeds histogram range", micros);
            });
        
        // Update operation-specific counter
        self.increment_counter(&format!("{}_count", operation), 1);
        self.add_counter(&format!("{}_time_us", operation), micros);
    }
    
    pub fn increment_counter(&self, name: &str, value: u64) {
        self.counters
            .entry(name.to_string())
            .or_insert_with(|| AtomicU64::new(0))
            .fetch_add(value, Ordering::Relaxed);
    }
    
    pub fn set_gauge(&self, name: &str, value: u64) {
        self.gauges
            .entry(name.to_string())
            .or_insert_with(|| AtomicU64::new(0))
            .store(value, Ordering::Relaxed);
    }
    
    pub async fn export_metrics(&self) {
        let mut interval = tokio::time::interval(self.export_interval);
        
        loop {
            interval.tick().await;
            
            // Collect all metrics
            let snapshot = self.collect_snapshot();
            
            // Export to sink
            if let Err(e) = self.sink.export(snapshot).await {
                log::error!("Failed to export metrics: {}", e);
            }
        }
    }
    
    fn collect_snapshot(&self) -> MetricsSnapshot {
        let histogram = self.latency_histogram.lock().unwrap();
        
        MetricsSnapshot {
            timestamp: Instant::now(),
            latency_p50: histogram.value_at_percentile(50.0),
            latency_p95: histogram.value_at_percentile(95.0),
            latency_p99: histogram.value_at_percentile(99.0),
            latency_p999: histogram.value_at_percentile(99.9),
            counters: self.counters.iter()
                .map(|e| (e.key().clone(), e.value().load(Ordering::Relaxed)))
                .collect(),
            gauges: self.gauges.iter()
                .map(|e| (e.key().clone(), e.value().load(Ordering::Relaxed)))
                .collect(),
        }
    }
}
```

## 7. Performance Analysis and Benchmarks

### 7.1 Theoretical Performance Analysis

| Component | Time Complexity | Space Complexity | Throughput Target |
|-----------|----------------|------------------|-------------------|
| JSONL Parsing | O(n) | O(1) per line | >10,000 lines/sec |
| Pattern Matching | O(m*n) worst case, O(n) average | O(p) patterns | >1,000 msg/sec |
| Session State | O(log n) lookup | O(n) messages | 10+ sessions |
| File Monitoring | O(1) event | O(f) files | <50ms latency |
| Warning Generation | O(1) amortized | O(w) warnings | 100 warnings/sec |

### 7.2 Benchmark Suite

```rust
#[cfg(test)]
mod benchmarks {
    use criterion::{black_box, criterion_group, criterion_main, Criterion};
    
    fn benchmark_jsonl_parsing(c: &mut Criterion) {
        let sample_data = generate_sample_jsonl(10000); // 10k lines
        
        c.bench_function("jsonl_parse_10k", |b| {
            b.iter(|| {
                let mut parser = StreamingJsonlParser::new();
                parser.process_bytes(black_box(&sample_data))
            })
        });
    }
    
    fn benchmark_pattern_detection(c: &mut Criterion) {
        let mut detector = SlidingWindowDetector::new();
        let messages = generate_sample_messages(1000);
        
        c.bench_function("pattern_detect_1k", |b| {
            b.iter(|| {
                for message in &messages {
                    detector.detect_patterns(black_box(message));
                }
            })
        });
    }
    
    fn benchmark_memory_pool(c: &mut Criterion) {
        let pool = MemoryPool::new();
        
        c.bench_function("pool_alloc_free", |b| {
            b.iter(|| {
                let buffer = pool.allocate(black_box(1024));
                drop(buffer); // Return to pool
            })
        });
    }
    
    criterion_group!(benches, 
        benchmark_jsonl_parsing,
        benchmark_pattern_detection,
        benchmark_memory_pool
    );
    criterion_main!(benches);
}
```

### 7.3 Memory Usage Profiling

```rust
/// Memory usage profiler with detailed breakdowns
pub struct MemoryProfiler {
    snapshots: Vec<MemorySnapshot>,
    allocator: Arc<dyn GlobalAllocator>,
}

impl MemoryProfiler {
    pub fn take_snapshot(&mut self, label: &str) -> MemorySnapshot {
        let stats = self.allocator.stats();
        
        let snapshot = MemorySnapshot {
            label: label.to_string(),
            timestamp: Instant::now(),
            heap_allocated: stats.heap_allocated,
            heap_deallocated: stats.heap_deallocated,
            current_usage: stats.heap_allocated - stats.heap_deallocated,
            peak_usage: stats.peak_allocated,
            allocation_count: stats.allocation_count,
            component_breakdown: self.analyze_components(),
        };
        
        self.snapshots.push(snapshot.clone());
        snapshot
    }
    
    fn analyze_components(&self) -> HashMap<String, usize> {
        let mut breakdown = HashMap::new();
        
        // Measure each component's memory usage
        breakdown.insert("parser_buffers".to_string(), 
            PARSER_BUFFER_SIZE * PARSER_COUNT);
        breakdown.insert("pattern_cache".to_string(), 
            PATTERN_CACHE_SIZE);
        breakdown.insert("session_state".to_string(), 
            self.measure_session_state());
        breakdown.insert("warning_queue".to_string(), 
            self.measure_warning_queue());
        
        breakdown
    }
}
```

## 8. Implementation Guidelines

### 8.1 Error Handling Strategy

- Use `Result<T, Error>` for all fallible operations
- Implement graceful degradation for non-critical failures
- Log errors with context but continue processing
- Maintain error statistics for monitoring

### 8.2 Testing Strategy

- Unit tests for each algorithm component
- Integration tests with real JSONL files
- Property-based testing for edge cases
- Stress testing with 100MB+ files
- Benchmark regression tests in CI

### 8.3 Deployment Considerations

- Static binary compilation for easy distribution
- Cross-platform support (Linux, macOS, Windows)
- Resource limits via systemd or container constraints
- Graceful shutdown with cleanup
- Metrics export for monitoring

## Conclusion

This specification provides a comprehensive design for high-performance streaming message processing in Gibraltar-Rails. The algorithms prioritize:

1. **Memory Efficiency**: Bounded memory usage through streaming, pooling, and compression
2. **Low Latency**: Real-time processing with <30 second detection window
3. **Scalability**: Support for 10+ concurrent sessions and 100MB+ files
4. **Reliability**: Graceful error handling and recovery
5. **Performance**: SIMD optimizations and zero-copy operations where possible

The implementation follows Rust best practices with strong typing, memory safety, and efficient concurrency primitives to achieve the performance targets while maintaining code clarity and maintainability.