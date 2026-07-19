use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use chrono::{DateTime, Utc};

/// Main warnings output structure
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WarningsOutput {
    pub version: String,
    pub generated_at: DateTime<Utc>,
    pub project_path: Option<String>,
    pub session_id: Option<String>,
    pub warnings: Vec<Warning>,
    #[serde(default)]
    pub summary: WarningsSummary,
    #[serde(default)]
    pub metadata: WarningsMetadata,
}

/// Individual warning message
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Warning {
    pub id: String,
    pub timestamp: DateTime<Utc>,
    pub pattern_type: PatternType,
    pub severity: Severity,
    pub message: String,
    pub confidence: f64,
    #[serde(default)]
    pub context: WarningContext,
    #[serde(default)]
    pub detection_details: DetectionDetails,
    #[serde(default)]
    pub recommendations: Vec<Recommendation>,
    #[serde(default)]
    pub related_patterns: Vec<String>,
    #[serde(default)]
    pub suppression: SuppressionInfo,
    #[serde(default)]
    pub metrics: WarningMetrics,
}

/// Pattern types for warnings
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PatternType {
    MassiveChanges,
    LiteralNewlines,
    AssumptionLoops,
    CodeDuplication,
    RepetitiveFixing,
    FileRecreation,
    DebuggingLoops,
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

/// Context information for a warning
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct WarningContext {
    pub file_path: Option<String>,
    pub line_number: Option<u32>,
    pub matched_text: Option<String>,
    pub surrounding_context: Option<String>,
    pub pattern_frequency: Option<u32>,
    pub time_window: Option<String>,
}

/// Technical detection details
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct DetectionDetails {
    pub regex_pattern: Option<String>,
    pub match_groups: Vec<String>,
    pub detection_algorithm: Option<String>,
    pub processing_time_ms: Option<f64>,
}

/// Recommendation for addressing a warning
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Recommendation {
    pub action: RecommendedAction,
    pub description: String,
    #[serde(default = "default_medium_priority")]
    pub priority: Priority,
    pub estimated_effort: Option<Effort>,
}

/// Recommended action types
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RecommendedAction {
    ReviewChanges,
    CheckAssumptions,
    VerifyDuplicates,
    PauseSession,
    ManualIntervention,
    AdjustApproach,
}

/// Priority levels
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Priority {
    Low,
    Medium,
    High,
}

/// Effort estimation
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Effort {
    Quick,
    Moderate,
    Extensive,
}

/// Warning suppression information
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct SuppressionInfo {
    #[serde(default = "default_true")]
    pub can_suppress: bool,
    #[serde(default)]
    pub suppress_methods: Vec<SuppressionMethod>,
    pub suppress_scope: Option<SuppressionScope>,
}

/// Methods for suppressing warnings
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SuppressionMethod {
    FileComment,
    ConfigOverride,
    PatternDisable,
}

/// Scope of warning suppression
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SuppressionScope {
    Line,
    File,
    Pattern,
    Session,
}

/// Additional warning metrics
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct WarningMetrics {
    pub impact_score: Option<f64>,
    pub urgency: Option<Urgency>,
    pub false_positive_likelihood: Option<f64>,
}

/// Urgency levels
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Urgency {
    Immediate,
    Soon,
    Eventually,
    Monitor,
}

/// Summary statistics for warnings
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct WarningsSummary {
    pub total_warnings: u32,
    pub by_severity: SeverityCount,
    pub by_pattern: HashMap<String, u32>,
    pub time_range: Option<TimeRange>,
}

/// Warning counts by severity
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct SeverityCount {
    #[serde(default)]
    pub low: u32,
    #[serde(default)]
    pub medium: u32,
    #[serde(default)]
    pub high: u32,
    #[serde(default)]
    pub critical: u32,
}

/// Time range of warnings
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TimeRange {
    pub first_warning: DateTime<Utc>,
    pub last_warning: DateTime<Utc>,
}

/// Additional metadata about the monitoring session
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct WarningsMetadata {
    pub gibraltar_rails_version: Option<String>,
    pub claude_code_version: Option<String>,
    pub monitoring_duration: Option<f64>,
    pub files_monitored: Option<u32>,
    pub platform: Option<Platform>,
}

/// Platform information
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Platform {
    Linux,
    Macos,
    Windows,
}

// Default value functions
fn default_medium_priority() -> Priority {
    Priority::Medium
}

fn default_true() -> bool {
    true
}

impl Default for WarningsOutput {
    fn default() -> Self {
        Self {
            version: "1.0.0".to_string(),
            generated_at: Utc::now(),
            project_path: None,
            session_id: None,
            warnings: Vec::new(),
            summary: WarningsSummary::default(),
            metadata: WarningsMetadata::default(),
        }
    }
}

impl Warning {
    /// Create a new warning with required fields
    pub fn new(
        pattern_type: PatternType,
        severity: Severity,
        message: String,
        confidence: f64,
    ) -> Self {
        Self {
            id: uuid::Uuid::new_v4().to_string(),
            timestamp: Utc::now(),
            pattern_type,
            severity,
            message,
            confidence,
            context: WarningContext::default(),
            detection_details: DetectionDetails::default(),
            recommendations: Vec::new(),
            related_patterns: Vec::new(),
            suppression: SuppressionInfo::default(),
            metrics: WarningMetrics::default(),
        }
    }

    /// Add context information to the warning
    pub fn with_context(mut self, context: WarningContext) -> Self {
        self.context = context;
        self
    }

    /// Add a recommendation to the warning
    pub fn with_recommendation(mut self, recommendation: Recommendation) -> Self {
        self.recommendations.push(recommendation);
        self
    }

    /// Add detection details
    pub fn with_detection_details(mut self, details: DetectionDetails) -> Self {
        self.detection_details = details;
        self
    }
}

impl WarningsSummary {
    /// Update summary with a new warning
    pub fn add_warning(&mut self, warning: &Warning) {
        self.total_warnings += 1;
        
        match warning.severity {
            Severity::Low => self.by_severity.low += 1,
            Severity::Medium => self.by_severity.medium += 1,
            Severity::High => self.by_severity.high += 1,
            Severity::Critical => self.by_severity.critical += 1,
        }

        let pattern_name = format!("{:?}", warning.pattern_type).to_lowercase();
        *self.by_pattern.entry(pattern_name).or_insert(0) += 1;

        // Update time range
        if let Some(ref mut time_range) = self.time_range {
            if warning.timestamp < time_range.first_warning {
                time_range.first_warning = warning.timestamp;
            }
            if warning.timestamp > time_range.last_warning {
                time_range.last_warning = warning.timestamp;
            }
        } else {
            self.time_range = Some(TimeRange {
                first_warning: warning.timestamp,
                last_warning: warning.timestamp,
            });
        }
    }
}