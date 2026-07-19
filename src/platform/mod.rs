//! Platform-specific optimizations and cross-platform compatibility
//!
//! This module provides platform-specific optimizations for file system monitoring,
//! path handling, and system integration across Linux, macOS, and Windows.

pub mod path_utils;
pub mod file_locking;
pub mod notifications;
pub mod process_management;

#[cfg(target_os = "linux")]
pub mod linux;

#[cfg(target_os = "macos")]
pub mod macos;

#[cfg(target_os = "windows")]
pub mod windows;

use std::path::{Path, PathBuf};
use std::time::Duration;
use crate::errors::GibraltarRailsError;

/// Platform identification and capabilities
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Platform {
    Linux,
    MacOS,
    Windows,
    Unix,      // Other Unix-like systems
    Unknown,
}

/// Platform-specific configuration and capabilities
#[derive(Debug, Clone)]
pub struct PlatformInfo {
    /// Platform type
    pub platform: Platform,
    /// Platform version string
    pub version: String,
    /// Architecture (`x86_64`, arm64, etc.)
    pub arch: String,
    /// File system capabilities
    pub fs_capabilities: FileSystemCapabilities,
    /// Recommended configuration
    pub recommended_config: PlatformConfig,
}

/// File system capabilities for the current platform
#[derive(Debug, Clone)]
pub struct FileSystemCapabilities {
    /// Native file system event support
    pub native_events: bool,
    /// Supports recursive directory watching
    pub recursive_watching: bool,
    /// Supports file locking
    pub file_locking: bool,
    /// Supports memory-mapped files
    pub memory_mapping: bool,
    /// Supports symbolic links
    pub symbolic_links: bool,
    /// Case-sensitive file system
    pub case_sensitive: bool,
    /// Maximum path length
    pub max_path_length: usize,
    /// Maximum filename length
    pub max_filename_length: usize,
}

/// Platform-specific configuration recommendations
#[derive(Debug, Clone)]
pub struct PlatformConfig {
    /// Recommended buffer size for file operations
    pub buffer_size: usize,
    /// Recommended polling interval
    pub poll_interval: Duration,
    /// Maximum file descriptors to use
    pub max_file_descriptors: usize,
    /// Use native APIs when available
    pub use_native_apis: bool,
    /// Enable performance optimizations
    pub enable_optimizations: bool,
}

/// Cross-platform utility functions
pub struct PlatformUtils;

impl PlatformUtils {
    /// Detect the current platform and capabilities
    pub fn detect_platform() -> PlatformInfo {
        let platform = Self::get_platform_type();
        let version = Self::get_platform_version();
        let arch = Self::get_architecture();
        let fs_capabilities = Self::detect_fs_capabilities(&platform);
        let recommended_config = Self::get_recommended_config(&platform);

        PlatformInfo {
            platform,
            version,
            arch,
            fs_capabilities,
            recommended_config,
        }
    }

    /// Get the current platform type
    fn get_platform_type() -> Platform {
        #[cfg(target_os = "linux")]
        return Platform::Linux;
        
        #[cfg(target_os = "macos")]
        return Platform::MacOS;
        
        #[cfg(target_os = "windows")]
        return Platform::Windows;
        
        #[cfg(all(unix, not(target_os = "linux"), not(target_os = "macos")))]
        return Platform::Unix;
        
        #[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows", unix)))]
        return Platform::Unknown;
    }

    /// Get platform version string
    fn get_platform_version() -> String {
        #[cfg(target_os = "linux")]
        {
            // Try to read from /proc/version
            if let Ok(version) = std::fs::read_to_string("/proc/version") {
                return version.lines().next().unwrap_or("Unknown").to_string();
            }
        }
        
        #[cfg(target_os = "macos")]
        {
            // Try to get macOS version
            if let Ok(output) = std::process::Command::new("sw_vers")
                .arg("-productVersion")
                .output()
            {
                if let Ok(version) = String::from_utf8(output.stdout) {
                    return version.trim().to_string();
                }
            }
        }
        
        #[cfg(target_os = "windows")]
        {
            // Windows version detection could be added here
            return "Windows".to_string();
        }
        
        "Unknown".to_string()
    }

