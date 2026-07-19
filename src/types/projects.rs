use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use chrono::{DateTime, Utc};
use std::path::PathBuf;

/// Project tracking registry
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectRegistry {
    pub version: String,
    pub updated_at: DateTime<Utc>,
    pub projects: HashMap<String, ProjectConfig>,
    #[serde(default)]
    pub global_stats: GlobalStats,
}

/// Individual project monitoring configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectConfig {
    pub path: String,
    pub name: Option<String>,
    pub status: ProjectStatus,
    pub created_at: DateTime<Utc>,
    pub last_active: Option<DateTime<Utc>>,
    pub sessions: HashMap<String, SessionData>,
    #[serde(default)]
    pub config_overrides: ProjectConfigOverrides,
    #[serde(default)]
    pub statistics: ProjectStatistics,
    #[serde(default)]
    pub metadata: ProjectMetadata,
}

/// Project monitoring status
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ProjectStatus {
    Active,
    Paused,
    Archived,
    Error,
}

/// Individual session monitoring data
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionData {
    pub session_id: String,
    pub status: SessionStatus,
    pub started_at: DateTime<Utc>,
    pub ended_at: Option<DateTime<Utc>>,
    pub monitoring_pid: Option<u32>,
    #[serde(default)]
    pub files_monitored: Vec<String>,
    #[serde(default)]
    pub warnings_count: u32,
    #[serde(default)]
    pub pattern_detections: HashMap<String, u32>,
    #[serde(default)]
    pub performance_stats: PerformanceStats,
    pub last_activity: Option<DateTime<Utc>>,
    pub error_info: Option<ErrorInfo>,
}

/// Session monitoring status
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SessionStatus {
    Active,
    Completed,
    Terminated,
    Error,
}

/// Project-specific configuration overrides
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ProjectConfigOverrides {
    pub enabled_patterns: Option<Vec<String>>,
    pub pattern_configs: Option<HashMap<String, PatternConfigOverride>>,
    pub notifications: Option<NotificationOverrides>,
}

/// Pattern configuration override
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PatternConfigOverride {
    pub enabled: Option<bool>,
    pub severity: Option<Severity>,
    pub threshold: Option<f64>,
}

/// Severity levels
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    Low,
    Medium,
    High,
    Critical,
}

/// Notification configuration overrides
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NotificationOverrides {
    pub enabled: Option<bool>,
    pub methods: Option<Vec<NotificationMethod>>,
}

/// Available notification methods
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum NotificationMethod {
    File,
    System,
    Webhook,
}

/// Project monitoring statistics
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ProjectStatistics {
    #[serde(default)]
    pub total_sessions: u32,
    #[serde(default)]
    pub warnings_generated: u32,
    #[serde(default)]
    pub pattern_detections: HashMap<String, u32>,
    pub avg_session_duration: Option<f64>,
    pub last_warning: Option<DateTime<Utc>>,
}

/// Session performance statistics
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct PerformanceStats {
    pub peak_memory_mb: Option<f64>,
    pub avg_cpu_percent: Option<f64>,
    #[serde(default)]
    pub files_processed: u32,
    #[serde(default)]
    pub bytes_processed: u64,
}

/// Error information for failed sessions
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ErrorInfo {
    pub error_type: String,
    pub error_message: String,
    pub error_details: Option<String>,
    pub occurred_at: DateTime<Utc>,
}

/// Additional project metadata
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ProjectMetadata {
    pub git_repository: Option<String>,
    pub language: Option<String>,
    pub framework: Option<String>,
    #[serde(default)]
    pub tags: Vec<String>,
}

/// Global monitoring statistics
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct GlobalStats {
    #[serde(default)]
    pub total_sessions: u32,
    #[serde(default)]
    pub active_sessions: u32,
    #[serde(default)]
    pub total_warnings: u32,
    pub last_cleanup: Option<DateTime<Utc>>,
}

impl Default for ProjectRegistry {
    fn default() -> Self {
        Self {
            version: "1.0.0".to_string(),
            updated_at: Utc::now(),
            projects: HashMap::new(),
            global_stats: GlobalStats::default(),
        }
    }
}

impl ProjectConfig {
    /// Create a new project configuration
    pub fn new<P: Into<String>>(path: P) -> Self {
        let path_str = path.into();
        let name = PathBuf::from(&path_str)
            .file_name()
            .and_then(|n| n.to_str())
            .map(std::string::ToString::to_string);

        Self {
            path: path_str,
            name,
            status: ProjectStatus::Active,
            created_at: Utc::now(),
            last_active: Some(Utc::now()),
            sessions: HashMap::new(),
            config_overrides: ProjectConfigOverrides::default(),
            statistics: ProjectStatistics::default(),
            metadata: ProjectMetadata::default(),
        }
    }