    /// Get system architecture
    fn get_architecture() -> String {
        std::env::consts::ARCH.to_string()
    }

    /// Detect file system capabilities
    fn detect_fs_capabilities(platform: &Platform) -> FileSystemCapabilities {
        match platform {
            Platform::Linux => FileSystemCapabilities {
                native_events: true, // inotify
                recursive_watching: true,
                file_locking: true,
                memory_mapping: true,
                symbolic_links: true,
                case_sensitive: true,
                max_path_length: 4096,
                max_filename_length: 255,
            },
            Platform::MacOS => FileSystemCapabilities {
                native_events: true, // FSEvents
                recursive_watching: true,
                file_locking: true,
                memory_mapping: true,
                symbolic_links: true,
                case_sensitive: false, // Default HFS+ behavior
                max_path_length: 1024,
                max_filename_length: 255,
            },
            Platform::Windows => FileSystemCapabilities {
                native_events: true, // ReadDirectoryChangesW
                recursive_watching: true,
                file_locking: true,
                memory_mapping: true,
                symbolic_links: true, // Windows 10+ with developer mode
                case_sensitive: false,
                max_path_length: 260, // Traditional limit, can be higher with long path support
                max_filename_length: 255,
            },
            Platform::Unix => FileSystemCapabilities {
                native_events: false, // Fallback to polling
                recursive_watching: false,
                file_locking: true,
                memory_mapping: true,
                symbolic_links: true,
                case_sensitive: true,
                max_path_length: 1024,
                max_filename_length: 255,
            },
            Platform::Unknown => FileSystemCapabilities {
                native_events: false,
                recursive_watching: false,
                file_locking: false,
                memory_mapping: false,
                symbolic_links: false,
                case_sensitive: true,
                max_path_length: 256,
                max_filename_length: 64,
            },
        }
    }

    /// Get recommended configuration for platform
    fn get_recommended_config(platform: &Platform) -> PlatformConfig {
        match platform {
            Platform::Linux => PlatformConfig {
                buffer_size: 64 * 1024, // 64KB - good for inotify
                poll_interval: Duration::from_millis(50),
                max_file_descriptors: 1024,
                use_native_apis: true,
                enable_optimizations: true,
            },
            Platform::MacOS => PlatformConfig {
                buffer_size: 32 * 1024, // 32KB - FSEvents optimized
                poll_interval: Duration::from_millis(100),
                max_file_descriptors: 512,
                use_native_apis: true,
                enable_optimizations: true,
            },
            Platform::Windows => PlatformConfig {
                buffer_size: 128 * 1024, // 128KB - ReadDirectoryChangesW
                poll_interval: Duration::from_millis(200),
                max_file_descriptors: 256,
                use_native_apis: true,
                enable_optimizations: true,
            },
            Platform::Unix | Platform::Unknown => PlatformConfig {
                buffer_size: 16 * 1024, // 16KB - conservative
                poll_interval: Duration::from_millis(500),
                max_file_descriptors: 128,
                use_native_apis: false,
                enable_optimizations: false,
            },
        }
    }

    /// Optimize notify watcher configuration for platform
    pub fn optimize_watcher_config(
        platform: &Platform,
        mut config: notify::Config,
    ) -> notify::Config {
        match platform {
            Platform::Linux => {
                #[cfg(target_os = "linux")]
                {
                    // Configure inotify-specific settings
                    config = config.with_poll_interval(Duration::from_millis(50));
                }
                config
            }
            Platform::MacOS => {
                #[cfg(target_os = "macos")]
                {
                    // Configure FSEvents-specific settings
                    config = config.with_poll_interval(Duration::from_millis(100));
                }
                config
            }
            Platform::Windows => {
                #[cfg(target_os = "windows")]
                {
                    // Configure Windows-specific settings
                    config = config.with_poll_interval(Duration::from_millis(200));
                }
                config
            }
            _ => {
                // Use conservative settings for unknown platforms
                config.with_poll_interval(Duration::from_millis(500))
            }
        }
    }

    /// Check if a path is valid for the current platform
    pub fn validate_path(path: &Path, platform_info: &PlatformInfo) -> Result<(), GibraltarRailsError> {
        let path_str = path.to_string_lossy();
        
        // Check path length
        if path_str.len() > platform_info.fs_capabilities.max_path_length {
            return Err(GibraltarRailsError::Platform(
                format!("Path too long: {} characters (max: {})", 
                    path_str.len(), 
                    platform_info.fs_capabilities.max_path_length)
            ));
        }
        
        // Check filename length
        if let Some(filename) = path.file_name() {
            let filename_str = filename.to_string_lossy();
            if filename_str.len() > platform_info.fs_capabilities.max_filename_length {
                return Err(GibraltarRailsError::Platform(
                    format!("Filename too long: {} characters (max: {})", 
                        filename_str.len(), 
                        platform_info.fs_capabilities.max_filename_length)
                ));
            }
        }
        
        // Platform-specific path validation
        match platform_info.platform {
            Platform::Windows => {
                // Check for invalid Windows characters
                let invalid_chars = ['<', '>', ':', '"', '|', '?', '*'];
                if path_str.chars().any(|c| invalid_chars.contains(&c)) {
                    return Err(GibraltarRailsError::Platform(
                        "Path contains invalid Windows characters".to_string()
                    ));
                }
                
                // Check for reserved names
                let filename = path.file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("");
                let reserved_names = [
                    "CON", "PRN", "AUX", "NUL",
                    "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8", "COM9",
                    "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
                ];
                if reserved_names.iter().any(|&name| 
                    filename.eq_ignore_ascii_case(name)
                ) {
                    return Err(GibraltarRailsError::Platform(
                        format!("Path uses reserved Windows filename: {}", filename)
                    ));
                }
            }
            _ => {
                // Unix-like systems generally have fewer restrictions
                // Check for null bytes (invalid in all Unix-like systems)
                if path_str.contains('\0') {
                    return Err(GibraltarRailsError::Platform(
                        "Path contains null bytes".to_string()
                    ));
                }
            }
        }
        
        Ok(())
    }

    /// Normalize path for the current platform
    pub fn normalize_path(path: &Path, platform_info: &PlatformInfo) -> PathBuf {
        let mut normalized = path.to_path_buf();
        
        match platform_info.platform {
            Platform::Windows => {
                // Convert forward slashes to backslashes on Windows
                let path_str = normalized.to_string_lossy();
                let windows_path = path_str.replace('/', "\\");
                normalized = PathBuf::from(windows_path);
            }
            _ => {
                // Unix-like systems prefer forward slashes
                // PathBuf handles this automatically
            }
        }
        
        normalized
    }

    /// Get temporary directory for the platform
    pub fn get_temp_dir() -> PathBuf {
        std::env::temp_dir()
    }