    /// Add a new session to the project
    pub fn add_session(&mut self, session: SessionData) {
        self.sessions.insert(session.session_id.clone(), session);
        self.statistics.total_sessions += 1;
        self.last_active = Some(Utc::now());
    }

    /// Update session status
    pub fn update_session_status(&mut self, session_id: &str, status: SessionStatus) {
        if let Some(session) = self.sessions.get_mut(session_id) {
            let status_copy = status.clone();
            session.status = status;
            session.last_activity = Some(Utc::now());
            
            if matches!(status_copy, SessionStatus::Completed | SessionStatus::Error) {
                session.ended_at = Some(Utc::now());
            }
        }
    }

    /// Get active sessions count
    pub fn active_sessions_count(&self) -> usize {
        self.sessions
            .values()
            .filter(|s| matches!(s.status, SessionStatus::Active))
            .count()
    }

    /// Add warning to session statistics
    pub fn add_warning(&mut self, session_id: &str, pattern_type: &str) {
        if let Some(session) = self.sessions.get_mut(session_id) {
            session.warnings_count += 1;
            *session.pattern_detections.entry(pattern_type.to_string()).or_insert(0) += 1;
        }
        
        self.statistics.warnings_generated += 1;
        *self.statistics.pattern_detections.entry(pattern_type.to_string()).or_insert(0) += 1;
        self.statistics.last_warning = Some(Utc::now());
    }
}

impl SessionData {
    /// Create a new session
    pub fn new<S: Into<String>>(session_id: S) -> Self {
        Self {
            session_id: session_id.into(),
            status: SessionStatus::Active,
            started_at: Utc::now(),
            ended_at: None,
            monitoring_pid: None,
            files_monitored: Vec::new(),
            warnings_count: 0,
            pattern_detections: HashMap::new(),
            performance_stats: PerformanceStats::default(),
            last_activity: Some(Utc::now()),
            error_info: None,
        }
    }

    /// Mark session as completed
    pub fn complete(mut self) -> Self {
        self.status = SessionStatus::Completed;
        self.ended_at = Some(Utc::now());
        self.last_activity = Some(Utc::now());
        self
    }

    /// Mark session as failed with error
    pub fn fail_with_error(mut self, error: ErrorInfo) -> Self {
        self.status = SessionStatus::Error;
        self.ended_at = Some(Utc::now());
        self.error_info = Some(error);
        self.last_activity = Some(Utc::now());
        self
    }

    /// Get session duration in seconds
    pub fn duration_seconds(&self) -> Option<f64> {
        let end_time = self.ended_at.unwrap_or_else(Utc::now);
        Some((end_time - self.started_at).num_seconds() as f64)
    }
}

impl ProjectRegistry {
    /// Add a new project
    pub fn add_project<P: Into<String>>(&mut self, path: P) -> &mut ProjectConfig {
        let path_str = path.into();
        let project = ProjectConfig::new(path_str.clone());
        self.projects.insert(path_str.clone(), project);
        self.updated_at = Utc::now();
        self.projects.get_mut(&path_str).unwrap()
    }

    /// Remove a project
    pub fn remove_project(&mut self, path: &str) -> Option<ProjectConfig> {
        self.updated_at = Utc::now();
        self.projects.remove(path)
    }

    /// Update global statistics
    pub fn update_global_stats(&mut self) {
        self.global_stats.total_sessions = self.projects.values()
            .map(|p| p.statistics.total_sessions)
            .sum();
        
        self.global_stats.active_sessions = self.projects.values()
            .map(|p| p.active_sessions_count() as u32)
            .sum();
        
        self.global_stats.total_warnings = self.projects.values()
            .map(|p| p.statistics.warnings_generated)
            .sum();
        
        self.updated_at = Utc::now();
    }

    /// Clean up old completed sessions
    pub fn cleanup_old_sessions(&mut self, max_age_days: i64) {
        let cutoff = Utc::now() - chrono::Duration::days(max_age_days);
        
        for project in self.projects.values_mut() {
            project.sessions.retain(|_, session| {
                match session.status {
                    SessionStatus::Active => true,
                    _ => {
                        let session_time = session.ended_at.unwrap_or(session.started_at);
                        session_time > cutoff
                    }
                }
            });
        }
        
        self.global_stats.last_cleanup = Some(Utc::now());
        self.updated_at = Utc::now();
    }
}