    /// Get application data directory for the platform
    pub fn get_app_data_dir() -> Result<PathBuf, GibraltarRailsError> {
        let app_name = "gibraltar_rails";
        
        match Self::get_platform_type() {
            Platform::Linux | Platform::Unix => {
                // Use XDG Base Directory specification
                if let Ok(xdg_data_home) = std::env::var("XDG_DATA_HOME") {
                    Ok(PathBuf::from(xdg_data_home).join(app_name))
                } else if let Some(home) = dirs::home_dir() {
                    Ok(home.join(".local/share").join(app_name))
                } else {
                    Err(GibraltarRailsError::Platform(
                        "Cannot determine home directory".to_string()
                    ))
                }
            }
            Platform::MacOS => {
                if let Some(home) = dirs::home_dir() {
                    Ok(home.join("Library/Application Support").join(app_name))
                } else {
                    Err(GibraltarRailsError::Platform(
                        "Cannot determine home directory".to_string()
                    ))
                }
            }
            Platform::Windows => {
                if let Some(app_data) = dirs::data_dir() {
                    Ok(app_data.join(app_name))
                } else {
                    Err(GibraltarRailsError::Platform(
                        "Cannot determine application data directory".to_string()
                    ))
                }
            }
            Platform::Unknown => {
                Err(GibraltarRailsError::Platform(
                    "Unknown platform - cannot determine app data directory".to_string()
                ))
            }
        }
    }

    /// Get configuration directory for the platform
    pub fn get_config_dir() -> Result<PathBuf, GibraltarRailsError> {
        let app_name = "gibraltar_rails";
        
        match Self::get_platform_type() {
            Platform::Linux | Platform::Unix => {
                if let Ok(xdg_config_home) = std::env::var("XDG_CONFIG_HOME") {
                    Ok(PathBuf::from(xdg_config_home).join(app_name))
                } else if let Some(home) = dirs::home_dir() {
                    Ok(home.join(".config").join(app_name))
                } else {
                    Err(GibraltarRailsError::Platform(
                        "Cannot determine home directory".to_string()
                    ))
                }
            }
            Platform::MacOS => {
                if let Some(home) = dirs::home_dir() {
                    Ok(home.join("Library/Preferences").join(app_name))
                } else {
                    Err(GibraltarRailsError::Platform(
                        "Cannot determine home directory".to_string()
                    ))
                }
            }
            Platform::Windows => {
                if let Some(config_dir) = dirs::config_dir() {
                    Ok(config_dir.join(app_name))
                } else {
                    Err(GibraltarRailsError::Platform(
                        "Cannot determine configuration directory".to_string()
                    ))
                }
            }
            Platform::Unknown => {
                Err(GibraltarRailsError::Platform(
                    "Unknown platform - cannot determine config directory".to_string()
                ))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_platform_detection() {
        let platform_info = PlatformUtils::detect_platform();
        
        // Should detect a valid platform
        assert!(!matches!(platform_info.platform, Platform::Unknown));
        
        // Should have reasonable capabilities
        assert!(platform_info.fs_capabilities.max_path_length > 0);
        assert!(platform_info.fs_capabilities.max_filename_length > 0);
    }

    #[test]
    fn test_path_validation() {
        let platform_info = PlatformUtils::detect_platform();
        
        // Valid path should pass
        let valid_path = Path::new("test.jsonl");
        assert!(PlatformUtils::validate_path(valid_path, &platform_info).is_ok());
        
        // Path with null byte should fail on Unix-like systems
        if !matches!(platform_info.platform, Platform::Windows) {
            let invalid_path = Path::new("test\0file");
            assert!(PlatformUtils::validate_path(invalid_path, &platform_info).is_err());
        }
    }

    #[test]
    fn test_directory_access() {
        // Should be able to determine temp directory
        let temp_dir = PlatformUtils::get_temp_dir();
        assert!(temp_dir.exists());
        
        // Should be able to determine app directories
        let app_data = PlatformUtils::get_app_data_dir();
        let config_dir = PlatformUtils::get_config_dir();
        
        // These might not exist yet, but should be valid paths
        assert!(app_data.is_ok());
        assert!(config_dir.is_ok());
    }

    #[test]
    fn test_path_normalization() {
        let platform_info = PlatformUtils::detect_platform();
        let test_path = Path::new("test/path/file.txt");
        
        let normalized = PlatformUtils::normalize_path(test_path, &platform_info);
        assert!(!normalized.as_os_str().is_empty());
    }
}