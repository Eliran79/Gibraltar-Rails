# Gibraltar-Rails Application Bootstrap and Module Orchestration Architecture

## Overview

This document provides a comprehensive architectural specification for Gibraltar-Rails' main application bootstrap and module orchestration system. The design emphasizes modularity, async-first architecture, graceful error handling, and production-ready observability while maintaining resource efficiency and easy deployment.

## Table of Contents

1. [Application Bootstrap Architecture](#1-application-bootstrap-architecture)
2. [Module Orchestration Design](#2-module-orchestration-design)  
3. [Core Modules Architecture](#3-core-modules-architecture)
4. [Service Layer Design](#4-service-layer-design)
5. [Error Handling and Resilience](#5-error-handling-and-resilience)
6. [Performance and Resource Management](#6-performance-and-resource-management)
7. [Testing and Quality Assurance](#7-testing-and-quality-assurance)
8. [Implementation Roadmap](#8-implementation-roadmap)

---

## 1. Application Bootstrap Architecture

### 1.1 Main Application Entry Point

**Core Bootstrap Structure:**
```rust
// src/main.rs
use gibraltar-rails::bootstrap::{Application, ApplicationBuilder, RuntimeConfig};
use gibraltar-rails::error::Result;
use tokio::signal;

#[tokio::main]
async fn main() -> Result<()> {
    // Initialize application with bootstrap configuration
    let app = ApplicationBuilder::new()
        .with_config_discovery()
        .with_logging_init()
        .with_telemetry()
        .with_signal_handlers()
        .with_resource_monitoring()
        .build()
        .await?;
    
    // Start the application
    let shutdown = app.start().await?;
    
    // Wait for shutdown signal
    tokio::select! {
        _ = signal::ctrl_c() => {
            log::info!("Received SIGINT, initiating graceful shutdown");
        }
        _ = shutdown.cancelled() => {
            log::info!("Shutdown signal received from application");
        }
    }
    
    // Perform graceful shutdown
    app.shutdown().await?;
    
    Ok(())
}
```

**Application Builder Pattern:**
```rust
// src/bootstrap/application.rs
use std::sync::Arc;
use tokio::sync::RwLock;
use tokio_util::sync::CancellationToken;

pub struct ApplicationBuilder {
    config: Option<ApplicationConfig>,
    logger_config: Option<LoggerConfig>,
    telemetry_config: Option<TelemetryConfig>,
    resource_limits: Option<ResourceLimits>,
    signal_handlers: Vec<SignalHandler>,
    modules: Vec<Box<dyn ModuleBuilder>>,
}

impl ApplicationBuilder {
    pub fn new() -> Self {
        Self {
            config: None,
            logger_config: None,
            telemetry_config: None,
            resource_limits: None,
            signal_handlers: Vec::new(),
            modules: Vec::new(),
        }
    }
    
    pub fn with_config_discovery(mut self) -> Self {
        self.config = Some(ApplicationConfig::discover());
        self
    }
    
    pub fn with_logging_init(mut self) -> Self {
        self.logger_config = Some(LoggerConfig::from_env());
        self
    }
    
    pub fn with_telemetry(mut self) -> Self {
        self.telemetry_config = Some(TelemetryConfig::default());
        self
    }
    
    pub async fn build(self) -> Result<Application> {
        // 1. Initialize configuration
        let config = self.config.unwrap_or_default();
        let runtime_config = RuntimeConfig::from_application_config(&config)?;
        
        // 2. Initialize logging system first
        let logger = self.init_logging(&runtime_config)?;
        
        // 3. Initialize service container
        let service_container = ServiceContainer::new();
        service_container.register_singleton(Arc::clone(&logger))?;
        
        // 4. Initialize resource monitor
        let resource_monitor = ResourceMonitor::new(
            self.resource_limits.unwrap_or_default()
        );
        service_container.register_singleton(Arc::new(resource_monitor))?;
        
        // 5. Initialize module orchestrator
        let orchestrator = ModuleOrchestrator::new(
            Arc::clone(&service_container)
        )?;
        
        // 6. Register core modules
        let core_modules = self.create_core_modules(&runtime_config).await?;
        for module in core_modules {
            orchestrator.register_module(module).await?;
        }
        
        // 7. Initialize application instance
        Ok(Application {
            config: runtime_config,
            service_container,
            orchestrator: Arc::new(RwLock::new(orchestrator)),
            shutdown_token: CancellationToken::new(),
            health_monitor: HealthMonitor::new(),
            _logger: logger,
        })
    }
}
```

### 1.2 Dependency Injection and Service Container

**Service Container Design:**
```rust
// src/bootstrap/service_container.rs
use std::any::{Any, TypeId};
use std::collections::HashMap;
use std::sync::{Arc, RwLock};
use async_trait::async_trait;

pub struct ServiceContainer {
    services: RwLock<HashMap<TypeId, Arc<dyn Any + Send + Sync>>>,
    factories: RwLock<HashMap<TypeId, Box<dyn ServiceFactory>>>,
    singletons: RwLock<HashMap<TypeId, Arc<dyn Any + Send + Sync>>>,
    scoped_services: RwLock<HashMap<String, HashMap<TypeId, Arc<dyn Any + Send + Sync>>>>,
}

#[async_trait]
pub trait Service: Send + Sync + 'static {
    async fn start(&self) -> Result<()>;
    async fn stop(&self) -> Result<()>;
    fn health_check(&self) -> HealthStatus;
}

#[async_trait]
pub trait ServiceFactory: Send + Sync {
    async fn create(&self, container: &ServiceContainer) -> Result<Arc<dyn Any + Send + Sync>>;
}

impl ServiceContainer {
    pub fn new() -> Arc<Self> {
        Arc::new(ServiceContainer {
            services: RwLock::new(HashMap::new()),
            factories: RwLock::new(HashMap::new()),
            singletons: RwLock::new(HashMap::new()),
            scoped_services: RwLock::new(HashMap::new()),
        })
    }
    
    /// Register a singleton service instance
    pub fn register_singleton<T>(&self, service: Arc<T>) -> Result<()>
    where
        T: Any + Send + Sync + 'static,
    {
        let type_id = TypeId::of::<T>();
        let mut singletons = self.singletons.write()
            .map_err(|_| ServiceError::ContainerLockError)?;
        
        singletons.insert(type_id, service);
        Ok(())
    }
    
    /// Register a service factory for lazy instantiation
    pub fn register_factory<T>(&self, factory: Box<dyn ServiceFactory>) -> Result<()>
    where
        T: Any + Send + Sync + 'static,
    {
        let type_id = TypeId::of::<T>();
        let mut factories = self.factories.write()
            .map_err(|_| ServiceError::ContainerLockError)?;
        
        factories.insert(type_id, factory);
        Ok(())
    }
    
    /// Resolve a service instance
    pub async fn resolve<T>(&self) -> Result<Arc<T>>
    where
        T: Any + Send + Sync + 'static,
    {
        let type_id = TypeId::of::<T>();
        
        // Check singletons first
        {
            let singletons = self.singletons.read()
                .map_err(|_| ServiceError::ContainerLockError)?;
            if let Some(service) = singletons.get(&type_id) {
                return service
                    .clone()
                    .downcast::<T>()
                    .map_err(|_| ServiceError::DowncastError {
                        type_name: std::any::type_name::<T>().to_string(),
                    });
            }
        }
        
        // Try to create from factory
        let factory = {
            let factories = self.factories.read()
                .map_err(|_| ServiceError::ContainerLockError)?;
            factories.get(&type_id).cloned()
        };
        
        if let Some(factory) = factory {
            let service = factory.create(self).await?;
            return service
                .downcast::<T>()
                .map_err(|_| ServiceError::DowncastError {
                    type_name: std::any::type_name::<T>().to_string(),
                });
        }
        
        Err(ServiceError::ServiceNotFound {
            type_name: std::any::type_name::<T>().to_string(),
        })
    }
    
    /// Create a scoped container for a specific operation
    pub fn create_scope(&self, scope_id: String) -> ScopedContainer {
        ScopedContainer::new(Arc::new(self.clone()), scope_id)
    }
}

pub struct ScopedContainer {
    parent: Arc<ServiceContainer>,
    scope_id: String,
}

impl ScopedContainer {
    fn new(parent: Arc<ServiceContainer>, scope_id: String) -> Self {
        Self { parent, scope_id }
    }
    
    pub async fn resolve_scoped<T>(&self) -> Result<Arc<T>>
    where
        T: Any + Send + Sync + 'static,
    {
        let type_id = TypeId::of::<T>();
        
        // Check scoped services first
        {
            let scoped = self.parent.scoped_services.read()
                .map_err(|_| ServiceError::ContainerLockError)?;
            if let Some(scope_map) = scoped.get(&self.scope_id) {
                if let Some(service) = scope_map.get(&type_id) {
                    return service
                        .clone()
                        .downcast::<T>()
                        .map_err(|_| ServiceError::DowncastError {
                            type_name: std::any::type_name::<T>().to_string(),
                        });
                }
            }
        }
        
        // Fall back to parent container resolution
        self.parent.resolve::<T>().await
    }
}
```

### 1.3 Configuration Loading and Validation Pipeline

**Configuration Management:**
```rust
// src/bootstrap/config.rs
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use validator::{Validate, ValidationError};

#[derive(Debug, Clone, Serialize, Deserialize, Validate)]
pub struct ApplicationConfig {
    #[validate(nested)]
    pub runtime: RuntimeConfig,
    
    #[validate(nested)]
    pub logging: LoggingConfig,
    
    #[validate(nested)]
    pub modules: ModulesConfig,
    
    #[validate(nested)]
    pub resources: ResourceConfig,
    
    #[validate(nested)]
    pub monitoring: MonitoringConfig,
}

impl ApplicationConfig {
    /// Discover configuration from multiple sources with precedence
    pub fn discover() -> Result<Self> {
        let mut config_builder = ConfigBuilder::new();
        
        // 1. Load default configuration
        config_builder = config_builder.with_defaults();
        
        // 2. Load from global config file
        if let Some(global_config) = Self::find_global_config()? {
            config_builder = config_builder.with_file(global_config)?;
        }
        
        // 3. Load from project-local config
        if let Some(local_config) = Self::find_local_config()? {
            config_builder = config_builder.with_file(local_config)?;
        }
        
        // 4. Override with environment variables
        config_builder = config_builder.with_env_overrides()?;
        
        // 5. Override with command line arguments
        config_builder = config_builder.with_cli_args()?;
        
        let config = config_builder.build()?;
        
        // 6. Validate the final configuration
        config.validate()
            .map_err(ConfigError::ValidationFailed)?;
        
        Ok(config)
    }
    
    fn find_global_config() -> Result<Option<PathBuf>> {
        let possible_paths = [
            dirs::config_dir().map(|d| d.join("gibraltar-rails/config.json")),
            Some(PathBuf::from("/etc/gibraltar-rails/config.json")),
            Some(PathBuf::from("/usr/local/etc/gibraltar-rails/config.json")),
        ];
        
        for path in possible_paths.into_iter().flatten() {
            if path.exists() && path.is_file() {
                return Ok(Some(path));
            }
        }
        
        Ok(None)
    }
    
    fn find_local_config() -> Result<Option<PathBuf>> {
        let mut current_dir = std::env::current_dir()?;
        
        loop {
            let config_file = current_dir.join(".claude/gibraltar-rails-config.json");
            if config_file.exists() {
                return Ok(Some(config_file));
            }
            
            match current_dir.parent() {
                Some(parent) => current_dir = parent.to_path_buf(),
                None => break,
            }
        }
        
        Ok(None)
    }
}

pub struct ConfigBuilder {
    config: serde_json::Value,
    sources: Vec<ConfigSource>,
}

#[derive(Debug)]
enum ConfigSource {
    Default,
    File(PathBuf),
    Environment,
    CommandLine,
}

impl ConfigBuilder {
    pub fn new() -> Self {
        Self {
            config: serde_json::json!({}),
            sources: Vec::new(),
        }
    }
    
    pub fn with_defaults(mut self) -> Self {
        let defaults = serde_json::json!({
            "runtime": {
                "worker_threads": null, // Auto-detect
                "max_blocking_threads": 512,
                "thread_stack_size": 2097152, // 2MB
                "thread_keep_alive": 10000 // 10s
            },
            "logging": {
                "level": "info",
                "format": "json",
                "console": true,
                "file": null
            },
            "modules": {
                "config": { "enabled": true, "priority": 100 },
                "cli": { "enabled": true, "priority": 90 },
                "streaming": { "enabled": true, "priority": 80 },
                "detection": { "enabled": true, "priority": 70 },
                "hooks": { "enabled": true, "priority": 60 },
                "storage": { "enabled": true, "priority": 50 }
            },
            "resources": {
                "max_memory_mb": 512,
                "max_cpu_percent": 50,
                "max_file_handles": 1024,
                "gc_interval_secs": 300
            },
            "monitoring": {
                "health_check_interval": 30,
                "metrics_enabled": true,
                "telemetry_enabled": false
            }
        });
        
        self.config = Self::merge_configs(defaults, self.config);
        self.sources.push(ConfigSource::Default);
        self
    }
    
    pub fn with_file(mut self, path: PathBuf) -> Result<Self> {
        let content = std::fs::read_to_string(&path)
            .map_err(|e| ConfigError::FileReadError {
                path: path.clone(),
                source: e,
            })?;
            
        let file_config: serde_json::Value = serde_json::from_str(&content)
            .map_err(|e| ConfigError::ParseError {
                path: path.clone(),
                source: e,
            })?;
        
        self.config = Self::merge_configs(self.config, file_config);
        self.sources.push(ConfigSource::File(path));
        Ok(self)
    }
    
    pub fn with_env_overrides(mut self) -> Result<Self> {
        let env_mappings = [
            ("CLAUDERAILS_LOG_LEVEL", "logging.level"),
            ("CLAUDERAILS_LOG_FORMAT", "logging.format"),
            ("CLAUDERAILS_MAX_MEMORY", "resources.max_memory_mb"),
            ("CLAUDERAILS_MAX_CPU", "resources.max_cpu_percent"),
            ("CLAUDERAILS_WORKER_THREADS", "runtime.worker_threads"),
            ("CLAUDERAILS_HEALTH_INTERVAL", "monitoring.health_check_interval"),
        ];
        
        for (env_var, config_path) in &env_mappings {
            if let Ok(value) = std::env::var(env_var) {
                Self::set_config_path(&mut self.config, config_path, &value)?;
            }
        }
        
        self.sources.push(ConfigSource::Environment);
        Ok(self)
    }
    
    fn merge_configs(base: serde_json::Value, overlay: serde_json::Value) -> serde_json::Value {
        match (base, overlay) {
            (serde_json::Value::Object(mut base_obj), serde_json::Value::Object(overlay_obj)) => {
                for (key, value) in overlay_obj {
                    match base_obj.get(&key) {
                        Some(base_value) => {
                            base_obj.insert(key, Self::merge_configs(base_value.clone(), value));
                        }
                        None => {
                            base_obj.insert(key, value);
                        }
                    }
                }
                serde_json::Value::Object(base_obj)
            }
            (_, overlay) => overlay, // Overlay completely replaces base for non-objects
        }
    }
}
```

### 1.4 Logging System Initialization

**Structured Logging Setup:**
```rust
// src/bootstrap/logging.rs
use tracing_subscriber::{EnvFilter, Layer};
use tracing_subscriber::fmt::format::FmtSpan;
use tracing_subscriber::prelude::*;
use std::sync::Arc;

pub struct Logger {
    _guard: tracing_appender::non_blocking::WorkerGuard,
    filter: EnvFilter,
}

impl Logger {
    pub fn new(config: &LoggingConfig) -> Result<Arc<Self>> {
        // Create console layer
        let console_layer = tracing_subscriber::fmt::layer()
            .with_target(true)
            .with_thread_ids(true)
            .with_thread_names(true)
            .with_span_events(FmtSpan::CLOSE)
            .with_writer(std::io::stdout)
            .with_filter(EnvFilter::from_str(&config.level)?);
        
        // Create file layer if configured
        let file_layer = if let Some(ref file_path) = config.file {
            let file_appender = tracing_appender::rolling::daily(
                file_path.parent().unwrap_or(Path::new(".")),
                file_path.file_name().unwrap_or("gibraltar-rails.log".as_ref())
            );
            let (non_blocking, guard) = tracing_appender::non_blocking(file_appender);
            
            Some((
                tracing_subscriber::fmt::layer()
                    .json()
                    .with_writer(non_blocking)
                    .with_filter(EnvFilter::from_str(&config.level)?),
                guard
            ))
        } else {
            None
        };
        
        // Initialize subscriber
        let subscriber = tracing_subscriber::registry().with(console_layer);
        
        let (subscriber, guard) = if let Some((file_layer, file_guard)) = file_layer {
            (subscriber.with(file_layer), Some(file_guard))
        } else {
            (subscriber, None)
        };
        
        // Add performance monitoring layer
        let performance_layer = PerformanceLayer::new()
            .with_filter(EnvFilter::from_str("debug")?);
        let subscriber = subscriber.with(performance_layer);
        
        tracing::subscriber::set_global_default(subscriber)
            .map_err(LoggingError::SetGlobalSubscriberFailed)?;
        
        // Set up panic handler with structured logging
        std::panic::set_hook(Box::new(|panic_info| {
            let payload = panic_info.payload();
            let message = if let Some(s) = payload.downcast_ref::<&str>() {
                *s
            } else if let Some(s) = payload.downcast_ref::<String>() {
                s.as_str()
            } else {
                "Unknown panic payload"
            };
            
            let location = panic_info.location().map(|loc| {
                format!("{}:{}:{}", loc.file(), loc.line(), loc.column())
            }).unwrap_or_else(|| "Unknown location".to_string());
            
            tracing::error!(
                message = %message,
                location = %location,
                "Application panic occurred"
            );
        }));
        
        Ok(Arc::new(Logger {
            _guard: guard.unwrap_or_else(|| {
                // Create a dummy guard if no file logging
                let (_, guard) = tracing_appender::non_blocking(std::io::sink());
                guard
            }),
            filter: EnvFilter::from_str(&config.level)?,
        }))
    }
    
    pub fn update_filter(&self, new_level: &str) -> Result<()> {
        // Note: In a real implementation, we'd need to update the subscriber
        // This is a simplified version showing the interface
        tracing::warn!("Dynamic log level updates not yet implemented");
        Ok(())
    }
}

/// Custom performance monitoring layer
struct PerformanceLayer {
    slow_operation_threshold: std::time::Duration,
}

impl PerformanceLayer {
    fn new() -> Self {
        Self {
            slow_operation_threshold: std::time::Duration::from_millis(100),
        }
    }
}

impl<S> Layer<S> for PerformanceLayer
where
    S: tracing::Subscriber + for<'lookup> tracing_subscriber::registry::LookupSpan<'lookup>,
{
    fn on_enter(&self, id: &tracing::span::Id, ctx: tracing_subscriber::layer::Context<'_, S>) {
        if let Some(span) = ctx.span(id) {
            span.extensions_mut().insert(std::time::Instant::now());
        }
    }
    
    fn on_close(&self, id: tracing::span::Id, ctx: tracing_subscriber::layer::Context<'_, S>) {
        if let Some(span) = ctx.span(&id) {
            if let Some(start_time) = span.extensions().get::<std::time::Instant>() {
                let elapsed = start_time.elapsed();
                if elapsed > self.slow_operation_threshold {
                    tracing::warn!(
                        span_name = %span.name(),
                        duration_ms = elapsed.as_millis(),
                        "Slow operation detected"
                    );
                }
            }
        }
    }
}
```

---

## 2. Module Orchestration Design

### 2.1 Service Lifecycle Management

**Module Orchestrator:**
```rust
// src/orchestration/mod.rs
use std::collections::{HashMap, BTreeMap};
use std::sync::Arc;
use tokio::sync::RwLock;
use async_trait::async_trait;

pub struct ModuleOrchestrator {
    modules: RwLock<BTreeMap<u32, Box<dyn Module>>>, // Priority-ordered modules
    dependencies: RwLock<HashMap<String, Vec<String>>>,
    startup_order: RwLock<Vec<String>>,
    shutdown_order: RwLock<Vec<String>>,
    service_container: Arc<ServiceContainer>,
    health_monitor: Arc<HealthMonitor>,
}

#[async_trait]
pub trait Module: Send + Sync + 'static {
    fn name(&self) -> &str;
    fn priority(&self) -> u32; // Lower numbers start first
    fn dependencies(&self) -> Vec<String>;
    
    async fn initialize(&mut self, container: &ServiceContainer) -> Result<()>;
    async fn start(&mut self) -> Result<()>;
    async fn stop(&mut self) -> Result<()>;
    async fn health_check(&self) -> HealthStatus;
    
    // Optional hooks for lifecycle events
    async fn on_dependency_ready(&mut self, _dependency: &str) -> Result<()> {
        Ok(())
    }
    
    async fn on_shutdown_signal(&mut self) -> Result<()> {
        Ok(())
    }
}

impl ModuleOrchestrator {
    pub fn new(service_container: Arc<ServiceContainer>) -> Result<Self> {
        Ok(ModuleOrchestrator {
            modules: RwLock::new(BTreeMap::new()),
            dependencies: RwLock::new(HashMap::new()),
            startup_order: RwLock::new(Vec::new()),
            shutdown_order: RwLock::new(Vec::new()),
            service_container,
            health_monitor: Arc::new(HealthMonitor::new()),
        })
    }
    
    pub async fn register_module(&self, mut module: Box<dyn Module>) -> Result<()> {
        let name = module.name().to_string();
        let priority = module.priority();
        let deps = module.dependencies();
        
        tracing::info!(
            module = %name,
            priority = priority,
            dependencies = ?deps,
            "Registering module"
        );
        
        // Initialize the module with service container
        module.initialize(&self.service_container).await
            .map_err(|e| OrchestrationError::ModuleInitializationFailed {
                module_name: name.clone(),
                source: Box::new(e),
            })?;
        
        // Store module and dependencies
        let mut modules = self.modules.write().await;
        modules.insert(priority, module);
        
        let mut dependencies = self.dependencies.write().await;
        dependencies.insert(name, deps);
        
        // Recalculate startup order
        self.calculate_startup_order().await?;
        
        Ok(())
    }
    
    pub async fn start_all_modules(&self) -> Result<()> {
        let startup_order = self.startup_order.read().await.clone();
        
        tracing::info!(
            order = ?startup_order,
            "Starting modules in dependency order"
        );
        
        for module_name in startup_order {
            self.start_module(&module_name).await?;
        }
        
        Ok(())
    }
    
    async fn start_module(&self, module_name: &str) -> Result<()> {
        let _timer = tracing::info_span!("start_module", module = %module_name).entered();
        
        // Find and start the module
        let mut modules = self.modules.write().await;
        let module = modules.values_mut()
            .find(|m| m.name() == module_name)
            .ok_or_else(|| OrchestrationError::ModuleNotFound {
                module_name: module_name.to_string(),
            })?;
        
        // Check dependencies are satisfied
        self.verify_dependencies(module_name).await?;
        
        // Start the module
        module.start().await
            .map_err(|e| OrchestrationError::ModuleStartFailed {
                module_name: module_name.to_string(),
                source: Box::new(e),
            })?;
        
        // Register for health monitoring
        self.health_monitor.register_module(module_name.to_string()).await;
        
        // Notify dependent modules
        self.notify_dependency_ready(module_name).await?;
        
        tracing::info!(module = %module_name, "Module started successfully");
        Ok(())
    }
    
    pub async fn shutdown_all_modules(&self) -> Result<()> {
        let shutdown_order = {
            let startup_order = self.startup_order.read().await;
            let mut shutdown_order: Vec<_> = startup_order.iter().cloned().collect();
            shutdown_order.reverse(); // Shutdown in reverse order
            shutdown_order
        };
        
        tracing::info!(
            order = ?shutdown_order,
            "Shutting down modules in reverse order"
        );
        
        for module_name in shutdown_order {
            if let Err(e) = self.shutdown_module(&module_name).await {
                tracing::error!(
                    module = %module_name,
                    error = %e,
                    "Error shutting down module"
                );
                // Continue with other modules
            }
        }
        
        Ok(())
    }
    
    async fn shutdown_module(&self, module_name: &str) -> Result<()> {
        let _timer = tracing::info_span!("shutdown_module", module = %module_name).entered();
        
        let mut modules = self.modules.write().await;
        let module = modules.values_mut()
            .find(|m| m.name() == module_name)
            .ok_or_else(|| OrchestrationError::ModuleNotFound {
                module_name: module_name.to_string(),
            })?;
        
        // Send shutdown signal
        module.on_shutdown_signal().await?;
        
        // Stop the module with timeout
        tokio::time::timeout(
            std::time::Duration::from_secs(30),
            module.stop()
        ).await
            .map_err(|_| OrchestrationError::ModuleShutdownTimeout {
                module_name: module_name.to_string(),
                timeout_secs: 30,
            })?
            .map_err(|e| OrchestrationError::ModuleShutdownFailed {
                module_name: module_name.to_string(),
                source: Box::new(e),
            })?;
        
        // Unregister from health monitoring
        self.health_monitor.unregister_module(module_name).await;
        
        tracing::info!(module = %module_name, "Module shutdown complete");
        Ok(())
    }
    
    async fn calculate_startup_order(&self) -> Result<()> {
        let dependencies = self.dependencies.read().await;
        
        // Topological sort for dependency order
        let mut order = Vec::new();
        let mut visited = std::collections::HashSet::new();
        let mut visiting = std::collections::HashSet::new();
        
        for module_name in dependencies.keys() {
            if !visited.contains(module_name) {
                self.visit_for_order(
                    module_name,
                    &dependencies,
                    &mut visited,
                    &mut visiting,
                    &mut order,
                )?;
            }
        }
        
        // Update startup order
        let mut startup_order = self.startup_order.write().await;
        *startup_order = order;
        
        tracing::debug!(
            startup_order = ?*startup_order,
            "Calculated module startup order"
        );
        
        Ok(())
    }
    
    fn visit_for_order(
        &self,
        module_name: &str,
        dependencies: &HashMap<String, Vec<String>>,
        visited: &mut std::collections::HashSet<String>,
        visiting: &mut std::collections::HashSet<String>,
        order: &mut Vec<String>,
    ) -> Result<()> {
        if visiting.contains(module_name) {
            return Err(OrchestrationError::CircularDependency {
                module_name: module_name.to_string(),
            });
        }
        
        if visited.contains(module_name) {
            return Ok(());
        }
        
        visiting.insert(module_name.to_string());
        
        if let Some(deps) = dependencies.get(module_name) {
            for dep in deps {
                self.visit_for_order(dep, dependencies, visited, visiting, order)?;
            }
        }
        
        visiting.remove(module_name);
        visited.insert(module_name.to_string());
        order.push(module_name.to_string());
        
        Ok(())
    }
}
```

### 2.2 Inter-Module Communication

**Message Bus System:**
```rust
// src/orchestration/message_bus.rs
use std::sync::Arc;
use tokio::sync::{mpsc, RwLock, broadcast};
use std::collections::HashMap;
use serde::{Serialize, Deserialize};

pub struct MessageBus {
    publishers: RwLock<HashMap<String, broadcast::Sender<ModuleMessage>>>,
    subscribers: RwLock<HashMap<String, Vec<mpsc::UnboundedSender<ModuleMessage>>>>,
    message_history: RwLock<Vec<ModuleMessage>>,
    max_history: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModuleMessage {
    pub id: String,
    pub sender: String,
    pub receiver: Option<String>, // None for broadcast
    pub message_type: MessageType,
    pub payload: serde_json::Value,
    pub timestamp: chrono::DateTime<chrono::Utc>,
    pub priority: MessagePriority,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum MessageType {
    // Lifecycle events
    ModuleStarted,
    ModuleStopping,
    ModuleFailed,
    
    // Configuration changes
    ConfigUpdated,
    SettingsChanged,
    
    // Data flow
    PatternDetected,
    WarningGenerated,
    FileUpdated,
    
    // System events
    ResourceWarning,
    HealthCheck,
    
    // Custom application messages
    Custom(String),
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
pub enum MessagePriority {
    Low = 1,
    Normal = 2,
    High = 3,
    Critical = 4,
}

impl MessageBus {
    pub fn new() -> Arc<Self> {
        Arc::new(MessageBus {
            publishers: RwLock::new(HashMap::new()),
            subscribers: RwLock::new(HashMap::new()),
            message_history: RwLock::new(Vec::new()),
            max_history: 1000,
        })
    }
    
    pub async fn publish(&self, message: ModuleMessage) -> Result<()> {
        // Add to history
        {
            let mut history = self.message_history.write().await;
            history.push(message.clone());
            if history.len() > self.max_history {
                history.remove(0);
            }
        }
        
        // Publish to specific receiver
        if let Some(ref receiver) = message.receiver {
            self.send_to_subscriber(receiver, &message).await?;
        } else {
            // Broadcast to all subscribers
            self.broadcast_message(&message).await?;
        }
        
        Ok(())
    }
    
    pub async fn subscribe(&self, subscriber_id: String) -> mpsc::UnboundedReceiver<ModuleMessage> {
        let (tx, rx) = mpsc::unbounded_channel();
        
        let mut subscribers = self.subscribers.write().await;
        subscribers.entry(subscriber_id).or_insert_with(Vec::new).push(tx);
        
        rx
    }
    
    pub async fn unsubscribe(&self, subscriber_id: &str) {
        let mut subscribers = self.subscribers.write().await;
        subscribers.remove(subscriber_id);
    }
    
    async fn send_to_subscriber(&self, receiver: &str, message: &ModuleMessage) -> Result<()> {
        let subscribers = self.subscribers.read().await;
        if let Some(senders) = subscribers.get(receiver) {
            for sender in senders {
                let _ = sender.send(message.clone()); // Ignore disconnected receivers
            }
        }
        Ok(())
    }
    
    async fn broadcast_message(&self, message: &ModuleMessage) -> Result<()> {
        let subscribers = self.subscribers.read().await;
        for senders in subscribers.values() {
            for sender in senders {
                let _ = sender.send(message.clone()); // Ignore disconnected receivers
            }
        }
        Ok(())
    }
    
    pub async fn get_message_history(&self, limit: usize) -> Vec<ModuleMessage> {
        let history = self.message_history.read().await;
        let start = if history.len() > limit { history.len() - limit } else { 0 };
        history[start..].to_vec()
    }
}

/// Convenient message builder
pub struct MessageBuilder {
    sender: String,
    message_bus: Arc<MessageBus>,
}

impl MessageBuilder {
    pub fn new(sender: String, message_bus: Arc<MessageBus>) -> Self {
        Self { sender, message_bus }
    }
    
    pub fn create(&self, message_type: MessageType) -> ModuleMessageBuilder {
        ModuleMessageBuilder {
            sender: self.sender.clone(),
            message_bus: Arc::clone(&self.message_bus),
            message_type,
            receiver: None,
            payload: serde_json::json!({}),
            priority: MessagePriority::Normal,
        }
    }
}

pub struct ModuleMessageBuilder {
    sender: String,
    message_bus: Arc<MessageBus>,
    message_type: MessageType,
    receiver: Option<String>,
    payload: serde_json::Value,
    priority: MessagePriority,
}

impl ModuleMessageBuilder {
    pub fn to(mut self, receiver: String) -> Self {
        self.receiver = Some(receiver);
        self
    }
    
    pub fn with_payload<T: Serialize>(mut self, payload: &T) -> Result<Self> {
        self.payload = serde_json::to_value(payload)?;
        Ok(self)
    }
    
    pub fn with_priority(mut self, priority: MessagePriority) -> Self {
        self.priority = priority;
        self
    }
    
    pub async fn send(self) -> Result<()> {
        let message = ModuleMessage {
            id: uuid::Uuid::new_v4().to_string(),
            sender: self.sender,
            receiver: self.receiver,
            message_type: self.message_type,
            payload: self.payload,
            timestamp: chrono::Utc::now(),
            priority: self.priority,
        };
        
        self.message_bus.publish(message).await
    }
}
```

### 2.3 Resource Sharing and Memory Management

**Resource Manager:**
```rust
// src/orchestration/resource_manager.rs
use std::sync::Arc;
use tokio::sync::{RwLock, Semaphore};
use std::collections::HashMap;
use std::time::{Duration, Instant};

pub struct ResourceManager {
    memory_monitor: Arc<MemoryMonitor>,
    cpu_monitor: Arc<CpuMonitor>,
    file_handle_pool: Arc<FileHandlePool>,
    connection_pools: RwLock<HashMap<String, Arc<dyn ConnectionPool>>>,
    resource_limits: ResourceLimits,
    resource_usage: RwLock<ResourceUsage>,
}

#[derive(Debug, Clone)]
pub struct ResourceLimits {
    pub max_memory_bytes: u64,
    pub max_cpu_percent: u32,
    pub max_file_handles: u32,
    pub max_connections_per_pool: u32,
    pub gc_threshold_percent: u32, // Trigger GC when memory usage exceeds this
}

#[derive(Debug, Clone, Default)]
pub struct ResourceUsage {
    pub memory_bytes: u64,
    pub cpu_percent: u32,
    pub open_file_handles: u32,
    pub active_connections: HashMap<String, u32>,
    pub last_updated: Option<Instant>,
}

impl ResourceManager {
    pub fn new(limits: ResourceLimits) -> Arc<Self> {
        Arc::new(ResourceManager {
            memory_monitor: Arc::new(MemoryMonitor::new()),
            cpu_monitor: Arc::new(CpuMonitor::new()),
            file_handle_pool: Arc::new(FileHandlePool::new(limits.max_file_handles)),
            connection_pools: RwLock::new(HashMap::new()),
            resource_limits: limits,
            resource_usage: RwLock::new(ResourceUsage::default()),
        })
    }
    
    pub async fn monitor_resources(&self) -> Result<()> {
        let mut interval = tokio::time::interval(Duration::from_secs(5));
        
        loop {
            interval.tick().await;
            
            // Update resource usage
            let memory_usage = self.memory_monitor.get_current_usage().await?;
            let cpu_usage = self.cpu_monitor.get_current_usage().await?;
            let file_handles = self.file_handle_pool.active_count().await;
            
            {
                let mut usage = self.resource_usage.write().await;
                usage.memory_bytes = memory_usage;
                usage.cpu_percent = cpu_usage;
                usage.open_file_handles = file_handles;
                usage.last_updated = Some(Instant::now());
            }
            
            // Check limits and take action
            self.check_resource_limits().await?;
        }
    }
    
    async fn check_resource_limits(&self) -> Result<()> {
        let usage = self.resource_usage.read().await.clone();
        
        // Check memory limit
        if usage.memory_bytes > self.resource_limits.max_memory_bytes {
            tracing::warn!(
                current_mb = usage.memory_bytes / 1024 / 1024,
                limit_mb = self.resource_limits.max_memory_bytes / 1024 / 1024,
                "Memory usage exceeds limit, triggering cleanup"
            );
            
            self.trigger_memory_cleanup().await?;
        }
        
        // Check CPU limit
        if usage.cpu_percent > self.resource_limits.max_cpu_percent {
            tracing::warn!(
                current_percent = usage.cpu_percent,
                limit_percent = self.resource_limits.max_cpu_percent,
                "CPU usage exceeds limit, throttling operations"
            );
            
            self.trigger_cpu_throttling().await?;
        }
        
        // Check file handle limit
        if usage.open_file_handles > self.resource_limits.max_file_handles * 90 / 100 {
            tracing::warn!(
                current = usage.open_file_handles,
                limit = self.resource_limits.max_file_handles,
                "File handle usage approaching limit, cleaning up"
            );
            
            self.trigger_file_handle_cleanup().await?;
        }
        
        Ok(())
    }
    
    async fn trigger_memory_cleanup(&self) -> Result<()> {
        // Force garbage collection
        // Note: In Rust, we don't have direct GC, but we can trigger cleanup
        // of cached data, connection pools, etc.
        
        // Clean up connection pools
        let connection_pools = self.connection_pools.read().await;
        for pool in connection_pools.values() {
            pool.cleanup_idle_connections().await;
        }
        
        // Clear internal caches
        self.memory_monitor.clear_caches().await;
        
        // Notify modules to clean up
        // This would integrate with the message bus to send cleanup signals
        
        Ok(())
    }
    
    pub async fn allocate_memory(&self, size_bytes: u64) -> Result<MemoryAllocation> {
        let usage = self.resource_usage.read().await;
        
        if usage.memory_bytes + size_bytes > self.resource_limits.max_memory_bytes {
            return Err(ResourceError::MemoryLimitExceeded {
                requested: size_bytes,
                current_usage: usage.memory_bytes,
                limit: self.resource_limits.max_memory_bytes,
            });
        }
        
        // Create memory allocation tracker
        Ok(MemoryAllocation {
            size: size_bytes,
            allocated_at: Instant::now(),
            resource_manager: Arc::downgrade(&Arc::new(self.clone())),
        })
    }
    
    pub async fn acquire_file_handle(&self) -> Result<FileHandleGuard> {
        self.file_handle_pool.acquire().await
    }
    
    pub async fn get_connection_pool<T>(&self, pool_name: &str) -> Option<Arc<T>>
    where
        T: ConnectionPool + 'static,
    {
        let pools = self.connection_pools.read().await;
        pools.get(pool_name)
            .and_then(|pool| pool.clone().downcast::<T>().ok())
    }
}

pub struct MemoryAllocation {
    size: u64,
    allocated_at: Instant,
    resource_manager: std::sync::Weak<ResourceManager>,
}

impl Drop for MemoryAllocation {
    fn drop(&mut self) {
        if let Some(rm) = self.resource_manager.upgrade() {
            // Update usage counters
            tokio::spawn(async move {
                // In a real implementation, we'd update the resource usage
                tracing::trace!(
                    size = self.size,
                    duration = ?self.allocated_at.elapsed(),
                    "Memory allocation dropped"
                );
            });
        }
    }
}

#[async_trait::async_trait]
pub trait ConnectionPool: Send + Sync {
    async fn get_connection(&self) -> Result<Box<dyn Connection>>;
    async fn return_connection(&self, conn: Box<dyn Connection>);
    async fn cleanup_idle_connections(&self);
    fn active_count(&self) -> u32;
    fn idle_count(&self) -> u32;
}

pub trait Connection: Send + Sync {
    fn is_alive(&self) -> bool;
    fn last_used(&self) -> Instant;
}
```

---

## 3. Core Modules Architecture

### 3.1 Module Trait System and Interfaces

**Base Module Trait:**
```rust
// src/modules/mod.rs
use async_trait::async_trait;
use std::sync::Arc;
use serde::{Serialize, Deserialize};

#[async_trait]
pub trait Module: Send + Sync + 'static {
    fn name(&self) -> &str;
    fn version(&self) -> &str;
    fn priority(&self) -> u32;
    fn dependencies(&self) -> Vec<String>;
    
    async fn initialize(&mut self, context: ModuleContext) -> Result<()>;
    async fn start(&mut self) -> Result<()>;
    async fn stop(&mut self) -> Result<()>;
    async fn health_check(&self) -> HealthStatus;
    
    // Configuration management
    async fn reload_config(&mut self, config: serde_json::Value) -> Result<()>;
    fn get_config_schema(&self) -> serde_json::Value;
    
    // Metrics and monitoring
    async fn collect_metrics(&self) -> Result<ModuleMetrics>;
    
    // Lifecycle hooks
    async fn on_dependency_ready(&mut self, dependency: &str) -> Result<()> {
        Ok(())
    }
    
    async fn on_dependency_failed(&mut self, dependency: &str, error: &dyn std::error::Error) -> Result<()> {
        Ok(())
    }
    
    async fn on_shutdown_signal(&mut self) -> Result<()> {
        Ok(())
    }
}

#[derive(Debug, Clone)]
pub struct ModuleContext {
    pub service_container: Arc<ServiceContainer>,
    pub message_bus: Arc<MessageBus>,
    pub resource_manager: Arc<ResourceManager>,
    pub config: serde_json::Value,
    pub module_directory: std::path::PathBuf,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModuleMetrics {
    pub name: String,
    pub uptime_seconds: u64,
    pub memory_usage_bytes: u64,
    pub cpu_usage_percent: f64,
    pub processed_items: u64,
    pub error_count: u64,
    pub custom_metrics: std::collections::HashMap<String, f64>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum HealthStatus {
    Healthy,
    Degraded { reason: String },
    Unhealthy { reason: String },
    Unknown,
}
```

### 3.2 Config Module

**Configuration Management Module:**
```rust
// src/modules/config.rs
use super::{Module, ModuleContext, HealthStatus, ModuleMetrics};
use async_trait::async_trait;
use std::sync::Arc;
use tokio::sync::RwLock;
use std::collections::HashMap;

pub struct ConfigModule {
    name: String,
    config_store: Arc<RwLock<ConfigStore>>,
    watchers: Arc<RwLock<HashMap<String, ConfigWatcher>>>,
    message_bus: Option<Arc<MessageBus>>,
    health_status: Arc<RwLock<HealthStatus>>,
    start_time: std::time::Instant,
}

struct ConfigStore {
    global_config: serde_json::Value,
    module_configs: HashMap<String, serde_json::Value>,
    user_overrides: serde_json::Value,
    config_sources: Vec<ConfigSource>,
}

#[derive(Debug, Clone)]
enum ConfigSource {
    File { path: std::path::PathBuf, last_modified: std::time::SystemTime },
    Environment { prefix: String },
    CommandLine { args: Vec<String> },
    Remote { url: String, auth: Option<String> },
}

impl ConfigModule {
    pub fn new() -> Self {
        ConfigModule {
            name: "config".to_string(),
            config_store: Arc::new(RwLock::new(ConfigStore::new())),
            watchers: Arc::new(RwLock::new(HashMap::new())),
            message_bus: None,
            health_status: Arc::new(RwLock::new(HealthStatus::Unknown)),
            start_time: std::time::Instant::now(),
        }
    }
    
    pub async fn get_config(&self, module_name: &str) -> Result<serde_json::Value> {
        let store = self.config_store.read().await;
        
        // Build effective configuration for the module
        let mut effective_config = store.global_config.clone();
        
        // Apply module-specific config
        if let Some(module_config) = store.module_configs.get(module_name) {
            effective_config = Self::merge_json(effective_config, module_config.clone());
        }
        
        // Apply user overrides
        effective_config = Self::merge_json(effective_config, store.user_overrides.clone());
        
        Ok(effective_config)
    }
    
    pub async fn update_config(&self, module_name: &str, new_config: serde_json::Value) -> Result<()> {
        {
            let mut store = self.config_store.write().await;
            store.module_configs.insert(module_name.to_string(), new_config.clone());
        }
        
        // Notify other modules of config change
        if let Some(message_bus) = &self.message_bus {
            let message = MessageBuilder::new("config".to_string(), Arc::clone(message_bus))
                .create(MessageType::ConfigUpdated)
                .to(module_name.to_string())
                .with_payload(&ConfigUpdatePayload {
                    module_name: module_name.to_string(),
                    new_config,
                })?
                .with_priority(MessagePriority::High);
            
            message.send().await?;
        }
        
        Ok(())
    }
    
    pub async fn watch_config_file(&self, path: &std::path::Path) -> Result<()> {
        let mut watchers = self.watchers.write().await;
        let path_str = path.to_string_lossy().to_string();
        
        if watchers.contains_key(&path_str) {
            return Ok(()); // Already watching
        }
        
        let watcher = ConfigWatcher::new(path.to_path_buf(), Arc::clone(&self.config_store))?;
        watcher.start().await?;
        watchers.insert(path_str, watcher);
        
        Ok(())
    }
    
    pub async fn validate_config(&self, config: &serde_json::Value, schema: &serde_json::Value) -> Result<ValidationResult> {
        let validator = ConfigValidator::new();
        validator.validate(config, schema).await
    }
    
    fn merge_json(base: serde_json::Value, overlay: serde_json::Value) -> serde_json::Value {
        match (base, overlay) {
            (serde_json::Value::Object(mut base_obj), serde_json::Value::Object(overlay_obj)) => {
                for (key, value) in overlay_obj {
                    match base_obj.get(&key) {
                        Some(base_value) => {
                            base_obj.insert(key, Self::merge_json(base_value.clone(), value));
                        }
                        None => {
                            base_obj.insert(key, value);
                        }
                    }
                }
                serde_json::Value::Object(base_obj)
            }
            (_, overlay) => overlay, // Overlay completely replaces base for non-objects
        }
    }
}

#[async_trait]
impl Module for ConfigModule {
    fn name(&self) -> &str {
        &self.name
    }
    
    fn version(&self) -> &str {
        env!("CARGO_PKG_VERSION")
    }
    
    fn priority(&self) -> u32 {
        100 // Highest priority - other modules depend on config
    }
    
    fn dependencies(&self) -> Vec<String> {
        vec![] // No dependencies - this is a foundational module
    }
    
    async fn initialize(&mut self, context: ModuleContext) -> Result<()> {
        self.message_bus = Some(Arc::clone(&context.message_bus));
        
        // Initialize config store with context config
        let mut store = self.config_store.write().await;
        store.global_config = context.config.clone();
        
        *self.health_status.write().await = HealthStatus::Healthy;
        
        tracing::info!("Config module initialized successfully");
        Ok(())
    }
    
    async fn start(&mut self) -> Result<()> {
        // Start watching configuration files
        let store = self.config_store.read().await;
        for source in &store.config_sources {
            match source {
                ConfigSource::File { path, .. } => {
                    self.watch_config_file(path).await?;
                }
                _ => {} // Handle other sources as needed
            }
        }
        
        tracing::info!("Config module started successfully");
        Ok(())
    }
    
    async fn stop(&mut self) -> Result<()> {
        // Stop all config watchers
        let mut watchers = self.watchers.write().await;
        for (_, watcher) in watchers.drain() {
            watcher.stop().await?;
        }
        
        *self.health_status.write().await = HealthStatus::Unknown;
        
        tracing::info!("Config module stopped successfully");
        Ok(())
    }
    
    async fn health_check(&self) -> HealthStatus {
        self.health_status.read().await.clone()
    }
    
    async fn reload_config(&mut self, config: serde_json::Value) -> Result<()> {
        let mut store = self.config_store.write().await;
        store.global_config = config;
        
        // Notify all modules of global config change
        if let Some(message_bus) = &self.message_bus {
            let message = MessageBuilder::new("config".to_string(), Arc::clone(message_bus))
                .create(MessageType::ConfigUpdated)
                .with_payload(&GlobalConfigUpdatePayload {
                    timestamp: chrono::Utc::now(),
                })?
                .with_priority(MessagePriority::Critical);
            
            message.send().await?;
        }
        
        Ok(())
    }
    
    fn get_config_schema(&self) -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "properties": {
                "global": {
                    "type": "object",
                    "properties": {
                        "log_level": { "type": "string", "enum": ["trace", "debug", "info", "warn", "error"] },
                        "max_memory_mb": { "type": "number", "minimum": 64, "maximum": 8192 },
                        "worker_threads": { "type": "number", "minimum": 1, "maximum": 32 }
                    }
                },
                "modules": {
                    "type": "object",
                    "additionalProperties": {
                        "type": "object",
                        "properties": {
                            "enabled": { "type": "boolean" },
                            "priority": { "type": "number" },
                            "config": { "type": "object" }
                        }
                    }
                }
            },
            "required": ["global", "modules"]
        })
    }
    
    async fn collect_metrics(&self) -> Result<ModuleMetrics> {
        let store = self.config_store.read().await;
        let watchers = self.watchers.read().await;
        
        let mut custom_metrics = std::collections::HashMap::new();
        custom_metrics.insert("config_sources".to_string(), store.config_sources.len() as f64);
        custom_metrics.insert("active_watchers".to_string(), watchers.len() as f64);
        custom_metrics.insert("module_configs".to_string(), store.module_configs.len() as f64);
        
        Ok(ModuleMetrics {
            name: self.name.clone(),
            uptime_seconds: self.start_time.elapsed().as_secs(),
            memory_usage_bytes: 0, // Would be calculated by resource manager
            cpu_usage_percent: 0.0, // Would be calculated by resource manager
            processed_items: 0, // Config updates processed
            error_count: 0, // Config errors encountered
            custom_metrics,
        })
    }
}

#[derive(Serialize, Deserialize)]
struct ConfigUpdatePayload {
    module_name: String,
    new_config: serde_json::Value,
}

#[derive(Serialize, Deserialize)]
struct GlobalConfigUpdatePayload {
    timestamp: chrono::DateTime<chrono::Utc>,
}
```

### 3.3 CLI Module

**Command Line Interface Module:**
```rust
// src/modules/cli.rs
use super::{Module, ModuleContext, HealthStatus, ModuleMetrics};
use async_trait::async_trait;
use clap::{Parser, Command, ArgMatches};
use std::sync::Arc;
use tokio::sync::RwLock;

pub struct CliModule {
    name: String,
    command_handlers: Arc<RwLock<std::collections::HashMap<String, Box<dyn CommandHandler>>>>,
    message_bus: Option<Arc<MessageBus>>,
    health_status: Arc<RwLock<HealthStatus>>,
    start_time: std::time::Instant,
    processed_commands: Arc<std::sync::atomic::AtomicU64>,
}

#[async_trait]
pub trait CommandHandler: Send + Sync {
    async fn handle(&self, args: ArgMatches, context: &CommandContext) -> Result<CommandResult>;
    fn command_definition(&self) -> Command;
    fn help_text(&self) -> &str;
}

#[derive(Debug)]
pub struct CommandContext {
    pub service_container: Arc<ServiceContainer>,
    pub message_bus: Arc<MessageBus>,
    pub output_format: OutputFormat,
    pub verbosity: u8,
}

#[derive(Debug, Clone)]
pub enum OutputFormat {
    Human,
    Json,
    Yaml,
    Table,
}

#[derive(Debug, Clone)]
pub enum CommandResult {
    Success { message: String, data: Option<serde_json::Value> },
    Error { message: String, code: i32 },
    Help { text: String },
}

impl CliModule {
    pub fn new() -> Self {
        CliModule {
            name: "cli".to_string(),
            command_handlers: Arc::new(RwLock::new(std::collections::HashMap::new())),
            message_bus: None,
            health_status: Arc::new(RwLock::new(HealthStatus::Unknown)),
            start_time: std::time::Instant::now(),
            processed_commands: Arc::new(std::sync::atomic::AtomicU64::new(0)),
        }
    }
    
    pub async fn register_command_handler(&self, name: String, handler: Box<dyn CommandHandler>) {
        let mut handlers = self.command_handlers.write().await;
        handlers.insert(name, handler);
    }
    
    pub async fn execute_command(&self, command_line: &str) -> Result<CommandResult> {
        self.processed_commands.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        
        // Parse command line
        let args = shell_words::split(command_line)
            .map_err(|e| CliError::InvalidCommandLine { source: e })?;
            
        if args.is_empty() {
            return Ok(CommandResult::Error {
                message: "Empty command".to_string(),
                code: 1,
            });
        }
        
        let command_name = &args[0];
        let handlers = self.command_handlers.read().await;
        
        if let Some(handler) = handlers.get(command_name) {
            // Build command definition
            let cmd = handler.command_definition();
            
            // Parse arguments
            let matches = cmd.try_get_matches_from(&args)
                .map_err(|e| CliError::ArgumentParsingFailed {
                    command: command_name.clone(),
                    source: Box::new(e),
                })?;
            
            // Create context
            let context = CommandContext {
                service_container: Arc::clone(&self.service_container.as_ref().unwrap()),
                message_bus: Arc::clone(&self.message_bus.as_ref().unwrap()),
                output_format: self.determine_output_format(&matches),
                verbosity: self.determine_verbosity(&matches),
            };
            
            // Execute command
            handler.handle(matches, &context).await
        } else {
            Ok(CommandResult::Error {
                message: format!("Unknown command: {}", command_name),
                code: 2,
            })
        }
    }
    
    pub async fn get_available_commands(&self) -> Vec<String> {
        let handlers = self.command_handlers.read().await;
        handlers.keys().cloned().collect()
    }
    
    fn determine_output_format(&self, matches: &ArgMatches) -> OutputFormat {
        match matches.get_one::<String>("format").map(|s| s.as_str()) {
            Some("json") => OutputFormat::Json,
            Some("yaml") => OutputFormat::Yaml,
            Some("table") => OutputFormat::Table,
            _ => OutputFormat::Human,
        }
    }
    
    fn determine_verbosity(&self, matches: &ArgMatches) -> u8 {
        matches.get_count("verbose") as u8
    }
}

#[async_trait]
impl Module for CliModule {
    fn name(&self) -> &str {
        &self.name
    }
    
    fn version(&self) -> &str {
        env!("CARGO_PKG_VERSION")
    }
    
    fn priority(&self) -> u32 {
        90 // High priority, but after config
    }
    
    fn dependencies(&self) -> Vec<String> {
        vec!["config".to_string()]
    }
    
    async fn initialize(&mut self, context: ModuleContext) -> Result<()> {
        self.message_bus = Some(Arc::clone(&context.message_bus));
        
        // Register built-in command handlers
        self.register_builtin_handlers().await;
        
        *self.health_status.write().await = HealthStatus::Healthy;
        
        tracing::info!("CLI module initialized successfully");
        Ok(())
    }
    
    async fn start(&mut self) -> Result<()> {
        tracing::info!("CLI module started successfully");
        Ok(())
    }
    
    async fn stop(&mut self) -> Result<()> {
        *self.health_status.write().await = HealthStatus::Unknown;
        tracing::info!("CLI module stopped successfully");
        Ok(())
    }
    
    async fn health_check(&self) -> HealthStatus {
        self.health_status.read().await.clone()
    }
    
    async fn collect_metrics(&self) -> Result<ModuleMetrics> {
        let handlers = self.command_handlers.read().await;
        let processed = self.processed_commands.load(std::sync::atomic::Ordering::Relaxed);
        
        let mut custom_metrics = std::collections::HashMap::new();
        custom_metrics.insert("registered_commands".to_string(), handlers.len() as f64);
        custom_metrics.insert("commands_processed".to_string(), processed as f64);
        
        Ok(ModuleMetrics {
            name: self.name.clone(),
            uptime_seconds: self.start_time.elapsed().as_secs(),
            memory_usage_bytes: 0,
            cpu_usage_percent: 0.0,
            processed_items: processed,
            error_count: 0,
            custom_metrics,
        })
    }
}

impl CliModule {
    async fn register_builtin_handlers(&self) {
        // Status command
        self.register_command_handler(
            "status".to_string(),
            Box::new(StatusCommandHandler::new())
        ).await;
        
        // Config command
        self.register_command_handler(
            "config".to_string(),
            Box::new(ConfigCommandHandler::new())
        ).await;
        
        // Stop command
        self.register_command_handler(
            "stop".to_string(),
            Box::new(StopCommandHandler::new())
        ).await;
        
        // Health command
        self.register_command_handler(
            "health".to_string(),
            Box::new(HealthCommandHandler::new())
        ).await;
    }
}

// Example command handler implementation
struct StatusCommandHandler;

impl StatusCommandHandler {
    fn new() -> Self {
        StatusCommandHandler
    }
}

#[async_trait]
impl CommandHandler for StatusCommandHandler {
    async fn handle(&self, args: ArgMatches, context: &CommandContext) -> Result<CommandResult> {
        let detailed = args.get_flag("detailed");
        
        // Collect status information from various modules
        let status_data = serde_json::json!({
            "status": "running",
            "uptime": "5 minutes",
            "modules": {
                "config": "healthy",
                "cli": "healthy",
                "streaming": "healthy"
            }
        });
        
        match context.output_format {
            OutputFormat::Json => Ok(CommandResult::Success {
                message: "Status retrieved successfully".to_string(),
                data: Some(status_data),
            }),
            OutputFormat::Human => Ok(CommandResult::Success {
                message: "Gibraltar-Rails is running normally\n\nModules:\n  ✓ Config: Healthy\n  ✓ CLI: Healthy\n  ✓ Streaming: Healthy".to_string(),
                data: Some(status_data),
            }),
            _ => Ok(CommandResult::Success {
                message: "Status retrieved".to_string(),
                data: Some(status_data),
            }),
        }
    }
    
    fn command_definition(&self) -> Command {
        Command::new("status")
            .about("Show Gibraltar-Rails system status")
            .arg(clap::Arg::new("detailed")
                .long("detailed")
                .short('d')
                .action(clap::ArgAction::SetTrue)
                .help("Show detailed status information"))
            .arg(clap::Arg::new("format")
                .long("format")
                .short('f')
                .value_parser(["human", "json", "yaml", "table"])
                .default_value("human")
                .help("Output format"))
    }
    
    fn help_text(&self) -> &str {
        "Display the current status of Gibraltar-Rails and its modules"
    }
}
```

### 3.4 Streaming Module

**Real-time JSONL Processing Module:**
```rust
// src/modules/streaming.rs
use super::{Module, ModuleContext, HealthStatus, ModuleMetrics};
use async_trait::async_trait;
use std::sync::Arc;
use tokio::sync::{RwLock, mpsc};
use std::collections::HashMap;
use notify::{Watcher, RecommendedWatcher, EventKind};
use std::path::PathBuf;

pub struct StreamingModule {
    name: String,
    session_monitors: Arc<RwLock<HashMap<String, SessionMonitor>>>,
    file_watcher: Option<RecommendedWatcher>,
    message_bus: Option<Arc<MessageBus>>,
    health_status: Arc<RwLock<HealthStatus>>,
    start_time: std::time::Instant,
    processed_messages: Arc<std::sync::atomic::AtomicU64>,
    error_count: Arc<std::sync::atomic::AtomicU64>,
}

struct SessionMonitor {
    session_id: String,
    project_path: PathBuf,
    jsonl_file: PathBuf,
    message_tracker: MessageTracker,
    last_position: u64,
    is_active: bool,
}

struct MessageTracker {
    active_messages: HashMap<String, AssistantMessage>,
    sequence_counter: usize,
    message_history: std::collections::VecDeque<ProcessedMessage>,
    pattern_counters: HashMap<String, MessagePatternCounter>,
}

#[derive(Debug, Clone)]
struct ProcessedMessage {
    id: String,
    sequence: usize,
    content: String,
    timestamp: chrono::DateTime<chrono::Utc>,
    patterns_detected: Vec<String>,
}

impl StreamingModule {
    pub fn new() -> Self {
        StreamingModule {
            name: "streaming".to_string(),
            session_monitors: Arc::new(RwLock::new(HashMap::new())),
            file_watcher: None,
            message_bus: None,
            health_status: Arc::new(RwLock::new(HealthStatus::Unknown)),
            start_time: std::time::Instant::now(),
            processed_messages: Arc::new(std::sync::atomic::AtomicU64::new(0)),
            error_count: Arc::new(std::sync::atomic::AtomicU64::new(0)),
        }
    }
    
    pub async fn start_session_monitoring(&self, session_id: String, project_path: PathBuf) -> Result<()> {
        let jsonl_file = self.find_session_file(&project_path, &session_id).await?;
        
        let monitor = SessionMonitor {
            session_id: session_id.clone(),
            project_path: project_path.clone(),
            jsonl_file: jsonl_file.clone(),
            message_tracker: MessageTracker::new(),
            last_position: 0,
            is_active: true,
        };
        
        let mut monitors = self.session_monitors.write().await;
        monitors.insert(session_id.clone(), monitor);
        
        // Start watching the JSONL file
        self.watch_file(&jsonl_file).await?;
        
        // Notify other modules
        if let Some(message_bus) = &self.message_bus {
            let message = MessageBuilder::new("streaming".to_string(), Arc::clone(message_bus))
                .create(MessageType::Custom("session_monitoring_started".to_string()))
                .with_payload(&SessionMonitoringPayload {
                    session_id: session_id.clone(),
                    project_path: project_path.clone(),
                })?;
                
            message.send().await?;
        }
        
        tracing::info!(
            session_id = %session_id,
            project_path = %project_path.display(),
            jsonl_file = %jsonl_file.display(),
            "Started session monitoring"
        );
        
        Ok(())
    }
    
    pub async fn stop_session_monitoring(&self, session_id: &str) -> Result<()> {
        let mut monitors = self.session_monitors.write().await;
        
        if let Some(mut monitor) = monitors.remove(session_id) {
            monitor.is_active = false;
            
            tracing::info!(
                session_id = %session_id,
                "Stopped session monitoring"
            );
        }
        
        Ok(())
    }
    
    async fn process_jsonl_update(&self, file_path: &PathBuf) -> Result<()> {
        // Find which session this file belongs to
        let session_id = self.find_session_for_file(file_path).await?;
        
        let mut monitors = self.session_monitors.write().await;
        if let Some(monitor) = monitors.get_mut(&session_id) {
            self.process_file_changes(monitor).await?;
        }
        
        Ok(())
    }
    
    async fn process_file_changes(&self, monitor: &mut SessionMonitor) -> Result<()> {
        let file = tokio::fs::File::open(&monitor.jsonl_file).await?;
        let file_size = file.metadata().await?.len();
        
        if file_size <= monitor.last_position {
            return Ok((); // No new data
        }
        
        // Read new content from last position
        let mut file = file;
        file.seek(std::io::SeekFrom::Start(monitor.last_position)).await?;
        
        let mut buffer = Vec::new();
        file.read_to_end(&mut buffer).await?;
        
        // Process new lines
        let content = String::from_utf8_lossy(&buffer);
        for line in content.lines() {
            if !line.trim().is_empty() {
                match self.process_jsonl_line(line, &mut monitor.message_tracker).await {
                    Ok(Some(processed_message)) => {
                        self.processed_messages.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                        
                        // Send message to detection module
                        if let Some(message_bus) = &self.message_bus {
                            let message = MessageBuilder::new("streaming".to_string(), Arc::clone(message_bus))
                                .create(MessageType::Custom("message_processed".to_string()))
                                .to("detection".to_string())
                                .with_payload(&processed_message)?;
                                
                            message.send().await?;
                        }
                    }
                    Err(e) => {
                        self.error_count.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                        tracing::warn!(
                            error = %e,
                            session_id = %monitor.session_id,
                            "Error processing JSONL line"
                        );
                    }
                    _ => {} // No complete message yet
                }
            }
        }
        
        monitor.last_position = file_size;
        Ok(())
    }
    
    async fn process_jsonl_line(&self, line: &str, tracker: &mut MessageTracker) -> Result<Option<ProcessedMessage>> {
        // Parse JSON line
        let entry: serde_json::Value = serde_json::from_str(line)?;
        
        // Extract message information
        let message_id = entry.get("message")
            .and_then(|m| m.get("id"))
            .and_then(|id| id.as_str())
            .ok_or_else(|| StreamingError::InvalidMessageFormat)?;
            
        let content = entry.get("message")
            .and_then(|m| m.get("content"))
            .and_then(|c| c.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|item| item.get("text"))
                    .filter_map(|text| text.as_str())
                    .collect::<Vec<_>>()
                    .join("")
            })
            .unwrap_or_default();
        
        let role = entry.get("message")
            .and_then(|m| m.get("role"))
            .and_then(|r| r.as_str())
            .unwrap_or("unknown");
        
        // Only process assistant messages
        if role != "assistant" {
            return Ok(None);
        }
        
        // Update or create message in tracker
        let message = tracker.active_messages
            .entry(message_id.to_string())
            .or_insert_with(|| AssistantMessage {
                id: message_id.to_string(),
                accumulated_text: String::new(),
                sequence_number: {
                    tracker.sequence_counter += 1;
                    tracker.sequence_counter
                },
                last_updated: chrono::Utc::now(),
            });
        
        message.accumulated_text = content.clone();
        message.last_updated = chrono::Utc::now();
        
        // Check if this is a complete message (has stop_reason)
        let is_complete = entry.get("message")
            .and_then(|m| m.get("stop_reason"))
            .is_some();
        
        if is_complete {
            // Remove from active messages and create processed message
            let complete_message = tracker.active_messages.remove(message_id).unwrap();
            
            let processed = ProcessedMessage {
                id: complete_message.id,
                sequence: complete_message.sequence_number,
                content: complete_message.accumulated_text,
                timestamp: complete_message.last_updated,
                patterns_detected: Vec::new(), // Will be filled by detection module
            };
            
            // Add to history
            tracker.message_history.push_back(processed.clone());
            
            // Keep history bounded
            if tracker.message_history.len() > 100 {
                tracker.message_history.pop_front();
            }
            
            Ok(Some(processed))
        } else {
            Ok(None) // Message still streaming
        }
    }
}

#[async_trait]
impl Module for StreamingModule {
    fn name(&self) -> &str {
        &self.name
    }
    
    fn version(&self) -> &str {
        env!("CARGO_PKG_VERSION")
    }
    
    fn priority(&self) -> u32 {
        80 // High priority for real-time processing
    }
    
    fn dependencies(&self) -> Vec<String> {
        vec!["config".to_string()]
    }
    
    async fn initialize(&mut self, context: ModuleContext) -> Result<()> {
        self.message_bus = Some(Arc::clone(&context.message_bus));
        
        // Initialize file watcher
        let (tx, mut rx) = mpsc::channel(1000);
        
        let watcher = notify::recommended_watcher(move |res| {
            match res {
                Ok(event) => {
                    if let Err(e) = tx.try_send(event) {
                        tracing::warn!("File watcher channel full: {}", e);
                    }
                }
                Err(e) => tracing::error!("File watch error: {}", e),
            }
        })?;
        
        self.file_watcher = Some(watcher);
        
        // Start event processing task
        let session_monitors = Arc::clone(&self.session_monitors);
        let streaming_module = /* reference to self for processing */;
        
        tokio::spawn(async move {
            while let Some(event) = rx.recv().await {
                if let EventKind::Modify(_) = event.kind {
                    for path in event.paths {
                        if path.extension().map_or(false, |ext| ext == "jsonl") {
                            if let Err(e) = streaming_module.process_jsonl_update(&path).await {
                                tracing::error!(
                                    path = %path.display(),
                                    error = %e,
                                    "Error processing JSONL update"
                                );
                            }
                        }
                    }
                }
            }
        });
        
        *self.health_status.write().await = HealthStatus::Healthy;
        
        tracing::info!("Streaming module initialized successfully");
        Ok(())
    }
    
    async fn start(&mut self) -> Result<()> {
        tracing::info!("Streaming module started successfully");
        Ok(())
    }
    
    async fn stop(&mut self) -> Result<()> {
        // Stop all session monitoring
        let mut monitors = self.session_monitors.write().await;
        for (_, monitor) in monitors.iter_mut() {
            monitor.is_active = false;
        }
        
        *self.health_status.write().await = HealthStatus::Unknown;
        
        tracing::info!("Streaming module stopped successfully");
        Ok(())
    }
    
    async fn health_check(&self) -> HealthStatus {
        let monitors = self.session_monitors.read().await;
        let active_count = monitors.values().filter(|m| m.is_active).count();
        let error_count = self.error_count.load(std::sync::atomic::Ordering::Relaxed);
        
        if error_count > 10 {
            HealthStatus::Degraded {
                reason: format!("High error count: {}", error_count),
            }
        } else if active_count == 0 {
            HealthStatus::Healthy // No active sessions is normal
        } else {
            HealthStatus::Healthy
        }
    }
    
    async fn collect_metrics(&self) -> Result<ModuleMetrics> {
        let monitors = self.session_monitors.read().await;
        let processed = self.processed_messages.load(std::sync::atomic::Ordering::Relaxed);
        let errors = self.error_count.load(std::sync::atomic::Ordering::Relaxed);
        
        let mut custom_metrics = std::collections::HashMap::new();
        custom_metrics.insert("active_sessions".to_string(), monitors.len() as f64);
        custom_metrics.insert("messages_processed".to_string(), processed as f64);
        custom_metrics.insert("processing_errors".to_string(), errors as f64);
        
        Ok(ModuleMetrics {
            name: self.name.clone(),
            uptime_seconds: self.start_time.elapsed().as_secs(),
            memory_usage_bytes: 0, // Would be calculated by resource manager
            cpu_usage_percent: 0.0,
            processed_items: processed,
            error_count: errors,
            custom_metrics,
        })
    }
}

#[derive(serde::Serialize, serde::Deserialize)]
struct SessionMonitoringPayload {
    session_id: String,
    project_path: PathBuf,
}
```

---

## 4. Service Layer Design

### 4.1 Service Abstractions and Trait-Based Interfaces

**Core Service Traits:**
```rust
// src/services/mod.rs
use async_trait::async_trait;
use std::sync::Arc;
use std::time::{Duration, Instant};

#[async_trait]
pub trait Service: Send + Sync + 'static {
    fn name(&self) -> &str;
    fn service_type(&self) -> ServiceType;
    
    async fn start(&self) -> Result<()>;
    async fn stop(&self) -> Result<()>;
    async fn restart(&self) -> Result<()> {
        self.stop().await?;
        tokio::time::sleep(Duration::from_millis(100)).await;
        self.start().await
    }
    
    async fn health_check(&self) -> ServiceHealth;
    async fn collect_metrics(&self) -> ServiceMetrics;
    
    // Lifecycle events
    async fn on_dependency_available(&self, dependency: &str) -> Result<()> {
        Ok(())
    }
    
    async fn on_dependency_unavailable(&self, dependency: &str) -> Result<()> {
        Ok(())
    }
    
    async fn on_configuration_changed(&self, config: &serde_json::Value) -> Result<()> {
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum ServiceType {
    Core,        // Essential services
    Processing,  // Data processing services
    IO,         // Input/output services
    Monitoring, // Health and metrics services
    Utility,    // Helper services
}

#[derive(Debug, Clone)]
pub struct ServiceHealth {
    pub status: HealthStatus,
    pub last_check: Instant,
    pub uptime: Duration,
    pub error_count: u64,
    pub last_error: Option<String>,
    pub dependencies_healthy: bool,
}

#[derive(Debug, Clone)]
pub struct ServiceMetrics {
    pub name: String,
    pub service_type: ServiceType,
    pub memory_usage_bytes: u64,
    pub cpu_usage_percent: f64,
    pub requests_processed: u64,
    pub errors_count: u64,
    pub average_response_time_ms: f64,
    pub custom_metrics: std::collections::HashMap<String, f64>,
    pub timestamp: Instant,
}

#[derive(Debug, Clone, PartialEq)]
pub enum HealthStatus {
    Starting,
    Healthy,
    Degraded { reason: String, severity: u8 },
    Unhealthy { reason: String },
    Stopping,
    Stopped,
    Failed { error: String },
}
```

### 4.2 Async Service Management with Tokio Runtime

**Service Manager:**
```rust
// src/services/service_manager.rs
use super::{Service, ServiceHealth, ServiceType, HealthStatus};
use std::sync::Arc;
use tokio::sync::{RwLock, mpsc, oneshot};
use std::collections::HashMap;
use std::time::{Duration, Instant};

pub struct ServiceManager {
    services: Arc<RwLock<HashMap<String, ServiceContainer>>>,
    dependency_graph: Arc<RwLock<DependencyGraph>>,
    health_monitor: Arc<HealthMonitor>,
    metrics_collector: Arc<MetricsCollector>,
    shutdown_coordinator: Arc<ShutdownCoordinator>,
}

struct ServiceContainer {
    service: Arc<dyn Service>,
    runtime_info: ServiceRuntimeInfo,
    dependencies: Vec<String>,
    dependents: Vec<String>,
    supervisor: Option<ServiceSupervisor>,
}

#[derive(Debug, Clone)]
struct ServiceRuntimeInfo {
    start_time: Option<Instant>,
    restart_count: u32,
    last_health_check: Option<Instant>,
    last_metrics_collection: Option<Instant>,
    configuration_version: u64,
}

impl ServiceManager {
    pub fn new(runtime_config: &RuntimeConfig) -> Arc<Self> {
        Arc::new(ServiceManager {
            services: Arc::new(RwLock::new(HashMap::new())),
            dependency_graph: Arc::new(RwLock::new(DependencyGraph::new())),
            health_monitor: Arc::new(HealthMonitor::new(runtime_config.health_check_interval)),
            metrics_collector: Arc::new(MetricsCollector::new(runtime_config.metrics_interval)),
            shutdown_coordinator: Arc::new(ShutdownCoordinator::new()),
        })
    }
    
    pub async fn register_service(
        &self,
        name: String,
        service: Arc<dyn Service>,
        dependencies: Vec<String>,
    ) -> Result<()> {
        let mut services = self.services.write().await;
        
        // Validate dependencies exist
        for dep in &dependencies {
            if !services.contains_key(dep) {
                return Err(ServiceError::DependencyNotFound {
                    service: name.clone(),
                    dependency: dep.clone(),
                });
            }
        }
        
        // Create service container
        let container = ServiceContainer {
            service: Arc::clone(&service),
            runtime_info: ServiceRuntimeInfo {
                start_time: None,
                restart_count: 0,
                last_health_check: None,
                last_metrics_collection: None,
                configuration_version: 0,
            },
            dependencies: dependencies.clone(),
            dependents: Vec::new(),
            supervisor: Some(ServiceSupervisor::new(Arc::clone(&service))),
        };
        
        services.insert(name.clone(), container);
        
        // Update dependency graph
        {
            let mut graph = self.dependency_graph.write().await;
            graph.add_service(name.clone(), dependencies)?;
        }
        
        // Update dependents for dependencies
        for dep_name in &dependencies {
            if let Some(dep_container) = services.get_mut(dep_name) {
                dep_container.dependents.push(name.clone());
            }
        }
        
        tracing::info!(
            service = %name,
            dependencies = ?dependencies,
            "Service registered successfully"
        );
        
        Ok(())
    }
    
    pub async fn start_service(&self, name: &str) -> Result<()> {
        let _timer = tracing::info_span!("start_service", service = %name).entered();
        
        let service_container = {
            let services = self.services.read().await;
            services.get(name).cloned()
                .ok_or_else(|| ServiceError::ServiceNotFound { name: name.to_string() })?
        };
        
        // Check dependencies are started
        self.ensure_dependencies_started(&service_container.dependencies).await?;
        
        // Start the service
        let start_time = Instant::now();
        service_container.service.start().await
            .map_err(|e| ServiceError::ServiceStartFailed {
                service: name.to_string(),
                source: Box::new(e),
            })?;
        
        // Update runtime info
        {
            let mut services = self.services.write().await;
            if let Some(container) = services.get_mut(name) {
                container.runtime_info.start_time = Some(start_time);
            }
        }
        
        // Register with health monitor
        self.health_monitor.register_service(name.to_string(), Arc::clone(&service_container.service)).await;
        
        // Register with metrics collector
        self.metrics_collector.register_service(name.to_string(), Arc::clone(&service_container.service)).await;
        
        // Notify dependents
        self.notify_dependents_service_available(name).await?;
        
        tracing::info!(
            service = %name,
            start_duration = ?start_time.elapsed(),
            "Service started successfully"
        );
        
        Ok(())
    }
    
    pub async fn stop_service(&self, name: &str, graceful: bool) -> Result<()> {
        let _timer = tracing::info_span!("stop_service", service = %name, graceful = graceful).entered();
        
        let service_container = {
            let services = self.services.read().await;
            services.get(name).cloned()
                .ok_or_else(|| ServiceError::ServiceNotFound { name: name.to_string() })?
        };
        
        // Notify dependents first
        self.notify_dependents_service_unavailable(name).await?;
        
        // Stop the service
        let stop_result = if graceful {
            // Graceful stop with timeout
            tokio::time::timeout(
                Duration::from_secs(30),
                service_container.service.stop()
            ).await
                .map_err(|_| ServiceError::ServiceStopTimeout {
                    service: name.to_string(),
                    timeout_secs: 30,
                })?
        } else {
            service_container.service.stop().await
        };
        
        stop_result.map_err(|e| ServiceError::ServiceStopFailed {
            service: name.to_string(),
            source: Box::new(e),
        })?;
        
        // Unregister from monitors
        self.health_monitor.unregister_service(name).await;
        self.metrics_collector.unregister_service(name).await;
        
        // Update runtime info
        {
            let mut services = self.services.write().await;
            if let Some(container) = services.get_mut(name) {
                container.runtime_info.start_time = None;
            }
        }
        
        tracing::info!(service = %name, "Service stopped successfully");
        Ok(())
    }
    
    pub async fn restart_service(&self, name: &str) -> Result<()> {
        let _timer = tracing::info_span!("restart_service", service = %name).entered();
        
        // Increment restart count
        {
            let mut services = self.services.write().await;
            if let Some(container) = services.get_mut(name) {
                container.runtime_info.restart_count += 1;
            }
        }
        
        // Perform restart
        self.stop_service(name, true).await?;
        tokio::time::sleep(Duration::from_millis(100)).await;
        self.start_service(name).await?;
        
        tracing::info!(service = %name, "Service restarted successfully");
        Ok(())
    }
    
    pub async fn start_all_services(&self) -> Result<()> {
        let startup_order = {
            let graph = self.dependency_graph.read().await;
            graph.topological_sort()?
        };
        
        tracing::info!(
            order = ?startup_order,
            "Starting all services in dependency order"
        );
        
        for service_name in startup_order {
            if let Err(e) = self.start_service(&service_name).await {
                tracing::error!(
                    service = %service_name,
                    error = %e,
                    "Failed to start service"
                );
                
                // Decide whether to continue or abort based on service type
                let service_type = {
                    let services = self.services.read().await;
                    services.get(&service_name)
                        .map(|c| c.service.service_type())
                        .unwrap_or(ServiceType::Utility)
                };
                
                match service_type {
                    ServiceType::Core => {
                        return Err(ServiceError::CriticalServiceStartFailed {
                            service: service_name,
                            source: Box::new(e),
                        });
                    }
                    _ => {
                        tracing::warn!(
                            service = %service_name,
                            "Non-critical service failed to start, continuing"
                        );
                    }
                }
            }
        }
        
        Ok(())
    }
    
    pub async fn shutdown_all_services(&self) -> Result<()> {
        let shutdown_order = {
            let graph = self.dependency_graph.read().await;
            let mut order = graph.topological_sort()?;
            order.reverse(); // Shutdown in reverse order
            order
        };
        
        tracing::info!(
            order = ?shutdown_order,
            "Shutting down all services in reverse dependency order"
        );
        
        for service_name in shutdown_order {
            if let Err(e) = self.stop_service(&service_name, true).await {
                tracing::error!(
                    service = %service_name,
                    error = %e,
                    "Error during service shutdown"
                );
                // Continue with other services
            }
        }
        
        Ok(())
    }
    
    async fn ensure_dependencies_started(&self, dependencies: &[String]) -> Result<()> {
        for dep_name in dependencies {
            let is_healthy = {
                let services = self.services.read().await;
                services.get(dep_name)
                    .map(|c| c.runtime_info.start_time.is_some())
                    .unwrap_or(false)
            };
            
            if !is_healthy {
                return Err(ServiceError::DependencyNotReady {
                    dependency: dep_name.clone(),
                });
            }
        }
        Ok(())
    }
    
    async fn notify_dependents_service_available(&self, service_name: &str) -> Result<()> {
        let dependents = {
            let services = self.services.read().await;
            services.get(service_name)
                .map(|c| c.dependents.clone())
                .unwrap_or_default()
        };
        
        for dependent_name in dependents {
            if let Some(container) = {
                let services = self.services.read().await;
                services.get(&dependent_name).cloned()
            } {
                if let Err(e) = container.service.on_dependency_available(service_name).await {
                    tracing::warn!(
                        service = %dependent_name,
                        dependency = %service_name,
                        error = %e,
                        "Error notifying service of dependency availability"
                    );
                }
            }
        }
        
        Ok(())
    }
    
    async fn notify_dependents_service_unavailable(&self, service_name: &str) -> Result<()> {
        let dependents = {
            let services = self.services.read().await;
            services.get(service_name)
                .map(|c| c.dependents.clone())
                .unwrap_or_default()
        };
        
        for dependent_name in dependents {
            if let Some(container) = {
                let services = self.services.read().await;
                services.get(&dependent_name).cloned()
            } {
                if let Err(e) = container.service.on_dependency_unavailable(service_name).await {
                    tracing::warn!(
                        service = %dependent_name,
                        dependency = %service_name,
                        error = %e,
                        "Error notifying service of dependency unavailability"
                    );
                }
            }
        }
        
        Ok(())
    }
    
    pub async fn get_service_health(&self, name: &str) -> Option<ServiceHealth> {
        self.health_monitor.get_service_health(name).await
    }
    
    pub async fn get_all_services_health(&self) -> HashMap<String, ServiceHealth> {
        self.health_monitor.get_all_services_health().await
    }
    
    pub async fn get_service_metrics(&self, name: &str) -> Option<ServiceMetrics> {
        self.metrics_collector.get_service_metrics(name).await
    }
}
```

### 4.3 Health Check Endpoints and Service Monitoring

**Health Monitor:**
```rust
// src/services/health_monitor.rs
use super::{Service, ServiceHealth, HealthStatus};
use std::sync::Arc;
use tokio::sync::{RwLock, mpsc};
use std::collections::HashMap;
use std::time::{Duration, Instant};

pub struct HealthMonitor {
    monitored_services: Arc<RwLock<HashMap<String, MonitoredService>>>,
    check_interval: Duration,
    alert_thresholds: HealthThresholds,
    health_history: Arc<RwLock<HashMap<String, Vec<HealthCheckResult>>>>,
}

struct MonitoredService {
    service: Arc<dyn Service>,
    last_check: Option<Instant>,
    last_health: Option<ServiceHealth>,
    consecutive_failures: u32,
    check_timeout: Duration,
}

#[derive(Debug, Clone)]
struct HealthThresholds {
    degraded_failure_count: u32,
    unhealthy_failure_count: u32,
    check_timeout: Duration,
    history_size: usize,
}

#[derive(Debug, Clone)]
struct HealthCheckResult {
    timestamp: Instant,
    status: HealthStatus,
    duration_ms: u64,
    error: Option<String>,
}

impl HealthMonitor {
    pub fn new(check_interval: Duration) -> Self {
        HealthMonitor {
            monitored_services: Arc::new(RwLock::new(HashMap::new())),
            check_interval,
            alert_thresholds: HealthThresholds {
                degraded_failure_count: 2,
                unhealthy_failure_count: 5,
                check_timeout: Duration::from_secs(5),
                history_size: 100,
            },
            health_history: Arc::new(RwLock::new(HashMap::new())),
        }
    }
    
    pub async fn register_service(&self, name: String, service: Arc<dyn Service>) {
        let monitored = MonitoredService {
            service,
            last_check: None,
            last_health: None,
            consecutive_failures: 0,
            check_timeout: self.alert_thresholds.check_timeout,
        };
        
        let mut services = self.monitored_services.write().await;
        services.insert(name.clone(), monitored);
        
        // Initialize health history
        let mut history = self.health_history.write().await;
        history.insert(name, Vec::with_capacity(self.alert_thresholds.history_size));
    }
    
    pub async fn unregister_service(&self, name: &str) {
        let mut services = self.monitored_services.write().await;
        services.remove(name);
        
        let mut history = self.health_history.write().await;
        history.remove(name);
    }
    
    pub async fn start_monitoring(&self) -> Result<()> {
        let monitored_services = Arc::clone(&self.monitored_services);
        let health_history = Arc::clone(&self.health_history);
        let check_interval = self.check_interval;
        let thresholds = self.alert_thresholds.clone();
        
        tokio::spawn(async move {
            let mut interval = tokio::time::interval(check_interval);
            
            loop {
                interval.tick().await;
                
                // Get snapshot of services to check
                let services_snapshot = {
                    let services = monitored_services.read().await;
                    services.keys().cloned().collect::<Vec<_>>()
                };
                
                // Perform health checks concurrently
                let check_futures = services_snapshot.iter().map(|name| {
                    Self::perform_health_check(
                        name.clone(),
                        Arc::clone(&monitored_services),
                        Arc::clone(&health_history),
                        thresholds.clone(),
                    )
                });
                
                let results = futures::future::join_all(check_futures).await;
                
                // Process results and trigger alerts
                for result in results {
                    if let Err(e) = result {
                        tracing::error!(error = %e, "Health check failed");
                    }
                }
            }
        });
        
        tracing::info!("Health monitoring started");
        Ok(())
    }
    
    async fn perform_health_check(
        service_name: String,
        monitored_services: Arc<RwLock<HashMap<String, MonitoredService>>>,
        health_history: Arc<RwLock<HashMap<String, Vec<HealthCheckResult>>>>,
        thresholds: HealthThresholds,
    ) -> Result<()> {
        let service = {
            let services = monitored_services.read().await;
            services.get(&service_name)
                .map(|m| Arc::clone(&m.service))
        };
        
        let service = match service {
            Some(s) => s,
            None => return Ok(()), // Service was unregistered
        };
        
        let check_start = Instant::now();
        
        // Perform health check with timeout
        let health_result = tokio::time::timeout(
            thresholds.check_timeout,
            service.health_check()
        ).await;
        
        let check_duration = check_start.elapsed();
        
        let (health_status, error) = match health_result {
            Ok(health) => (health.status, health.last_error),
            Err(_) => (
                HealthStatus::Unhealthy { 
                    reason: "Health check timeout".to_string() 
                },
                Some("Health check timed out".to_string())
            ),
        };
        
        // Update service state
        {
            let mut services = monitored_services.write().await;
            if let Some(monitored) = services.get_mut(&service_name) {
                monitored.last_check = Some(check_start);
                
                // Update consecutive failures counter
                match &health_status {
                    HealthStatus::Healthy => {
                        monitored.consecutive_failures = 0;
                    }
                    HealthStatus::Degraded { .. } | HealthStatus::Unhealthy { .. } => {
                        monitored.consecutive_failures += 1;
                    }
                    _ => {}
                }
                
                monitored.last_health = Some(ServiceHealth {
                    status: health_status.clone(),
                    last_check: check_start,
                    uptime: check_start.duration_since(
                        monitored.last_check.unwrap_or(check_start)
                    ),
                    error_count: monitored.consecutive_failures as u64,
                    last_error: error.clone(),
                    dependencies_healthy: true, // Would be computed from dependencies
                });
            }
        }
        
        // Record in history
        {
            let mut history = health_history.write().await;
            if let Some(service_history) = history.get_mut(&service_name) {
                let check_result = HealthCheckResult {
                    timestamp: check_start,
                    status: health_status.clone(),
                    duration_ms: check_duration.as_millis() as u64,
                    error,
                };
                
                service_history.push(check_result);
                
                // Keep history bounded
                if service_history.len() > thresholds.history_size {
                    service_history.remove(0);
                }
            }
        }
        
        // Trigger alerts based on status
        Self::evaluate_alerts(&service_name, &health_status, &thresholds).await;
        
        Ok(())
    }
    
    async fn evaluate_alerts(
        service_name: &str,
        status: &HealthStatus,
        thresholds: &HealthThresholds,
    ) {
        match status {
            HealthStatus::Degraded { reason, severity } => {
                tracing::warn!(
                    service = %service_name,
                    reason = %reason,
                    severity = %severity,
                    "Service health degraded"
                );
            }
            HealthStatus::Unhealthy { reason } => {
                tracing::error!(
                    service = %service_name,
                    reason = %reason,
                    "Service unhealthy"
                );
            }
            HealthStatus::Failed { error } => {
                tracing::error!(
                    service = %service_name,
                    error = %error,
                    "Service failed"
                );
            }
            _ => {}
        }
    }
    
    pub async fn get_service_health(&self, name: &str) -> Option<ServiceHealth> {
        let services = self.monitored_services.read().await;
        services.get(name)
            .and_then(|m| m.last_health.clone())
    }
    
    pub async fn get_all_services_health(&self) -> HashMap<String, ServiceHealth> {
        let services = self.monitored_services.read().await;
        services.iter()
            .filter_map(|(name, monitored)| {
                monitored.last_health.as_ref().map(|health| {
                    (name.clone(), health.clone())
                })
            })
            .collect()
    }
    
    pub async fn get_service_health_history(&self, name: &str) -> Vec<HealthCheckResult> {
        let history = self.health_history.read().await;
        history.get(name)
            .map(|h| h.clone())
            .unwrap_or_default()
    }
}
```

### 4.4 Graceful Shutdown with Cleanup Procedures

**Shutdown Coordinator:**
```rust
// src/services/shutdown_coordinator.rs
use super::{Service, ServiceManager};
use std::sync::Arc;
use tokio::sync::{RwLock, oneshot, mpsc};
use std::collections::HashMap;
use std::time::{Duration, Instant};

pub struct ShutdownCoordinator {
    shutdown_hooks: Arc<RwLock<Vec<Box<dyn ShutdownHook>>>>,
    graceful_timeout: Duration,
    force_timeout: Duration,
}

#[async_trait::async_trait]
pub trait ShutdownHook: Send + Sync {
    async fn on_shutdown_start(&self) -> Result<()>;
    async fn on_shutdown_complete(&self) -> Result<()>;
    fn priority(&self) -> u32; // Higher priority = earlier execution
}

#[derive(Debug, Clone)]
pub struct ShutdownProgress {
    pub phase: ShutdownPhase,
    pub services_remaining: usize,
    pub elapsed: Duration,
    pub estimated_remaining: Duration,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ShutdownPhase {
    Starting,
    PreHooks,
    ServicesShutdown,
    PostHooks,
    Cleanup,
    Complete,
    Failed { reason: String },
}

impl ShutdownCoordinator {
    pub fn new() -> Self {
        ShutdownCoordinator {
            shutdown_hooks: Arc::new(RwLock::new(Vec::new())),
            graceful_timeout: Duration::from_secs(60),
            force_timeout: Duration::from_secs(90),
        }
    }
    
    pub async fn register_shutdown_hook(&self, hook: Box<dyn ShutdownHook>) {
        let mut hooks = self.shutdown_hooks.write().await;
        hooks.push(hook);
        
        // Sort by priority (higher priority first)
        hooks.sort_by(|a, b| b.priority().cmp(&a.priority()));
    }
    
    pub async fn initiate_shutdown(
        &self,
        service_manager: Arc<ServiceManager>,
        progress_tx: Option<mpsc::UnboundedSender<ShutdownProgress>>,
    ) -> Result<()> {
        let shutdown_start = Instant::now();
        let mut current_phase = ShutdownPhase::Starting;
        
        // Helper to send progress updates
        let send_progress = |phase: ShutdownPhase, services_remaining: usize| {
            if let Some(ref tx) = progress_tx {
                let progress = ShutdownProgress {
                    phase,
                    services_remaining,
                    elapsed: shutdown_start.elapsed(),
                    estimated_remaining: Duration::from_secs(
                        (services_remaining as u64) * 5 // Rough estimate
                    ),
                };
                let _ = tx.send(progress);
            }
        };
        
        tracing::info!("Starting graceful shutdown");
        send_progress(ShutdownPhase::Starting, 0);
        
        // Phase 1: Execute pre-shutdown hooks
        current_phase = ShutdownPhase::PreHooks;
        send_progress(current_phase.clone(), 0);
        
        if let Err(e) = self.execute_pre_shutdown_hooks().await {
            tracing::error!(error = %e, "Pre-shutdown hooks failed");
            send_progress(ShutdownPhase::Failed { 
                reason: format!("Pre-shutdown hooks failed: {}", e) 
            }, 0);
            return Err(e);
        }
        
        // Phase 2: Shutdown services
        current_phase = ShutdownPhase::ServicesShutdown;
        
        let shutdown_result = tokio::time::timeout(
            self.graceful_timeout,
            self.shutdown_services_gracefully(service_manager.clone(), &send_progress)
        ).await;
        
        match shutdown_result {
            Ok(Ok(())) => {
                tracing::info!("Services shutdown completed gracefully");
            }
            Ok(Err(e)) => {
                tracing::error!(error = %e, "Services shutdown failed");
                send_progress(ShutdownPhase::Failed { 
                    reason: format!("Services shutdown failed: {}", e) 
                }, 0);
                return Err(e);
            }
            Err(_) => {
                tracing::warn!("Graceful shutdown timeout, forcing shutdown");
                
                // Force shutdown
                let force_result = tokio::time::timeout(
                    self.force_timeout - self.graceful_timeout,
                    self.force_shutdown_services(service_manager.clone())
                ).await;
                
                if let Err(_) = force_result {
                    let error_msg = "Force shutdown timeout exceeded";
                    tracing::error!(error = error_msg);
                    send_progress(ShutdownPhase::Failed { 
                        reason: error_msg.to_string() 
                    }, 0);
                    return Err(ServiceError::ShutdownTimeout);
                }
            }
        }
        
        // Phase 3: Execute post-shutdown hooks
        current_phase = ShutdownPhase::PostHooks;
        send_progress(current_phase.clone(), 0);
        
        if let Err(e) = self.execute_post_shutdown_hooks().await {
            tracing::error!(error = %e, "Post-shutdown hooks failed");
            // Don't fail shutdown for post-hooks
        }
        
        // Phase 4: Final cleanup
        current_phase = ShutdownPhase::Cleanup;
        send_progress(current_phase.clone(), 0);
        
        self.perform_final_cleanup().await;
        
        // Phase 5: Complete
        current_phase = ShutdownPhase::Complete;
        send_progress(current_phase.clone(), 0);
        
        let total_duration = shutdown_start.elapsed();
        tracing::info!(
            duration = ?total_duration,
            "Shutdown completed successfully"
        );
        
        Ok(())
    }
    
    async fn execute_pre_shutdown_hooks(&self) -> Result<()> {
        let hooks = self.shutdown_hooks.read().await;
        
        for (i, hook) in hooks.iter().enumerate() {
            tracing::debug!(
                hook_index = i,
                priority = hook.priority(),
                "Executing pre-shutdown hook"
            );
            
            if let Err(e) = hook.on_shutdown_start().await {
                tracing::error!(
                    hook_index = i,
                    error = %e,
                    "Pre-shutdown hook failed"
                );
                return Err(ServiceError::ShutdownHookFailed {
                    hook_index: i,
                    source: Box::new(e),
                });
            }
        }
        
        Ok(())
    }
    
    async fn shutdown_services_gracefully(
        &self,
        service_manager: Arc<ServiceManager>,
        progress_callback: &impl Fn(ShutdownPhase, usize),
    ) -> Result<()> {
        service_manager.shutdown_all_services().await?;
        progress_callback(ShutdownPhase::ServicesShutdown, 0);
        Ok(())
    }
    
    async fn force_shutdown_services(&self, service_manager: Arc<ServiceManager>) -> Result<()> {
        // This would implement force shutdown logic
        // For now, we'll just log that force shutdown was attempted
        tracing::warn!("Force shutdown not yet implemented, services may not have stopped cleanly");
        Ok(())
    }
    
    async fn execute_post_shutdown_hooks(&self) -> Result<()> {
        let hooks = self.shutdown_hooks.read().await;
        
        for (i, hook) in hooks.iter().enumerate() {
            tracing::debug!(
                hook_index = i,
                priority = hook.priority(),
                "Executing post-shutdown hook"
            );
            
            if let Err(e) = hook.on_shutdown_complete().await {
                tracing::error!(
                    hook_index = i,
                    error = %e,
                    "Post-shutdown hook failed"
                );
                // Don't fail shutdown for post-hooks, just log
            }
        }
        
        Ok(())
    }
    
    async fn perform_final_cleanup(&self) {
        // Cleanup any remaining resources
        tracing::debug!("Performing final cleanup");
        
        // Flush logs
        if let Err(e) = tokio::task::spawn_blocking(|| {
            // Force flush of all log outputs
            std::io::Write::flush(&mut std::io::stdout()).ok();
            std::io::Write::flush(&mut std::io::stderr()).ok();
        }).await {
            tracing::warn!(error = %e, "Error during log flush");
        }
        
        // Small delay to ensure cleanup completes
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

// Example shutdown hook implementation
pub struct ResourceCleanupHook {
    resource_manager: Arc<ResourceManager>,
}

impl ResourceCleanupHook {
    pub fn new(resource_manager: Arc<ResourceManager>) -> Self {
        Self { resource_manager }
    }
}

#[async_trait::async_trait]
impl ShutdownHook for ResourceCleanupHook {
    async fn on_shutdown_start(&self) -> Result<()> {
        tracing::info!("Starting resource cleanup");
        // Signal all resource pools to stop accepting new requests
        self.resource_manager.prepare_for_shutdown().await
    }
    
    async fn on_shutdown_complete(&self) -> Result<()> {
        tracing::info!("Finalizing resource cleanup");
        // Release all resources
        self.resource_manager.cleanup_all_resources().await
    }
    
    fn priority(&self) -> u32 {
        100 // High priority
    }
}
```

---

## 5. Error Handling and Resilience Framework

### 5.1 Application-Level Error Handling Strategy

**Comprehensive Error Type System:**
```rust
// src/error/mod.rs
use std::fmt;
use thiserror::Error;
use serde::{Serialize, Deserialize};

/// Application-wide error types with categorization and context
#[derive(Error, Debug, Clone, Serialize, Deserialize)]
pub enum Gibraltar-RailsError {
    // Configuration errors
    #[error("Configuration error: {message}")]
    Configuration {
        message: String,
        source: Option<Box<Gibraltar-RailsError>>,
        context: ErrorContext,
    },
    
    // Service errors
    #[error("Service error in {service}: {message}")]
    Service {
        service: String,
        message: String,
        error_type: ServiceErrorType,
        context: ErrorContext,
    },
    
    // I/O and file system errors
    #[error("I/O error: {message}")]
    Io {
        message: String,
        path: Option<std::path::PathBuf>,
        operation: IoOperation,
        context: ErrorContext,
    },
    
    // Network and communication errors
    #[error("Network error: {message}")]
    Network {
        message: String,
        endpoint: Option<String>,
        retry_count: u32,
        context: ErrorContext,
    },
    
    // Resource management errors
    #[error("Resource error: {message}")]
    Resource {
        message: String,
        resource_type: ResourceType,
        current_usage: Option<u64>,
        limit: Option<u64>,
        context: ErrorContext,
    },
    
    // Processing and business logic errors
    #[error("Processing error: {message}")]
    Processing {
        message: String,
        stage: ProcessingStage,
        input_data: Option<String>,
        context: ErrorContext,
    },
    
    // External system integration errors
    #[error("External system error: {message}")]
    External {
        message: String,
        system: String,
        status_code: Option<u16>,
        context: ErrorContext,
    },
    
    // Timeout errors
    #[error("Operation timed out: {operation} after {duration_ms}ms")]
    Timeout {
        operation: String,
        duration_ms: u64,
        context: ErrorContext,
    },
    
    // Validation errors
    #[error("Validation error: {message}")]
    Validation {
        message: String,
        field: Option<String>,
        value: Option<String>,
        constraints: Vec<String>,
        context: ErrorContext,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ErrorContext {
    pub timestamp: chrono::DateTime<chrono::Utc>,
    pub correlation_id: String,
    pub session_id: Option<String>,
    pub user_id: Option<String>,
    pub module: String,
    pub function: String,
    pub line: u32,
    pub additional_context: std::collections::HashMap<String, String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum ServiceErrorType {
    StartupFailure,
    ShutdownFailure,
    HealthCheckFailure,
    DependencyFailure,
    ConfigurationFailure,
    RuntimeFailure,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum IoOperation {
    Read,
    Write,
    Create,
    Delete,
    Watch,
    Seek,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum ResourceType {
    Memory,
    Cpu,
    FileHandle,
    Connection,
    ThreadPool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum ProcessingStage {
    Parsing,
    Validation,
    Transformation,
    Analysis,
    Output,
}

impl Gibraltar-RailsError {
    /// Create error with current context
    pub fn with_context(mut self, module: &str, function: &str, line: u32) -> Self {
        match &mut self {
            Gibraltar-RailsError::Configuration { context, .. } |
            Gibraltar-RailsError::Service { context, .. } |
            Gibraltar-RailsError::Io { context, .. } |
            Gibraltar-RailsError::Network { context, .. } |
            Gibraltar-RailsError::Resource { context, .. } |
            Gibraltar-RailsError::Processing { context, .. } |
            Gibraltar-RailsError::External { context, .. } |
            Gibraltar-RailsError::Timeout { context, .. } |
            Gibraltar-RailsError::Validation { context, .. } => {
                context.module = module.to_string();
                context.function = function.to_string();
                context.line = line;
            }
        }
        self
    }
    
    /// Add additional context information
    pub fn add_context<K: Into<String>, V: Into<String>>(mut self, key: K, value: V) -> Self {
        match &mut self {
            Gibraltar-RailsError::Configuration { context, .. } |
            Gibraltar-RailsError::Service { context, .. } |
            Gibraltar-RailsError::Io { context, .. } |
            Gibraltar-RailsError::Network { context, .. } |
            Gibraltar-RailsError::Resource { context, .. } |
            Gibraltar-RailsError::Processing { context, .. } |
            Gibraltar-RailsError::External { context, .. } |
            Gibraltar-RailsError::Timeout { context, .. } |
            Gibraltar-RailsError::Validation { context, .. } => {
                context.additional_context.insert(key.into(), value.into());
            }
        }
        self
    }
    
    /// Get error severity level
    pub fn severity(&self) -> ErrorSeverity {
        match self {
            Gibraltar-RailsError::Configuration { .. } => ErrorSeverity::High,
            Gibraltar-RailsError::Service { error_type, .. } => match error_type {
                ServiceErrorType::StartupFailure => ErrorSeverity::Critical,
                ServiceErrorType::ShutdownFailure => ErrorSeverity::Medium,
                ServiceErrorType::HealthCheckFailure => ErrorSeverity::Medium,
                ServiceErrorType::DependencyFailure => ErrorSeverity::High,
                ServiceErrorType::ConfigurationFailure => ErrorSeverity::High,
                ServiceErrorType::RuntimeFailure => ErrorSeverity::Medium,
            },
            Gibraltar-RailsError::Io { .. } => ErrorSeverity::Medium,
            Gibraltar-RailsError::Network { .. } => ErrorSeverity::Medium,
            Gibraltar-RailsError::Resource { .. } => ErrorSeverity::High,
            Gibraltar-RailsError::Processing { .. } => ErrorSeverity::Low,
            Gibraltar-RailsError::External { .. } => ErrorSeverity::Medium,
            Gibraltar-RailsError::Timeout { .. } => ErrorSeverity::Medium,
            Gibraltar-RailsError::Validation { .. } => ErrorSeverity::Low,
        }
    }
    
    /// Check if error is recoverable
    pub fn is_recoverable(&self) -> bool {
        match self {
            Gibraltar-RailsError::Configuration { .. } => false,
            Gibraltar-RailsError::Service { error_type, .. } => match error_type {
                ServiceErrorType::StartupFailure => false,
                ServiceErrorType::ShutdownFailure => false,
                ServiceErrorType::HealthCheckFailure => true,
                ServiceErrorType::DependencyFailure => true,
                ServiceErrorType::ConfigurationFailure => false,
                ServiceErrorType::RuntimeFailure => true,
            },
            Gibraltar-RailsError::Io { .. } => true,
            Gibraltar-RailsError::Network { .. } => true,
            Gibraltar-RailsError::Resource { .. } => true,
            Gibraltar-RailsError::Processing { .. } => true,
            Gibraltar-RailsError::External { .. } => true,
            Gibraltar-RailsError::Timeout { .. } => true,
            Gibraltar-RailsError::Validation { .. } => false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum ErrorSeverity {
    Low = 1,
    Medium = 2,
    High = 3,
    Critical = 4,
}

/// Convenience macro for error context creation
#[macro_export]
macro_rules! error_context {
    () => {
        ErrorContext {
            timestamp: chrono::Utc::now(),
            correlation_id: uuid::Uuid::new_v4().to_string(),
            session_id: None,
            user_id: None,
            module: module_path!().to_string(),
            function: "".to_string(),
            line: line!(),
            additional_context: std::collections::HashMap::new(),
        }
    };
    ($correlation_id:expr) => {
        ErrorContext {
            timestamp: chrono::Utc::now(),
            correlation_id: $correlation_id.to_string(),
            session_id: None,
            user_id: None,
            module: module_path!().to_string(),
            function: "".to_string(),
            line: line!(),
            additional_context: std::collections::HashMap::new(),
        }
    };
}

pub type Result<T> = std::result::Result<T, Gibraltar-RailsError>;
```

### 5.2 Circuit Breakers and Retry Mechanisms

**Circuit Breaker Pattern Implementation:**
```rust
// src/error/circuit_breaker.rs
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use std::collections::HashMap;
use tokio::time::timeout;

pub struct CircuitBreakerManager {
    breakers: Arc<Mutex<HashMap<String, CircuitBreaker>>>,
    default_config: CircuitBreakerConfig,
}

#[derive(Debug, Clone)]
pub struct CircuitBreakerConfig {
    pub failure_threshold: usize,
    pub success_threshold: usize,
    pub timeout_duration: Duration,
    pub reset_timeout: Duration,
    pub max_retries: usize,
    pub base_delay: Duration,
    pub max_delay: Duration,
    pub backoff_multiplier: f64,
}

impl Default for CircuitBreakerConfig {
    fn default() -> Self {
        CircuitBreakerConfig {
            failure_threshold: 5,
            success_threshold: 3,
            timeout_duration: Duration::from_secs(30),
            reset_timeout: Duration::from_secs(60),
            max_retries: 3,
            base_delay: Duration::from_millis(100),
            max_delay: Duration::from_secs(10),
            backoff_multiplier: 2.0,
        }
    }
}

#[derive(Debug, Clone)]
struct CircuitBreaker {
    config: CircuitBreakerConfig,
    state: CircuitBreakerState,
    failure_count: usize,
    success_count: usize,
    last_failure_time: Option<Instant>,
    next_attempt_time: Option<Instant>,
}

#[derive(Debug, Clone, PartialEq)]
enum CircuitBreakerState {
    Closed,  // Normal operation
    Open,    // Failing, reject requests
    HalfOpen, // Testing if service recovered
}

impl CircuitBreakerManager {
    pub fn new(default_config: CircuitBreakerConfig) -> Self {
        CircuitBreakerManager {
            breakers: Arc::new(Mutex::new(HashMap::new())),
            default_config,
        }
    }
    
    pub async fn execute<F, Fut, T>(
        &self,
        service_name: &str,
        operation: F,
    ) -> Result<T>
    where
        F: Fn() -> Fut,
        Fut: std::future::Future<Output = Result<T>>,
    {
        let breaker = self.get_or_create_breaker(service_name);
        
        // Check if circuit breaker allows execution
        if !self.can_execute(&breaker) {
            return Err(Gibraltar-RailsError::Service {
                service: service_name.to_string(),
                message: "Circuit breaker is open".to_string(),
                error_type: ServiceErrorType::RuntimeFailure,
                context: error_context!(),
            });
        }
        
        // Execute with retry logic
        let mut retries = 0;
        let mut last_error = None;
        
        while retries <= breaker.config.max_retries {
            let start_time = Instant::now();
            
            // Execute operation with timeout
            let result = timeout(
                breaker.config.timeout_duration,
                operation()
            ).await;
            
            let execution_time = start_time.elapsed();
            
            match result {
                Ok(Ok(value)) => {
                    // Success - record and return
                    self.record_success(service_name, execution_time);
                    return Ok(value);
                }
                Ok(Err(error)) => {
                    // Application error - record failure
                    last_error = Some(error.clone());
                    self.record_failure(service_name, &error, execution_time);
                    
                    // Check if error is retryable
                    if !error.is_recoverable() || retries >= breaker.config.max_retries {
                        break;
                    }
                }
                Err(_) => {
                    // Timeout error
                    let timeout_error = Gibraltar-RailsError::Timeout {
                        operation: format!("{} operation", service_name),
                        duration_ms: breaker.config.timeout_duration.as_millis() as u64,
                        context: error_context!(),
                    };
                    
                    last_error = Some(timeout_error.clone());
                    self.record_failure(service_name, &timeout_error, execution_time);
                    
                    if retries >= breaker.config.max_retries {
                        break;
                    }
                }
            }
            
            // Calculate delay for next retry
            retries += 1;
            if retries <= breaker.config.max_retries {
                let delay = self.calculate_retry_delay(&breaker.config, retries);
                tokio::time::sleep(delay).await;
            }
        }
        
        // All retries exhausted
        Err(last_error.unwrap_or_else(|| {
            Gibraltar-RailsError::Service {
                service: service_name.to_string(),
                message: "All retries exhausted".to_string(),
                error_type: ServiceErrorType::RuntimeFailure,
                context: error_context!(),
            }
        }))
    }
    
    fn get_or_create_breaker(&self, service_name: &str) -> CircuitBreaker {
        let mut breakers = self.breakers.lock().unwrap();
        breakers.entry(service_name.to_string())
            .or_insert_with(|| CircuitBreaker {
                config: self.default_config.clone(),
                state: CircuitBreakerState::Closed,
                failure_count: 0,
                success_count: 0,
                last_failure_time: None,
                next_attempt_time: None,
            })
            .clone()
    }
    
    fn can_execute(&self, breaker: &CircuitBreaker) -> bool {
        match breaker.state {
            CircuitBreakerState::Closed => true,
            CircuitBreakerState::Open => {
                if let Some(next_attempt) = breaker.next_attempt_time {
                    Instant::now() >= next_attempt
                } else {
                    false
                }
            }
            CircuitBreakerState::HalfOpen => true,
        }
    }
    
    fn record_success(&self, service_name: &str, execution_time: Duration) {
        let mut breakers = self.breakers.lock().unwrap();
        if let Some(breaker) = breakers.get_mut(service_name) {
            match breaker.state {
                CircuitBreakerState::Closed => {
                    // Reset failure count on success
                    breaker.failure_count = 0;
                }
                CircuitBreakerState::HalfOpen => {
                    breaker.success_count += 1;
                    if breaker.success_count >= breaker.config.success_threshold {
                        // Transition to closed state
                        breaker.state = CircuitBreakerState::Closed;
                        breaker.failure_count = 0;
                        breaker.success_count = 0;
                        breaker.next_attempt_time = None;
                        
                        tracing::info!(
                            service = %service_name,
                            "Circuit breaker transitioned to CLOSED state"
                        );
                    }
                }
                _ => {}
            }
        }
        
        tracing::debug!(
            service = %service_name,
            execution_time_ms = execution_time.as_millis(),
            "Operation succeeded"
        );
    }
    
    fn record_failure(&self, service_name: &str, error: &Gibraltar-RailsError, execution_time: Duration) {
        let mut breakers = self.breakers.lock().unwrap();
        if let Some(breaker) = breakers.get_mut(service_name) {
            breaker.failure_count += 1;
            breaker.last_failure_time = Some(Instant::now());
            
            match breaker.state {
                CircuitBreakerState::Closed => {
                    if breaker.failure_count >= breaker.config.failure_threshold {
                        // Transition to open state
                        breaker.state = CircuitBreakerState::Open;
                        breaker.next_attempt_time = Some(
                            Instant::now() + breaker.config.reset_timeout
                        );
                        breaker.success_count = 0;
                        
                        tracing::warn!(
                            service = %service_name,
                            failure_count = breaker.failure_count,
                            "Circuit breaker transitioned to OPEN state"
                        );
                    }
                }
                CircuitBreakerState::HalfOpen => {
                    // Transition back to open state
                    breaker.state = CircuitBreakerState::Open;
                    breaker.next_attempt_time = Some(
                        Instant::now() + breaker.config.reset_timeout
                    );
                    breaker.success_count = 0;
                    
                    tracing::warn!(
                        service = %service_name,
                        "Circuit breaker transitioned back to OPEN state"
                    );
                }
                CircuitBreakerState::Open => {
                    // Update next attempt time
                    breaker.next_attempt_time = Some(
                        Instant::now() + breaker.config.reset_timeout
                    );
                }
            }
        }
        
        tracing::warn!(
            service = %service_name,
            error = %error,
            execution_time_ms = execution_time.as_millis(),
            "Operation failed"
        );
    }
    
    fn calculate_retry_delay(&self, config: &CircuitBreakerConfig, retry_count: usize) -> Duration {
        let delay_ms = (config.base_delay.as_millis() as f64 
            * config.backoff_multiplier.powi(retry_count as i32 - 1)) as u64;
        
        let delay = Duration::from_millis(delay_ms.min(config.max_delay.as_millis() as u64));
        
        tracing::debug!(
            retry_count = retry_count,
            delay_ms = delay.as_millis(),
            "Calculated retry delay"
        );
        
        delay
    }
    
    pub fn get_circuit_breaker_status(&self, service_name: &str) -> Option<CircuitBreakerStatus> {
        let breakers = self.breakers.lock().unwrap();
        breakers.get(service_name).map(|breaker| {
            CircuitBreakerStatus {
                state: breaker.state.clone(),
                failure_count: breaker.failure_count,
                success_count: breaker.success_count,
                last_failure_time: breaker.last_failure_time,
                next_attempt_time: breaker.next_attempt_time,
            }
        })
    }
}

#[derive(Debug, Clone)]
pub struct CircuitBreakerStatus {
    pub state: CircuitBreakerState,
    pub failure_count: usize,
    pub success_count: usize,
    pub last_failure_time: Option<Instant>,
    pub next_attempt_time: Option<Instant>,
}
```

### 5.3 Fault Tolerance and Failure Recovery

**Fault Tolerance Manager:**
```rust
// src/error/fault_tolerance.rs
use super::{Gibraltar-RailsError, ErrorSeverity, Result};
use std::sync::Arc;
use tokio::sync::{RwLock, mpsc};
use std::collections::HashMap;
use std::time::{Duration, Instant};

pub struct FaultToleranceManager {
    recovery_strategies: Arc<RwLock<HashMap<String, Box<dyn RecoveryStrategy>>>>,
    failure_detectors: Arc<RwLock<HashMap<String, Box<dyn FailureDetector>>>>,
    recovery_coordinator: Arc<RecoveryCoordinator>,
    error_aggregator: Arc<ErrorAggregator>,
}

#[async_trait::async_trait]
pub trait RecoveryStrategy: Send + Sync {
    async fn can_recover(&self, error: &Gibraltar-RailsError) -> bool;
    async fn attempt_recovery(&self, error: &Gibraltar-RailsError) -> Result<RecoveryResult>;
    fn priority(&self) -> u32; // Higher priority strategies are tried first
    fn name(&self) -> &str;
}

#[async_trait::async_trait]
pub trait FailureDetector: Send + Sync {
    async fn detect_failure(&self, context: &FailureContext) -> Option<FailureInfo>;
    fn failure_types(&self) -> Vec<String>;
    fn name(&self) -> &str;
}

#[derive(Debug, Clone)]
pub struct RecoveryResult {
    pub success: bool,
    pub message: String,
    pub recovery_time: Duration,
    pub actions_taken: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct FailureContext {
    pub service_name: String,
    pub error_history: Vec<Gibraltar-RailsError>,
    pub system_metrics: SystemMetrics,
    pub timestamp: Instant,
}

#[derive(Debug, Clone)]
pub struct FailureInfo {
    pub failure_type: String,
    pub severity: ErrorSeverity,
    pub affected_components: Vec<String>,
    pub suggested_recovery: Option<String>,
}

#[derive(Debug, Clone)]
pub struct SystemMetrics {
    pub cpu_usage: f64,
    pub memory_usage: f64,
    pub disk_usage: f64,
    pub network_latency: Duration,
    pub error_rate: f64,
}

impl FaultToleranceManager {
    pub fn new() -> Self {
        FaultToleranceManager {
            recovery_strategies: Arc::new(RwLock::new(HashMap::new())),
            failure_detectors: Arc::new(RwLock::new(HashMap::new())),
            recovery_coordinator: Arc::new(RecoveryCoordinator::new()),
            error_aggregator: Arc::new(ErrorAggregator::new()),
        }
    }
    
    pub async fn register_recovery_strategy(
        &self,
        name: String,
        strategy: Box<dyn RecoveryStrategy>
    ) {
        let mut strategies = self.recovery_strategies.write().await;
        strategies.insert(name, strategy);
    }
    
    pub async fn register_failure_detector(
        &self,
        name: String,
        detector: Box<dyn FailureDetector>
    ) {
        let mut detectors = self.failure_detectors.write().await;
        detectors.insert(name, detector);
    }
    
    pub async fn handle_error(&self, error: Gibraltar-RailsError) -> Result<RecoveryResult> {
        let _timer = tracing::info_span!("fault_recovery").entered();
        
        // Aggregate error for pattern detection
        self.error_aggregator.record_error(error.clone()).await;
        
        // Detect failure patterns
        let failure_context = self.build_failure_context(&error).await;
        let failure_info = self.detect_failure_patterns(&failure_context).await;
        
        // Attempt recovery based on error type and detected patterns
        let recovery_result = self.attempt_recovery(&error, &failure_info).await;
        
        // Log recovery outcome
        match &recovery_result {
            Ok(result) => {
                if result.success {
                    tracing::info!(
                        recovery_time = ?result.recovery_time,
                        actions = ?result.actions_taken,
                        "Error recovery successful: {}",
                        result.message
                    );
                } else {
                    tracing::warn!(
                        recovery_time = ?result.recovery_time,
                        "Error recovery failed: {}",
                        result.message
                    );
                }
            }
            Err(recovery_error) => {
                tracing::error!(
                    error = %recovery_error,
                    original_error = %error,
                    "Error recovery process failed"
                );
            }
        }
        
        recovery_result
    }
    
    async fn build_failure_context(&self, error: &Gibraltar-RailsError) -> FailureContext {
        let service_name = match error {
            Gibraltar-RailsError::Service { service, .. } => service.clone(),
            _ => "unknown".to_string(),
        };
        
        let error_history = self.error_aggregator
            .get_recent_errors(&service_name, 10)
            .await;
        
        let system_metrics = self.collect_system_metrics().await;
        
        FailureContext {
            service_name,
            error_history,
            system_metrics,
            timestamp: Instant::now(),
        }
    }
    
    async fn detect_failure_patterns(&self, context: &FailureContext) -> Vec<FailureInfo> {
        let detectors = self.failure_detectors.read().await;
        let mut failure_infos = Vec::new();
        
        for (name, detector) in detectors.iter() {
            if let Some(failure_info) = detector.detect_failure(context).await {
                tracing::debug!(
                    detector = %name,
                    failure_type = %failure_info.failure_type,
                    severity = ?failure_info.severity,
                    "Failure pattern detected"
                );
                failure_infos.push(failure_info);
            }
        }
        
        failure_infos
    }
    
    async fn attempt_recovery(
        &self,
        error: &Gibraltar-RailsError,
        failure_infos: &[FailureInfo]
    ) -> Result<RecoveryResult> {
        let strategies = self.recovery_strategies.read().await;
        
        // Sort strategies by priority (highest first)
        let mut sorted_strategies: Vec<_> = strategies.iter().collect();
        sorted_strategies.sort_by(|a, b| b.1.priority().cmp(&a.1.priority()));
        
        for (name, strategy) in sorted_strategies {
            if strategy.can_recover(error).await {
                tracing::debug!(
                    strategy = %name,
                    error_type = %error,
                    "Attempting recovery with strategy"
                );
                
                let recovery_start = Instant::now();
                match strategy.attempt_recovery(error).await {
                    Ok(mut result) => {
                        result.recovery_time = recovery_start.elapsed();
                        tracing::info!(
                            strategy = %name,
                            success = result.success,
                            recovery_time = ?result.recovery_time,
                            "Recovery attempt completed"
                        );
                        return Ok(result);
                    }
                    Err(recovery_error) => {
                        tracing::warn!(
                            strategy = %name,
                            error = %recovery_error,
                            "Recovery strategy failed"
                        );
                        continue;
                    }
                }
            }
        }
        
        // No recovery strategy could handle the error
        Ok(RecoveryResult {
            success: false,
            message: "No applicable recovery strategy found".to_string(),
            recovery_time: Duration::from_millis(0),
            actions_taken: vec![],
        })
    }
    
    async fn collect_system_metrics(&self) -> SystemMetrics {
        // This would integrate with actual system monitoring
        // For now, returning placeholder values
        SystemMetrics {
            cpu_usage: 0.0,
            memory_usage: 0.0,
            disk_usage: 0.0,
            network_latency: Duration::from_millis(0),
            error_rate: 0.0,
        }
    }
}

/// Example recovery strategy for service restart
pub struct ServiceRestartStrategy {
    service_manager: Arc<crate::services::ServiceManager>,
}

impl ServiceRestartStrategy {
    pub fn new(service_manager: Arc<crate::services::ServiceManager>) -> Self {
        Self { service_manager }
    }
}

#[async_trait::async_trait]
impl RecoveryStrategy for ServiceRestartStrategy {
    async fn can_recover(&self, error: &Gibraltar-RailsError) -> bool {
        match error {
            Gibraltar-RailsError::Service { error_type, .. } => {
                matches!(error_type, 
                    ServiceErrorType::HealthCheckFailure | 
                    ServiceErrorType::RuntimeFailure
                )
            }
            _ => false,
        }
    }
    
    async fn attempt_recovery(&self, error: &Gibraltar-RailsError) -> Result<RecoveryResult> {
        if let Gibraltar-RailsError::Service { service, .. } = error {
            match self.service_manager.restart_service(service).await {
                Ok(()) => Ok(RecoveryResult {
                    success: true,
                    message: format!("Successfully restarted service: {}", service),
                    recovery_time: Duration::from_millis(0), // Will be set by caller
                    actions_taken: vec![format!("restart_service({})", service)],
                }),
                Err(e) => Err(e),
            }
        } else {
            Err(Gibraltar-RailsError::Processing {
                message: "Invalid error type for service restart".to_string(),
                stage: ProcessingStage::Validation,
                input_data: None,
                context: error_context!(),
            })
        }
    }
    
    fn priority(&self) -> u32 {
        50 // Medium priority
    }
    
    fn name(&self) -> &str {
        "ServiceRestart"
    }
}

/// Error aggregator for pattern detection
pub struct ErrorAggregator {
    error_history: Arc<RwLock<HashMap<String, Vec<ErrorRecord>>>>,
    max_history_per_service: usize,
}

#[derive(Debug, Clone)]
struct ErrorRecord {
    error: Gibraltar-RailsError,
    timestamp: Instant,
}

impl ErrorAggregator {
    pub fn new() -> Self {
        Self {
            error_history: Arc::new(RwLock::new(HashMap::new())),
            max_history_per_service: 100,
        }
    }
    
    pub async fn record_error(&self, error: Gibraltar-RailsError) {
        let service_name = match &error {
            Gibraltar-RailsError::Service { service, .. } => service.clone(),
            _ => "system".to_string(),
        };
        
        let mut history = self.error_history.write().await;
        let service_history = history
            .entry(service_name)
            .or_insert_with(Vec::new);
        
        service_history.push(ErrorRecord {
            error,
            timestamp: Instant::now(),
        });
        
        // Keep history bounded
        if service_history.len() > self.max_history_per_service {
            service_history.remove(0);
        }
    }
    
    pub async fn get_recent_errors(&self, service_name: &str, limit: usize) -> Vec<Gibraltar-RailsError> {
        let history = self.error_history.read().await;
        
        if let Some(service_history) = history.get(service_name) {
            let start_idx = if service_history.len() > limit {
                service_history.len() - limit
            } else {
                0
            };
            
            service_history[start_idx..]
                .iter()
                .map(|record| record.error.clone())
                .collect()
        } else {
            Vec::new()
        }
    }
}

/// Recovery coordinator for complex recovery scenarios
pub struct RecoveryCoordinator {
    active_recoveries: Arc<RwLock<HashMap<String, RecoveryOperation>>>,
}

#[derive(Debug, Clone)]
struct RecoveryOperation {
    operation_id: String,
    target_service: String,
    strategy_name: String,
    start_time: Instant,
    status: RecoveryStatus,
}

#[derive(Debug, Clone)]
enum RecoveryStatus {
    InProgress,
    Completed { success: bool },
    Failed { reason: String },
}

impl RecoveryCoordinator {
    pub fn new() -> Self {
        Self {
            active_recoveries: Arc::new(RwLock::new(HashMap::new())),
        }
    }
    
    pub async fn start_recovery_operation(
        &self,
        target_service: String,
        strategy_name: String,
    ) -> String {
        let operation_id = uuid::Uuid::new_v4().to_string();
        
        let operation = RecoveryOperation {
            operation_id: operation_id.clone(),
            target_service,
            strategy_name,
            start_time: Instant::now(),
            status: RecoveryStatus::InProgress,
        };
        
        let mut recoveries = self.active_recoveries.write().await;
        recoveries.insert(operation_id.clone(), operation);
        
        operation_id
    }
    
    pub async fn complete_recovery_operation(&self, operation_id: &str, success: bool) {
        let mut recoveries = self.active_recoveries.write().await;
        if let Some(operation) = recoveries.get_mut(operation_id) {
            operation.status = RecoveryStatus::Completed { success };
        }
    }
    
    pub async fn fail_recovery_operation(&self, operation_id: &str, reason: String) {
        let mut recoveries = self.active_recoveries.write().await;
        if let Some(operation) = recoveries.get_mut(operation_id) {
            operation.status = RecoveryStatus::Failed { reason };
        }
    }
    
    pub async fn get_active_recoveries(&self) -> Vec<RecoveryOperation> {
        let recoveries = self.active_recoveries.read().await;
        recoveries.values()
            .filter(|op| matches!(op.status, RecoveryStatus::InProgress))
            .cloned()
            .collect()
    }
}
```

---

## 6. Performance and Resource Management

### 6.1 Memory Management and Allocation Strategies

**Advanced Memory Management System:**
```rust
// src/performance/memory_manager.rs
use std::sync::{Arc, Mutex};
use std::collections::HashMap;
use std::time::{Duration, Instant};
use tokio::sync::{RwLock, mpsc};

pub struct MemoryManager {
    allocators: Arc<RwLock<HashMap<String, Box<dyn MemoryAllocator>>>>,
    pools: Arc<RwLock<HashMap<String, MemoryPool>>>,
    monitors: Arc<RwLock<HashMap<String, MemoryMonitor>>>,
    gc_scheduler: Arc<GarbageCollectionScheduler>,
    resource_limits: MemoryLimits,
    metrics_collector: Arc<MemoryMetricsCollector>,
}

#[derive(Debug, Clone)]
pub struct MemoryLimits {
    pub max_heap_size_mb: usize,
    pub max_pool_size_mb: usize,
    pub gc_threshold_percent: u8,
    pub emergency_threshold_percent: u8,
    pub allocation_timeout_ms: u64,
}

impl Default for MemoryLimits {
    fn default() -> Self {
        MemoryLimits {
            max_heap_size_mb: 512,
            max_pool_size_mb: 128,
            gc_threshold_percent: 70,
            emergency_threshold_percent: 90,
            allocation_timeout_ms: 1000,
        }
    }
}

#[async_trait::async_trait]
pub trait MemoryAllocator: Send + Sync {
    async fn allocate(&self, size: usize) -> Result<MemoryBlock>;
    async fn deallocate(&self, block: MemoryBlock) -> Result<()>;
    fn name(&self) -> &str;
    fn supports_alignment(&self) -> bool;
    fn get_statistics(&self) -> AllocationStatistics;
}

#[derive(Debug, Clone)]
pub struct MemoryBlock {
    pub id: String,
    pub size: usize,
    pub aligned: bool,
    pub allocator: String,
    pub allocated_at: Instant,
    pub last_accessed: Instant,
}

#[derive(Debug, Clone)]
pub struct AllocationStatistics {
    pub total_allocated: usize,
    pub total_freed: usize,
    pub peak_usage: usize,
    pub active_blocks: usize,
    pub fragmentation_ratio: f64,
}

pub struct MemoryPool {
    name: String,
    block_size: usize,
    initial_capacity: usize,
    max_capacity: usize,
    available_blocks: Vec<MemoryBlock>,
    allocated_blocks: HashMap<String, MemoryBlock>,
    statistics: PoolStatistics,
    created_at: Instant,
}

#[derive(Debug, Clone)]
pub struct PoolStatistics {
    pub allocations: u64,
    pub deallocations: u64,
    pub peak_usage: usize,
    pub cache_hits: u64,
    pub cache_misses: u64,
    pub expansion_count: u32,
}

impl MemoryManager {
    pub fn new(limits: MemoryLimits) -> Arc<Self> {
        Arc::new(MemoryManager {
            allocators: Arc::new(RwLock::new(HashMap::new())),
            pools: Arc::new(RwLock::new(HashMap::new())),
            monitors: Arc::new(RwLock::new(HashMap::new())),
            gc_scheduler: Arc::new(GarbageCollectionScheduler::new()),
            resource_limits: limits,
            metrics_collector: Arc::new(MemoryMetricsCollector::new()),
        })
    }
    
    pub async fn register_allocator(&self, allocator: Box<dyn MemoryAllocator>) {
        let name = allocator.name().to_string();
        let mut allocators = self.allocators.write().await;
        allocators.insert(name.clone(), allocator);
        
        tracing::info!(allocator = %name, "Memory allocator registered");
    }
    
    pub async fn create_memory_pool(
        &self,
        name: String,
        block_size: usize,
        initial_capacity: usize,
        max_capacity: usize,
    ) -> Result<()> {
        let pool = MemoryPool {
            name: name.clone(),
            block_size,
            initial_capacity,
            max_capacity,
            available_blocks: Vec::with_capacity(initial_capacity),
            allocated_blocks: HashMap::new(),
            statistics: PoolStatistics {
                allocations: 0,
                deallocations: 0,
                peak_usage: 0,
                cache_hits: 0,
                cache_misses: 0,
                expansion_count: 0,
            },
            created_at: Instant::now(),
        };
        
        // Pre-allocate initial blocks
        let mut initial_pool = pool;
        for i in 0..initial_capacity {
            let block = MemoryBlock {
                id: format!("{}_block_{}", name, i),
                size: block_size,
                aligned: true,
                allocator: "pool".to_string(),
                allocated_at: Instant::now(),
                last_accessed: Instant::now(),
            };
            initial_pool.available_blocks.push(block);
        }
        
        let mut pools = self.pools.write().await;
        pools.insert(name.clone(), initial_pool);
        
        tracing::info!(
            pool = %name,
            block_size = block_size,
            initial_capacity = initial_capacity,
            max_capacity = max_capacity,
            "Memory pool created"
        );
        
        Ok(())
    }
    
    pub async fn allocate_from_pool(&self, pool_name: &str) -> Result<MemoryBlock> {
        let mut pools = self.pools.write().await;
        let pool = pools.get_mut(pool_name)
            .ok_or_else(|| MemoryError::PoolNotFound {
                pool_name: pool_name.to_string(),
            })?;
        
        pool.statistics.allocations += 1;
        
        // Try to get from available blocks first
        if let Some(mut block) = pool.available_blocks.pop() {
            block.allocated_at = Instant::now();
            block.last_accessed = Instant::now();
            let block_id = block.id.clone();
            
            pool.allocated_blocks.insert(block_id.clone(), block.clone());
            pool.statistics.cache_hits += 1;
            
            tracing::debug!(
                pool = %pool_name,
                block_id = %block_id,
                "Block allocated from pool cache"
            );
            
            return Ok(block);
        }
        
        pool.statistics.cache_misses += 1;
        
        // Check if we can expand the pool
        let total_blocks = pool.allocated_blocks.len() + pool.available_blocks.len();
        if total_blocks >= pool.max_capacity {
            return Err(MemoryError::PoolCapacityExceeded {
                pool_name: pool_name.to_string(),
                max_capacity: pool.max_capacity,
            });
        }
        
        // Create new block
        pool.statistics.expansion_count += 1;
        let block_id = format!("{}_block_{}", pool_name, total_blocks);
        let block = MemoryBlock {
            id: block_id.clone(),
            size: pool.block_size,
            aligned: true,
            allocator: "pool".to_string(),
            allocated_at: Instant::now(),
            last_accessed: Instant::now(),
        };
        
        pool.allocated_blocks.insert(block_id.clone(), block.clone());
        
        // Update peak usage
        let current_usage = pool.allocated_blocks.len();
        if current_usage > pool.statistics.peak_usage {
            pool.statistics.peak_usage = current_usage;
        }
        
        tracing::debug!(
            pool = %pool_name,
            block_id = %block_id,
            total_blocks = total_blocks + 1,
            "New block allocated, pool expanded"
        );
        
        Ok(block)
    }
    
    pub async fn deallocate_to_pool(&self, pool_name: &str, block: MemoryBlock) -> Result<()> {
        let mut pools = self.pools.write().await;
        let pool = pools.get_mut(pool_name)
            .ok_or_else(|| MemoryError::PoolNotFound {
                pool_name: pool_name.to_string(),
            })?;
        
        if pool.allocated_blocks.remove(&block.id).is_some() {
            pool.statistics.deallocations += 1;
            
            // Reset block for reuse
            let mut reusable_block = block;
            reusable_block.last_accessed = Instant::now();
            
            pool.available_blocks.push(reusable_block);
            
            tracing::debug!(
                pool = %pool_name,
                block_id = %block.id,
                "Block returned to pool"
            );
            
            Ok(())
        } else {
            Err(MemoryError::BlockNotInPool {
                block_id: block.id,
                pool_name: pool_name.to_string(),
            })
        }
    }
    
    pub async fn start_memory_monitoring(&self) -> Result<()> {
        let monitor = MemoryMonitor::new(
            Duration::from_secs(5), // Check interval
            self.resource_limits.clone(),
            Arc::clone(&self.gc_scheduler),
        );
        
        monitor.start_monitoring(
            Arc::clone(&self.pools),
            Arc::clone(&self.metrics_collector),
        ).await?;
        
        tracing::info!("Memory monitoring started");
        Ok(())
    }
    
    pub async fn get_memory_statistics(&self) -> MemoryStatistics {
        let pools = self.pools.read().await;
        let mut total_allocated = 0;
        let mut total_available = 0;
        let mut pool_stats = HashMap::new();
        
        for (name, pool) in pools.iter() {
            total_allocated += pool.allocated_blocks.len() * pool.block_size;
            total_available += pool.available_blocks.len() * pool.block_size;
            
            pool_stats.insert(name.clone(), PoolMemoryStats {
                allocated_blocks: pool.allocated_blocks.len(),
                available_blocks: pool.available_blocks.len(),
                total_size: (pool.allocated_blocks.len() + pool.available_blocks.len()) * pool.block_size,
                statistics: pool.statistics.clone(),
            });
        }
        
        MemoryStatistics {
            total_allocated_bytes: total_allocated,
            total_available_bytes: total_available,
            pool_statistics: pool_stats,
            gc_statistics: self.gc_scheduler.get_statistics().await,
            timestamp: Instant::now(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct MemoryStatistics {
    pub total_allocated_bytes: usize,
    pub total_available_bytes: usize,
    pub pool_statistics: HashMap<String, PoolMemoryStats>,
    pub gc_statistics: GcStatistics,
    pub timestamp: Instant,
}

#[derive(Debug, Clone)]
pub struct PoolMemoryStats {
    pub allocated_blocks: usize,
    pub available_blocks: usize,
    pub total_size: usize,
    pub statistics: PoolStatistics,
}

pub struct GarbageCollectionScheduler {
    gc_tasks: Arc<RwLock<Vec<GcTask>>>,
    statistics: Arc<Mutex<GcStatistics>>,
}

#[derive(Debug, Clone)]
pub struct GcTask {
    pub name: String,
    pub target: GcTarget,
    pub schedule: GcSchedule,
    pub last_run: Option<Instant>,
    pub next_run: Instant,
}

#[derive(Debug, Clone)]
pub enum GcTarget {
    Pool(String),
    Allocator(String),
    Global,
}

#[derive(Debug, Clone)]
pub enum GcSchedule {
    Interval(Duration),
    Threshold(f64), // Percentage
    Manual,
}

#[derive(Debug, Clone)]
pub struct GcStatistics {
    pub total_runs: u64,
    pub total_time_ms: u64,
    pub bytes_collected: u64,
    pub average_duration_ms: f64,
    pub last_run: Option<Instant>,
}

impl GarbageCollectionScheduler {
    pub fn new() -> Self {
        GarbageCollectionScheduler {
            gc_tasks: Arc::new(RwLock::new(Vec::new())),
            statistics: Arc::new(Mutex::new(GcStatistics {
                total_runs: 0,
                total_time_ms: 0,
                bytes_collected: 0,
                average_duration_ms: 0.0,
                last_run: None,
            })),
        }
    }
    
    pub async fn schedule_gc_task(&self, task: GcTask) {
        let mut tasks = self.gc_tasks.write().await;
        tasks.push(task);
        
        // Sort by next run time
        tasks.sort_by(|a, b| a.next_run.cmp(&b.next_run));
    }
    
    pub async fn run_gc_cycle(&self) -> Result<GcResult> {
        let gc_start = Instant::now();
        let mut bytes_collected = 0;
        let mut tasks_run = 0;
        
        // Get tasks that need to run
        let tasks_to_run = {
            let mut tasks = self.gc_tasks.write().await;
            let now = Instant::now();
            let mut ready_tasks = Vec::new();
            
            for task in tasks.iter_mut() {
                if now >= task.next_run {
                    ready_tasks.push(task.clone());
                    task.last_run = Some(now);
                    
                    // Schedule next run
                    task.next_run = match &task.schedule {
                        GcSchedule::Interval(duration) => now + *duration,
                        GcSchedule::Threshold(_) => now + Duration::from_secs(300), // Default 5min
                        GcSchedule::Manual => Instant::now() + Duration::from_secs(u64::MAX), // Far future
                    };
                }
            }
            
            // Re-sort tasks
            tasks.sort_by(|a, b| a.next_run.cmp(&b.next_run));
            
            ready_tasks
        };
        
        // Execute GC tasks
        for task in tasks_to_run {
            match self.execute_gc_task(&task).await {
                Ok(result) => {
                    bytes_collected += result.bytes_collected;
                    tasks_run += 1;
                    
                    tracing::debug!(
                        task = %task.name,
                        bytes_collected = result.bytes_collected,
                        duration_ms = result.duration.as_millis(),
                        "GC task completed"
                    );
                }
                Err(e) => {
                    tracing::error!(
                        task = %task.name,
                        error = %e,
                        "GC task failed"
                    );
                }
            }
        }
        
        let total_duration = gc_start.elapsed();
        
        // Update statistics
        {
            let mut stats = self.statistics.lock().unwrap();
            stats.total_runs += 1;
            stats.total_time_ms += total_duration.as_millis() as u64;
            stats.bytes_collected += bytes_collected;
            stats.average_duration_ms = stats.total_time_ms as f64 / stats.total_runs as f64;
            stats.last_run = Some(gc_start);
        }
        
        Ok(GcResult {
            tasks_executed: tasks_run,
            bytes_collected,
            duration: total_duration,
        })
    }
    
    async fn execute_gc_task(&self, task: &GcTask) -> Result<GcTaskResult> {
        let start_time = Instant::now();
        
        // Simulate GC work - in real implementation, this would
        // perform actual cleanup based on the target
        tokio::time::sleep(Duration::from_millis(10)).await;
        
        let bytes_collected = match &task.target {
            GcTarget::Pool(_) => 1024, // Simulated
            GcTarget::Allocator(_) => 2048, // Simulated
            GcTarget::Global => 4096, // Simulated
        };
        
        Ok(GcTaskResult {
            bytes_collected,
            duration: start_time.elapsed(),
        })
    }
    
    pub async fn get_statistics(&self) -> GcStatistics {
        self.statistics.lock().unwrap().clone()
    }
}

#[derive(Debug, Clone)]
pub struct GcResult {
    pub tasks_executed: usize,
    pub bytes_collected: u64,
    pub duration: Duration,
}

#[derive(Debug, Clone)]
pub struct GcTaskResult {
    pub bytes_collected: u64,
    pub duration: Duration,
}

pub struct MemoryMonitor {
    check_interval: Duration,
    limits: MemoryLimits,
    gc_scheduler: Arc<GarbageCollectionScheduler>,
}

impl MemoryMonitor {
    pub fn new(
        check_interval: Duration,
        limits: MemoryLimits,
        gc_scheduler: Arc<GarbageCollectionScheduler>,
    ) -> Self {
        MemoryMonitor {
            check_interval,
            limits,
            gc_scheduler,
        }
    }
    
    pub async fn start_monitoring(
        &self,
        pools: Arc<RwLock<HashMap<String, MemoryPool>>>,
        metrics_collector: Arc<MemoryMetricsCollector>,
    ) -> Result<()> {
        let check_interval = self.check_interval;
        let limits = self.limits.clone();
        let gc_scheduler = Arc::clone(&self.gc_scheduler);
        
        tokio::spawn(async move {
            let mut interval = tokio::time::interval(check_interval);
            
            loop {
                interval.tick().await;
                
                // Check memory usage
                let current_usage = Self::calculate_memory_usage(&pools).await;
                let usage_percent = (current_usage * 100) / (limits.max_heap_size_mb * 1024 * 1024);
                
                // Record metrics
                metrics_collector.record_usage(current_usage, usage_percent as u8).await;
                
                // Trigger GC if needed
                if usage_percent >= limits.gc_threshold_percent as usize {
                    tracing::info!(
                        usage_percent = usage_percent,
                        threshold = limits.gc_threshold_percent,
                        "Memory usage threshold exceeded, triggering GC"
                    );
                    
                    if let Err(e) = gc_scheduler.run_gc_cycle().await {
                        tracing::error!(error = %e, "GC cycle failed");
                    }
                }
                
                // Emergency cleanup if critically high
                if usage_percent >= limits.emergency_threshold_percent as usize {
                    tracing::warn!(
                        usage_percent = usage_percent,
                        emergency_threshold = limits.emergency_threshold_percent,
                        "Emergency memory threshold exceeded"
                    );
                    
                    // Force cleanup of all pools
                    Self::emergency_cleanup(&pools).await;
                }
            }
        });
        
        Ok(())
    }
    
    async fn calculate_memory_usage(pools: &Arc<RwLock<HashMap<String, MemoryPool>>>) -> usize {
        let pools_guard = pools.read().await;
        pools_guard.values()
            .map(|pool| pool.allocated_blocks.len() * pool.block_size)
            .sum()
    }
    
    async fn emergency_cleanup(pools: &Arc<RwLock<HashMap<String, MemoryPool>>>) {
        let mut pools_guard = pools.write().await;
        for (name, pool) in pools_guard.iter_mut() {
            let before_count = pool.available_blocks.len();
            
            // Keep only most recently accessed blocks
            pool.available_blocks.sort_by(|a, b| b.last_accessed.cmp(&a.last_accessed));
            pool.available_blocks.truncate(pool.initial_capacity / 2);
            
            let after_count = pool.available_blocks.len();
            
            tracing::info!(
                pool = %name,
                before = before_count,
                after = after_count,
                freed = before_count - after_count,
                "Emergency cleanup completed"
            );
        }
    }
}

pub struct MemoryMetricsCollector {
    usage_history: Arc<RwLock<Vec<MemoryUsagePoint>>>,
    max_history: usize,
}

#[derive(Debug, Clone)]
pub struct MemoryUsagePoint {
    pub timestamp: Instant,
    pub usage_bytes: usize,
    pub usage_percent: u8,
}

impl MemoryMetricsCollector {
    pub fn new() -> Self {
        MemoryMetricsCollector {
            usage_history: Arc::new(RwLock::new(Vec::new())),
            max_history: 1000,
        }
    }
    
    pub async fn record_usage(&self, usage_bytes: usize, usage_percent: u8) {
        let mut history = self.usage_history.write().await;
        
        let point = MemoryUsagePoint {
            timestamp: Instant::now(),
            usage_bytes,
            usage_percent,
        };
        
        history.push(point);
        
        // Keep history bounded
        if history.len() > self.max_history {
            history.remove(0);
        }
    }
    
    pub async fn get_usage_history(&self, limit: usize) -> Vec<MemoryUsagePoint> {
        let history = self.usage_history.read().await;
        let start_idx = if history.len() > limit {
            history.len() - limit
        } else {
            0
        };
        history[start_idx..].to_vec()
    }
}

#[derive(thiserror::Error, Debug)]
pub enum MemoryError {
    #[error("Memory pool not found: {pool_name}")]
    PoolNotFound { pool_name: String },
    
    #[error("Pool capacity exceeded: {pool_name} (max: {max_capacity})")]
    PoolCapacityExceeded { pool_name: String, max_capacity: usize },
    
    #[error("Block not in pool: {block_id} in {pool_name}")]
    BlockNotInPool { block_id: String, pool_name: String },
    
    #[error("Allocation failed: {reason}")]
    AllocationFailed { reason: String },
    
    #[error("Memory limit exceeded: {current} > {limit}")]
    MemoryLimitExceeded { current: usize, limit: usize },
}

/// Example pool allocator implementation
pub struct PoolAllocator {
    name: String,
    statistics: Arc<Mutex<AllocationStatistics>>,
}

impl PoolAllocator {
    pub fn new(name: String) -> Self {
        PoolAllocator {
            name,
            statistics: Arc::new(Mutex::new(AllocationStatistics {
                total_allocated: 0,
                total_freed: 0,
                peak_usage: 0,
                active_blocks: 0,
                fragmentation_ratio: 0.0,
            })),
        }
    }
}

#[async_trait::async_trait]
impl MemoryAllocator for PoolAllocator {
    async fn allocate(&self, size: usize) -> Result<MemoryBlock> {
        let mut stats = self.statistics.lock().unwrap();
        stats.total_allocated += size;
        stats.active_blocks += 1;
        
        if stats.total_allocated - stats.total_freed > stats.peak_usage {
            stats.peak_usage = stats.total_allocated - stats.total_freed;
        }
        
        Ok(MemoryBlock {
            id: uuid::Uuid::new_v4().to_string(),
            size,
            aligned: true,
            allocator: self.name.clone(),
            allocated_at: Instant::now(),
            last_accessed: Instant::now(),
        })
    }
    
    async fn deallocate(&self, block: MemoryBlock) -> Result<()> {
        let mut stats = self.statistics.lock().unwrap();
        stats.total_freed += block.size;
        stats.active_blocks = stats.active_blocks.saturating_sub(1);
        
        Ok(())
    }
    
    fn name(&self) -> &str {
        &self.name
    }
    
    fn supports_alignment(&self) -> bool {
        true
    }
    
    fn get_statistics(&self) -> AllocationStatistics {
        self.statistics.lock().unwrap().clone()
    }
}
```

### 6.2 CPU Resource Scheduling and Thread Pool Management

**Advanced Thread Pool and CPU Management:**
```rust
// src/performance/cpu_manager.rs
use std::sync::{Arc, Mutex};
use std::collections::HashMap;
use std::time::{Duration, Instant};
use tokio::sync::{RwLock, mpsc, Semaphore};

pub struct CpuManager {
    thread_pools: Arc<RwLock<HashMap<String, ThreadPool>>>,
    schedulers: Arc<RwLock<HashMap<String, Box<dyn TaskScheduler>>>>,
    resource_monitor: Arc<CpuResourceMonitor>,
    limits: CpuLimits,
    metrics: Arc<CpuMetricsCollector>,
}

#[derive(Debug, Clone)]
pub struct CpuLimits {
    pub max_cpu_percent: u8,
    pub max_threads: usize,
    pub priority_boost_threshold: Duration,
    pub starvation_threshold: Duration,
    pub load_balance_interval: Duration,
}

impl Default for CpuLimits {
    fn default() -> Self {
        CpuLimits {
            max_cpu_percent: 80,
            max_threads: num_cpus::get() * 4,
            priority_boost_threshold: Duration::from_secs(5),
            starvation_threshold: Duration::from_secs(30),
            load_balance_interval: Duration::from_secs(10),
        }
    }
}

pub struct ThreadPool {
    name: String,
    pool_type: PoolType,
    workers: Vec<Worker>,
    task_queue: Arc<TaskQueue>,
    configuration: PoolConfiguration,
    statistics: PoolStatistics,
    semaphore: Arc<Semaphore>,
}

#[derive(Debug, Clone)]
pub enum PoolType {
    Compute,    // CPU-intensive tasks
    Io,         // I/O-bound tasks
    Background, // Low-priority background tasks
    Critical,   // High-priority system tasks
}

#[derive(Debug, Clone)]
pub struct PoolConfiguration {
    pub min_threads: usize,
    pub max_threads: usize,
    pub keep_alive: Duration,
    pub queue_capacity: usize,
    pub priority: ThreadPriority,
    pub affinity_mask: Option<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, PartialOrd)]
pub enum ThreadPriority {
    Low = 1,
    Normal = 2,
    High = 3,
    Critical = 4,
}

#[derive(Debug, Clone)]
pub struct PoolStatistics {
    pub active_threads: usize,
    pub queued_tasks: usize,
    pub completed_tasks: u64,
    pub failed_tasks: u64,
    pub average_queue_time: Duration,
    pub average_execution_time: Duration,
    pub cpu_utilization: f64,
}

#[async_trait::async_trait]
pub trait TaskScheduler: Send + Sync {
    async fn schedule_task(&self, task: Task) -> Result<TaskHandle>;
    async fn cancel_task(&self, handle: TaskHandle) -> Result<()>;
    fn get_queue_depth(&self) -> usize;
    fn get_scheduler_type(&self) -> SchedulerType;
}

#[derive(Debug, Clone)]
pub enum SchedulerType {
    RoundRobin,
    PriorityBased,
    LoadBalancing,
    DeadlineScheduling,
}

pub struct Task {
    pub id: String,
    pub priority: TaskPriority,
    pub deadline: Option<Instant>,
    pub estimated_duration: Option<Duration>,
    pub resource_requirements: ResourceRequirements,
    pub work: Box<dyn TaskWork>,
}

#[derive(Debug, Clone, Copy, PartialEq, PartialOrd)]
pub enum TaskPriority {
    Background = 1,
    Low = 2,
    Normal = 3,
    High = 4,
    Critical = 5,
}

#[derive(Debug, Clone)]
pub struct ResourceRequirements {
    pub cpu_intensive: bool,
    pub memory_mb: Option<usize>,
    pub io_bound: bool,
    pub network_bound: bool,
}

#[async_trait::async_trait]
pub trait TaskWork: Send + Sync {
    async fn execute(&self) -> Result<TaskResult>;
    fn get_description(&self) -> String;
}

#[derive(Debug, Clone)]
pub struct TaskResult {
    pub success: bool,
    pub duration: Duration,
    pub output: Option<String>,
    pub metrics: HashMap<String, f64>,
}

pub struct TaskHandle {
    pub task_id: String,
    pub pool_name: String,
    pub submitted_at: Instant,
    pub cancel_tx: Option<mpsc::UnboundedSender<()>>,
}

impl CpuManager {
    pub fn new(limits: CpuLimits) -> Arc<Self> {
        Arc::new(CpuManager {
            thread_pools: Arc::new(RwLock::new(HashMap::new())),
            schedulers: Arc::new(RwLock::new(HashMap::new())),
            resource_monitor: Arc::new(CpuResourceMonitor::new()),
            limits,
            metrics: Arc::new(CpuMetricsCollector::new()),
        })
    }
    
    pub async fn create_thread_pool(
        &self,
        name: String,
        pool_type: PoolType,
        config: PoolConfiguration,
    ) -> Result<()> {
        // Validate configuration
        if config.min_threads > config.max_threads {
            return Err(CpuError::InvalidConfiguration {
                reason: "min_threads cannot exceed max_threads".to_string(),
            });
        }
        
        if config.max_threads > self.limits.max_threads {
            return Err(CpuError::ResourceLimitExceeded {
                resource: "threads".to_string(),
                requested: config.max_threads,
                limit: self.limits.max_threads,
            });
        }
        
        let task_queue = Arc::new(TaskQueue::new(config.queue_capacity));
        let semaphore = Arc::new(Semaphore::new(config.max_threads));
        
        let pool = ThreadPool {
            name: name.clone(),
            pool_type: pool_type.clone(),
            workers: Vec::new(),
            task_queue: Arc::clone(&task_queue),
            configuration: config.clone(),
            statistics: PoolStatistics {
                active_threads: 0,
                queued_tasks: 0,
                completed_tasks: 0,
                failed_tasks: 0,
                average_queue_time: Duration::from_millis(0),
                average_execution_time: Duration::from_millis(0),
                cpu_utilization: 0.0,
            },
            semaphore,
        };
        
        // Create initial workers
        let mut thread_pool = pool;
        for i in 0..config.min_threads {
            let worker = Worker::new(
                format!("{}_worker_{}", name, i),
                pool_type.clone(),
                config.priority,
                Arc::clone(&task_queue),
                Arc::clone(&thread_pool.semaphore),
            );
            
            worker.start().await?;
            thread_pool.workers.push(worker);
        }
        
        let mut pools = self.thread_pools.write().await;
        pools.insert(name.clone(), thread_pool);
        
        tracing::info!(
            pool = %name,
            pool_type = ?pool_type,
            min_threads = config.min_threads,
            max_threads = config.max_threads,
            "Thread pool created"
        );
        
        Ok(())
    }
    
    pub async fn submit_task(&self, pool_name: &str, task: Task) -> Result<TaskHandle> {
        let pools = self.thread_pools.read().await;
        let pool = pools.get(pool_name)
            .ok_or_else(|| CpuError::PoolNotFound {
                pool_name: pool_name.to_string(),
            })?;
        
        // Check if we need to scale up the pool
        self.check_pool_scaling(pool_name, pool).await?;
        
        // Submit task to queue
        let handle = pool.task_queue.enqueue(task).await?;
        
        // Update metrics
        self.metrics.record_task_submission(pool_name, &handle).await;
        
        Ok(handle)
    }
    
    async fn check_pool_scaling(&self, pool_name: &str, pool: &ThreadPool) -> Result<()> {
        let current_load = pool.task_queue.size().await;
        let active_workers = pool.workers.len();
        
        // Scale up if queue is getting full and we haven't hit max threads
        let scale_up_threshold = (pool.configuration.queue_capacity as f64 * 0.8) as usize;
        
        if current_load > scale_up_threshold && active_workers < pool.configuration.max_threads {
            tracing::info!(
                pool = %pool_name,
                current_load = current_load,
                active_workers = active_workers,
                max_workers = pool.configuration.max_threads,
                "Scaling up thread pool"
            );
            
            self.scale_up_pool(pool_name).await?;
        }
        
        Ok(())
    }
    
    async fn scale_up_pool(&self, pool_name: &str) -> Result<()> {
        let mut pools = self.thread_pools.write().await;
        let pool = pools.get_mut(pool_name)
            .ok_or_else(|| CpuError::PoolNotFound {
                pool_name: pool_name.to_string(),
            })?;
        
        if pool.workers.len() < pool.configuration.max_threads {
            let worker_id = pool.workers.len();
            let worker = Worker::new(
                format!("{}_worker_{}", pool_name, worker_id),
                pool.pool_type.clone(),
                pool.configuration.priority,
                Arc::clone(&pool.task_queue),
                Arc::clone(&pool.semaphore),
            );
            
            worker.start().await?;
            pool.workers.push(worker);
            pool.statistics.active_threads += 1;
            
            tracing::debug!(
                pool = %pool_name,
                worker_count = pool.workers.len(),
                "Worker added to pool"
            );
        }
        
        Ok(())
    }
    
    pub async fn start_load_balancing(&self) -> Result<()> {
        let thread_pools = Arc::clone(&self.thread_pools);
        let metrics = Arc::clone(&self.metrics);
        let interval = self.limits.load_balance_interval;
        
        tokio::spawn(async move {
            let mut interval_timer = tokio::time::interval(interval);
            
            loop {
                interval_timer.tick().await;
                
                if let Err(e) = Self::rebalance_pools(&thread_pools, &metrics).await {
                    tracing::error!(error = %e, "Pool rebalancing failed");
                }
            }
        });
        
        tracing::info!("Load balancing started");
        Ok(())
    }
    
    async fn rebalance_pools(
        pools: &Arc<RwLock<HashMap<String, ThreadPool>>>,
        metrics: &Arc<CpuMetricsCollector>,
    ) -> Result<()> {
        let pools_guard = pools.read().await;
        
        // Calculate load metrics for each pool
        for (name, pool) in pools_guard.iter() {
            let queue_utilization = pool.task_queue.size().await as f64 
                / pool.configuration.queue_capacity as f64;
            
            let thread_utilization = pool.statistics.active_threads as f64 
                / pool.configuration.max_threads as f64;
            
            metrics.record_pool_utilization(
                name,
                queue_utilization,
                thread_utilization,
                pool.statistics.cpu_utilization,
            ).await;
            
            // Check for starvation or overutilization
            if queue_utilization > 0.9 {
                tracing::warn!(
                    pool = %name,
                    queue_utilization = queue_utilization,
                    "Pool queue near capacity"
                );
            }
            
            if thread_utilization > 0.95 {
                tracing::warn!(
                    pool = %name,
                    thread_utilization = thread_utilization,
                    "Pool threads near capacity"
                );
            }
        }
        
        Ok(())
    }
    
    pub async fn get_pool_statistics(&self, pool_name: &str) -> Option<PoolStatistics> {
        let pools = self.thread_pools.read().await;
        pools.get(pool_name).map(|pool| pool.statistics.clone())
    }
    
    pub async fn get_system_cpu_usage(&self) -> Result<CpuUsageStats> {
        self.resource_monitor.get_current_usage().await
    }
}

pub struct Worker {
    name: String,
    pool_type: PoolType,
    priority: ThreadPriority,
    task_queue: Arc<TaskQueue>,
    semaphore: Arc<Semaphore>,
    shutdown_tx: Option<mpsc::UnboundedSender<()>>,
}

impl Worker {
    pub fn new(
        name: String,
        pool_type: PoolType,
        priority: ThreadPriority,
        task_queue: Arc<TaskQueue>,
        semaphore: Arc<Semaphore>,
    ) -> Self {
        Worker {
            name,
            pool_type,
            priority,
            task_queue,
            semaphore,
            shutdown_tx: None,
        }
    }
    
    pub async fn start(&mut self) -> Result<()> {
        let (shutdown_tx, mut shutdown_rx) = mpsc::unbounded_channel();
        self.shutdown_tx = Some(shutdown_tx);
        
        let worker_name = self.name.clone();
        let task_queue = Arc::clone(&self.task_queue);
        let semaphore = Arc::clone(&self.semaphore);
        
        tokio::spawn(async move {
            tracing::debug!(worker = %worker_name, "Worker started");
            
            loop {
                tokio::select! {
                    _ = shutdown_rx.recv() => {
                        tracing::debug!(worker = %worker_name, "Worker shutdown signal received");
                        break;
                    }
                    
                    task_result = task_queue.dequeue() => {
                        match task_result {
                            Ok(task) => {
                                let _permit = match semaphore.acquire().await {
                                    Ok(permit) => permit,
                                    Err(_) => {
                                        tracing::error!(worker = %worker_name, "Failed to acquire semaphore");
                                        continue;
                                    }
                                };
                                
                                let execution_start = Instant::now();
                                
                                match task.work.execute().await {
                                    Ok(result) => {
                                        tracing::debug!(
                                            worker = %worker_name,
                                            task_id = %task.id,
                                            duration = ?execution_start.elapsed(),
                                            "Task completed successfully"
                                        );
                                    }
                                    Err(e) => {
                                        tracing::error!(
                                            worker = %worker_name,
                                            task_id = %task.id,
                                            error = %e,
                                            duration = ?execution_start.elapsed(),
                                            "Task execution failed"
                                        );
                                    }
                                }
                            }
                            Err(e) => {
                                tracing::error!(worker = %worker_name, error = %e, "Failed to dequeue task");
                                tokio::time::sleep(Duration::from_millis(100)).await;
                            }
                        }
                    }
                }
            }
            
            tracing::debug!(worker = %worker_name, "Worker stopped");
        });
        
        Ok(())
    }
    
    pub async fn stop(&mut self) -> Result<()> {
        if let Some(shutdown_tx) = self.shutdown_tx.take() {
            let _ = shutdown_tx.send(());
        }
        Ok(())
    }
}

pub struct TaskQueue {
    queue: Arc<RwLock<std::collections::VecDeque<Task>>>,
    capacity: usize,
    notify_tx: mpsc::UnboundedSender<()>,
    notify_rx: Arc<Mutex<mpsc::UnboundedReceiver<()>>>,
}

impl TaskQueue {
    pub fn new(capacity: usize) -> Self {
        let (notify_tx, notify_rx) = mpsc::unbounded_channel();
        
        TaskQueue {
            queue: Arc::new(RwLock::new(std::collections::VecDeque::new())),
            capacity,
            notify_tx,
            notify_rx: Arc::new(Mutex::new(notify_rx)),
        }
    }
    
    pub async fn enqueue(&self, task: Task) -> Result<TaskHandle> {
        let mut queue = self.queue.write().await;
        
        if queue.len() >= self.capacity {
            return Err(CpuError::QueueFull {
                capacity: self.capacity,
            });
        }
        
        let handle = TaskHandle {
            task_id: task.id.clone(),
            pool_name: "".to_string(), // Will be set by caller
            submitted_at: Instant::now(),
            cancel_tx: None,
        };
        
        queue.push_back(task);
        let _ = self.notify_tx.send(());
        
        Ok(handle)
    }
    
    pub async fn dequeue(&self) -> Result<Task> {
        loop {
            {
                let mut queue = self.queue.write().await;
                if let Some(task) = queue.pop_front() {
                    return Ok(task);
                }
            }
            
            // Wait for notification
            {
                let mut notify_rx = self.notify_rx.lock().unwrap();
                if let Err(_) = notify_rx.recv().await {
                    return Err(CpuError::QueueClosed);
                }
            }
        }
    }
    
    pub async fn size(&self) -> usize {
        let queue = self.queue.read().await;
        queue.len()
    }
}

pub struct CpuResourceMonitor {
    usage_history: Arc<RwLock<Vec<CpuUsagePoint>>>,
    max_history: usize,
}

#[derive(Debug, Clone)]
pub struct CpuUsagePoint {
    pub timestamp: Instant,
    pub overall_percent: f64,
    pub per_core_percent: Vec<f64>,
    pub load_average: f64,
    pub context_switches: u64,
}

#[derive(Debug, Clone)]
pub struct CpuUsageStats {
    pub current: CpuUsagePoint,
    pub average_1min: f64,
    pub average_5min: f64,
    pub peak_usage: f64,
    pub core_count: usize,
}

impl CpuResourceMonitor {
    pub fn new() -> Self {
        CpuResourceMonitor {
            usage_history: Arc::new(RwLock::new(Vec::new())),
            max_history: 300, // 5 minutes at 1s intervals
        }
    }
    
    pub async fn get_current_usage(&self) -> Result<CpuUsageStats> {
        // This would integrate with actual CPU monitoring
        // For now, returning simulated values
        let current = CpuUsagePoint {
            timestamp: Instant::now(),
            overall_percent: 25.0, // Simulated
            per_core_percent: vec![20.0, 30.0, 25.0, 25.0], // Simulated
            load_average: 1.5,
            context_switches: 1000,
        };
        
        let mut history = self.usage_history.write().await;
        history.push(current.clone());
        
        if history.len() > self.max_history {
            history.remove(0);
        }
        
        // Calculate averages
        let recent_1min: Vec<_> = history.iter()
            .rev()
            .take(60)
            .collect();
        
        let recent_5min: Vec<_> = history.iter()
            .rev()
            .take(300)
            .collect();
        
        let average_1min = if !recent_1min.is_empty() {
            recent_1min.iter().map(|p| p.overall_percent).sum::<f64>() / recent_1min.len() as f64
        } else {
            0.0
        };
        
        let average_5min = if !recent_5min.is_empty() {
            recent_5min.iter().map(|p| p.overall_percent).sum::<f64>() / recent_5min.len() as f64
        } else {
            0.0
        };
        
        let peak_usage = history.iter()
            .map(|p| p.overall_percent)
            .fold(0.0, f64::max);
        
        Ok(CpuUsageStats {
            current,
            average_1min,
            average_5min,
            peak_usage,
            core_count: num_cpus::get(),
        })
    }
}

pub struct CpuMetricsCollector {
    pool_metrics: Arc<RwLock<HashMap<String, PoolMetrics>>>,
}

#[derive(Debug, Clone)]
struct PoolMetrics {
    name: String,
    tasks_submitted: u64,
    tasks_completed: u64,
    tasks_failed: u64,
    queue_utilization_history: Vec<f64>,
    thread_utilization_history: Vec<f64>,
    cpu_utilization_history: Vec<f64>,
}

impl CpuMetricsCollector {
    pub fn new() -> Self {
        CpuMetricsCollector {
            pool_metrics: Arc::new(RwLock::new(HashMap::new())),
        }
    }
    
    pub async fn record_task_submission(&self, pool_name: &str, handle: &TaskHandle) {
        let mut metrics = self.pool_metrics.write().await;
        let pool_metrics = metrics.entry(pool_name.to_string())
            .or_insert_with(|| PoolMetrics {
                name: pool_name.to_string(),
                tasks_submitted: 0,
                tasks_completed: 0,
                tasks_failed: 0,
                queue_utilization_history: Vec::new(),
                thread_utilization_history: Vec::new(),
                cpu_utilization_history: Vec::new(),
            });
        
        pool_metrics.tasks_submitted += 1;
    }
    
    pub async fn record_pool_utilization(
        &self,
        pool_name: &str,
        queue_utilization: f64,
        thread_utilization: f64,
        cpu_utilization: f64,
    ) {
        let mut metrics = self.pool_metrics.write().await;
        if let Some(pool_metrics) = metrics.get_mut(pool_name) {
            pool_metrics.queue_utilization_history.push(queue_utilization);
            pool_metrics.thread_utilization_history.push(thread_utilization);
            pool_metrics.cpu_utilization_history.push(cpu_utilization);
            
            // Keep history bounded
            const MAX_HISTORY: usize = 300;
            if pool_metrics.queue_utilization_history.len() > MAX_HISTORY {
                pool_metrics.queue_utilization_history.remove(0);
            }
            if pool_metrics.thread_utilization_history.len() > MAX_HISTORY {
                pool_metrics.thread_utilization_history.remove(0);
            }
            if pool_metrics.cpu_utilization_history.len() > MAX_HISTORY {
                pool_metrics.cpu_utilization_history.remove(0);
            }
        }
    }
}

#[derive(thiserror::Error, Debug)]
pub enum CpuError {
    #[error("Invalid configuration: {reason}")]
    InvalidConfiguration { reason: String },
    
    #[error("Resource limit exceeded: {resource} ({requested} > {limit})")]
    ResourceLimitExceeded { resource: String, requested: usize, limit: usize },
    
    #[error("Thread pool not found: {pool_name}")]
    PoolNotFound { pool_name: String },
    
    #[error("Task queue is full (capacity: {capacity})")]
    QueueFull { capacity: usize },
    
    #[error("Task queue is closed")]
    QueueClosed,
}

// Example task implementation
pub struct ComputeTask {
    pub description: String,
    pub work_fn: Box<dyn Fn() -> Result<String> + Send + Sync>,
}

#[async_trait::async_trait]
impl TaskWork for ComputeTask {
    async fn execute(&self) -> Result<TaskResult> {
        let start_time = Instant::now();
        
        let result = tokio::task::spawn_blocking({
            let work_fn = &self.work_fn;
            move || (work_fn)()
        }).await
            .map_err(|e| CpuError::InvalidConfiguration {
                reason: format!("Task execution failed: {}", e),
            })?;
        
        let duration = start_time.elapsed();
        
        match result {
            Ok(output) => Ok(TaskResult {
                success: true,
                duration,
                output: Some(output),
                metrics: HashMap::new(),
            }),
            Err(e) => Ok(TaskResult {
                success: false,
                duration,
                output: Some(format!("Error: {}", e)),
                metrics: HashMap::new(),
            }),
        }
    }
    
    fn get_description(&self) -> String {
        self.description.clone()
    }
}
```

---

## 7. Testing and Quality Assurance Framework

### 7.1 Dependency Injection for Testability

**Test-Friendly Service Container:**
```rust
// src/testing/mod.rs
use std::sync::Arc;
use std::collections::HashMap;
use crate::bootstrap::ServiceContainer;

pub struct TestServiceContainer {
    base_container: Arc<ServiceContainer>,
    test_overrides: HashMap<std::any::TypeId, Arc<dyn std::any::Any + Send + Sync>>,
    mock_registry: MockRegistry,
}

impl TestServiceContainer {
    pub fn new(base_container: Arc<ServiceContainer>) -> Self {
        TestServiceContainer {
            base_container,
            test_overrides: HashMap::new(),
            mock_registry: MockRegistry::new(),
        }
    }
    
    /// Override a service with a test implementation
    pub fn override_service<T, M>(&mut self, mock: M) 
    where
        T: 'static,
        M: Into<Arc<dyn std::any::Any + Send + Sync>>,
    {
        self.test_overrides.insert(std::any::TypeId::of::<T>(), mock.into());
    }
    
    /// Register a mock for automatic creation
    pub fn register_mock<T>(&mut self, mock: Box<dyn MockFactory<T>>) 
    where
        T: 'static,
    {
        self.mock_registry.register(mock);
    }
    
    /// Create a scoped test container for isolated testing
    pub fn create_test_scope(&self, scope_name: String) -> TestScope {
        TestScope::new(scope_name, self.clone())
    }
}

pub struct TestScope {
    scope_name: String,
    container: TestServiceContainer,
    created_services: Vec<String>,
    cleanup_hooks: Vec<Box<dyn FnOnce() + Send>>,
}

impl TestScope {
    pub fn new(scope_name: String, container: TestServiceContainer) -> Self {
        TestScope {
            scope_name,
            container,
            created_services: Vec::new(),
            cleanup_hooks: Vec::new(),
        }
    }
    
    pub fn add_cleanup_hook<F>(&mut self, hook: F) 
    where
        F: FnOnce() + Send + 'static,
    {
        self.cleanup_hooks.push(Box::new(hook));
    }
    
    pub async fn resolve_service<T>(&mut self) -> Result<Arc<T>>
    where
        T: 'static + Send + Sync,
    {
        // Try test overrides first
        if let Some(service) = self.container.test_overrides.get(&std::any::TypeId::of::<T>()) {
            return service.clone()
                .downcast::<T>()
                .map_err(|_| TestError::ServiceDowncastFailed {
                    type_name: std::any::type_name::<T>().to_string(),
                });
        }
        
        // Try mock registry
        if let Some(mock) = self.container.mock_registry.create_mock::<T>() {
            return Ok(mock);
        }
        
        // Fall back to base container
        self.container.base_container.resolve::<T>().await
            .map_err(|e| TestError::ServiceResolutionFailed {
                type_name: std::any::type_name::<T>().to_string(),
                source: Box::new(e),
            })
    }
}

impl Drop for TestScope {
    fn drop(&mut self) {
        // Execute cleanup hooks
        for hook in self.cleanup_hooks.drain(..) {
            hook();
        }
        
        tracing::debug!(
            scope = %self.scope_name,
            services_created = self.created_services.len(),
            "Test scope cleaned up"
        );
    }
}

pub trait MockFactory<T>: Send + Sync {
    fn create_mock(&self) -> Arc<T>;
    fn mock_type(&self) -> &'static str;
}

pub struct MockRegistry {
    factories: HashMap<std::any::TypeId, Box<dyn std::any::Any + Send + Sync>>,
}

impl MockRegistry {
    pub fn new() -> Self {
        MockRegistry {
            factories: HashMap::new(),
        }
    }
    
    pub fn register<T>(&mut self, factory: Box<dyn MockFactory<T>>) 
    where
        T: 'static,
    {
        self.factories.insert(std::any::TypeId::of::<T>(), Box::new(factory));
    }
    
    pub fn create_mock<T>(&self) -> Option<Arc<T>>
    where
        T: 'static,
    {
        self.factories.get(&std::any::TypeId::of::<T>())
            .and_then(|factory| {
                factory.downcast_ref::<Box<dyn MockFactory<T>>>()
                    .map(|f| f.create_mock())
            })
    }
}
```

### 7.2 Mock Implementations and Test Doubles

**Comprehensive Mock System:**
```rust
// src/testing/mocks.rs
use std::sync::{Arc, Mutex};
use std::collections::HashMap;
use std::time::{Duration, Instant};
use async_trait::async_trait;
use crate::services::{Service, ServiceHealth, ServiceMetrics, HealthStatus};

/// Mock service for testing service interactions
pub struct MockService {
    name: String,
    behavior: Arc<Mutex<MockBehavior>>,
    call_history: Arc<Mutex<Vec<MethodCall>>>,
    health_status: Arc<Mutex<HealthStatus>>,
}

#[derive(Debug, Clone)]
pub struct MockBehavior {
    pub start_delay: Duration,
    pub stop_delay: Duration,
    pub should_fail_start: bool,
    pub should_fail_stop: bool,
    pub should_fail_health_check: bool,
    pub health_check_delay: Duration,
    pub custom_responses: HashMap<String, MockResponse>,
}

#[derive(Debug, Clone)]
pub enum MockResponse {
    Success(serde_json::Value),
    Error(String),
    Delay(Duration),
}

#[derive(Debug, Clone)]
pub struct MethodCall {
    pub method: String,
    pub args: Vec<String>,
    pub timestamp: Instant,
}

impl MockService {
    pub fn new(name: String) -> Self {
        MockService {
            name,
            behavior: Arc::new(Mutex::new(MockBehavior::default())),
            call_history: Arc::new(Mutex::new(Vec::new())),
            health_status: Arc::new(Mutex::new(HealthStatus::Healthy)),
        }
    }
    
    pub fn configure_behavior<F>(&self, configurator: F) 
    where
        F: FnOnce(&mut MockBehavior),
    {
        let mut behavior = self.behavior.lock().unwrap();
        configurator(&mut behavior);
    }
    
    pub fn get_call_history(&self) -> Vec<MethodCall> {
        self.call_history.lock().unwrap().clone()
    }
    
    pub fn get_call_count(&self, method: &str) -> usize {
        self.call_history.lock().unwrap()
            .iter()
            .filter(|call| call.method == method)
            .count()
    }
    
    pub fn was_called(&self, method: &str) -> bool {
        self.get_call_count(method) > 0
    }
    
    pub fn reset_history(&self) {
        self.call_history.lock().unwrap().clear();
    }
    
    fn record_call(&self, method: String, args: Vec<String>) {
        let call = MethodCall {
            method,
            args,
            timestamp: Instant::now(),
        };
        
        self.call_history.lock().unwrap().push(call);
    }
}

impl Default for MockBehavior {
    fn default() -> Self {
        MockBehavior {
            start_delay: Duration::from_millis(0),
            stop_delay: Duration::from_millis(0),
            should_fail_start: false,
            should_fail_stop: false,
            should_fail_health_check: false,
            health_check_delay: Duration::from_millis(0),
            custom_responses: HashMap::new(),
        }
    }
}

#[async_trait]
impl Service for MockService {
    fn name(&self) -> &str {
        &self.name
    }
    
    fn service_type(&self) -> crate::services::ServiceType {
        crate::services::ServiceType::Utility
    }
    
    async fn start(&self) -> crate::error::Result<()> {
        self.record_call("start".to_string(), vec![]);
        
        let behavior = self.behavior.lock().unwrap();
        
        if behavior.start_delay > Duration::from_millis(0) {
            tokio::time::sleep(behavior.start_delay).await;
        }
        
        if behavior.should_fail_start {
            return Err(crate::error::Gibraltar-RailsError::Service {
                service: self.name.clone(),
                message: "Mock service start failure".to_string(),
                error_type: crate::error::ServiceErrorType::StartupFailure,
                context: crate::error_context!(),
            });
        }
        
        *self.health_status.lock().unwrap() = HealthStatus::Healthy;
        Ok(())
    }
    
    async fn stop(&self) -> crate::error::Result<()> {
        self.record_call("stop".to_string(), vec![]);
        
        let behavior = self.behavior.lock().unwrap();
        
        if behavior.stop_delay > Duration::from_millis(0) {
            tokio::time::sleep(behavior.stop_delay).await;
        }
        
        if behavior.should_fail_stop {
            return Err(crate::error::Gibraltar-RailsError::Service {
                service: self.name.clone(),
                message: "Mock service stop failure".to_string(),
                error_type: crate::error::ServiceErrorType::ShutdownFailure,
                context: crate::error_context!(),
            });
        }
        
        *self.health_status.lock().unwrap() = HealthStatus::Stopped;
        Ok(())
    }
    
    async fn health_check(&self) -> ServiceHealth {
        self.record_call("health_check".to_string(), vec![]);
        
        let behavior = self.behavior.lock().unwrap();
        
        if behavior.health_check_delay > Duration::from_millis(0) {
            tokio::time::sleep(behavior.health_check_delay).await;
        }
        
        let status = if behavior.should_fail_health_check {
            HealthStatus::Unhealthy { 
                reason: "Mock health check failure".to_string() 
            }
        } else {
            self.health_status.lock().unwrap().clone()
        };
        
        ServiceHealth {
            status,
            last_check: Instant::now(),
            uptime: Duration::from_secs(60), // Mock uptime
            error_count: 0,
            last_error: None,
            dependencies_healthy: true,
        }
    }
    
    async fn collect_metrics(&self) -> ServiceMetrics {
        self.record_call("collect_metrics".to_string(), vec![]);
        
        ServiceMetrics {
            name: self.name.clone(),
            service_type: crate::services::ServiceType::Utility,
            memory_usage_bytes: 1024 * 1024, // 1MB mock
            cpu_usage_percent: 5.0,
            requests_processed: self.get_call_count("health_check") as u64,
            errors_count: 0,
            average_response_time_ms: 10.0,
            custom_metrics: HashMap::new(),
            timestamp: Instant::now(),
        }
    }
}

/// Mock message bus for testing inter-module communication
pub struct MockMessageBus {
    messages: Arc<Mutex<Vec<MockMessage>>>,
    subscribers: Arc<Mutex<HashMap<String, Vec<String>>>>,
    delivery_behavior: Arc<Mutex<MessageDeliveryBehavior>>,
}

#[derive(Debug, Clone)]
pub struct MockMessage {
    pub id: String,
    pub sender: String,
    pub receiver: Option<String>,
    pub message_type: String,
    pub payload: serde_json::Value,
    pub timestamp: Instant,
    pub delivered: bool,
}

#[derive(Debug, Clone)]
pub struct MessageDeliveryBehavior {
    pub should_fail_delivery: bool,
    pub delivery_delay: Duration,
    pub drop_percentage: f32, // 0.0 to 1.0
}

impl MockMessageBus {
    pub fn new() -> Arc<Self> {
        Arc::new(MockMessageBus {
            messages: Arc::new(Mutex::new(Vec::new())),
            subscribers: Arc::new(Mutex::new(HashMap::new())),
            delivery_behavior: Arc::new(Mutex::new(MessageDeliveryBehavior::default())),
        })
    }
    
    pub fn configure_delivery<F>(&self, configurator: F)
    where
        F: FnOnce(&mut MessageDeliveryBehavior),
    {
        let mut behavior = self.delivery_behavior.lock().unwrap();
        configurator(&mut behavior);
    }
    
    pub fn get_messages(&self) -> Vec<MockMessage> {
        self.messages.lock().unwrap().clone()
    }
    
    pub fn get_messages_for_receiver(&self, receiver: &str) -> Vec<MockMessage> {
        self.messages.lock().unwrap()
            .iter()
            .filter(|msg| msg.receiver.as_ref() == Some(&receiver.to_string()))
            .cloned()
            .collect()
    }
    
    pub fn get_message_count(&self) -> usize {
        self.messages.lock().unwrap().len()
    }
    
    pub fn clear_messages(&self) {
        self.messages.lock().unwrap().clear();
    }
    
    pub async fn publish_mock_message(&self, message: MockMessage) -> Result<()> {
        let behavior = self.delivery_behavior.lock().unwrap().clone();
        
        if behavior.should_fail_delivery {
            return Err(TestError::MessageDeliveryFailed {
                message_id: message.id.clone(),
            });
        }
        
        // Simulate delivery delay
        if behavior.delivery_delay > Duration::from_millis(0) {
            tokio::time::sleep(behavior.delivery_delay).await;
        }
        
        // Simulate message dropping
        if behavior.drop_percentage > 0.0 {
            use rand::Rng;
            let mut rng = rand::thread_rng();
            if rng.gen::<f32>() < behavior.drop_percentage {
                return Ok(()); // Drop the message
            }
        }
        
        let mut messages = self.messages.lock().unwrap();
        messages.push(message);
        
        Ok(())
    }
}

impl Default for MessageDeliveryBehavior {
    fn default() -> Self {
        MessageDeliveryBehavior {
            should_fail_delivery: false,
            delivery_delay: Duration::from_millis(0),
            drop_percentage: 0.0,
        }
    }
}
```

### 7.3 Integration Testing Framework

**End-to-End Testing System:**
```rust
// src/testing/integration.rs
use std::sync::Arc;
use std::time::Duration;
use tokio::time::timeout;
use crate::bootstrap::Application;

pub struct IntegrationTestHarness {
    test_name: String,
    application: Option<Application>,
    test_config: TestConfiguration,
    cleanup_tasks: Vec<Box<dyn FnOnce() + Send>>,
    assertions: Vec<Box<dyn TestAssertion>>,
}

#[derive(Debug, Clone)]
pub struct TestConfiguration {
    pub startup_timeout: Duration,
    pub shutdown_timeout: Duration,
    pub test_timeout: Duration,
    pub resource_limits: TestResourceLimits,
    pub mock_external_services: bool,
    pub enable_telemetry: bool,
}

#[derive(Debug, Clone)]
pub struct TestResourceLimits {
    pub max_memory_mb: usize,
    pub max_cpu_percent: u8,
    pub max_test_duration: Duration,
}

impl Default for TestConfiguration {
    fn default() -> Self {
        TestConfiguration {
            startup_timeout: Duration::from_secs(30),
            shutdown_timeout: Duration::from_secs(10),
            test_timeout: Duration::from_secs(60),
            resource_limits: TestResourceLimits {
                max_memory_mb: 256,
                max_cpu_percent: 50,
                max_test_duration: Duration::from_secs(300),
            },
            mock_external_services: true,
            enable_telemetry: false,
        }
    }
}

pub trait TestAssertion: Send + Sync {
    fn name(&self) -> &str;
    fn assert(&self, context: &TestContext) -> Result<(), AssertionError>;
}

#[derive(Debug)]
pub struct TestContext {
    pub test_name: String,
    pub application: Arc<Application>,
    pub start_time: std::time::Instant,
    pub metrics: TestMetrics,
}

#[derive(Debug, Default)]
pub struct TestMetrics {
    pub memory_peak_mb: usize,
    pub cpu_peak_percent: u8,
    pub messages_processed: u64,
    pub errors_encountered: u64,
    pub test_duration: Duration,
}

impl IntegrationTestHarness {
    pub fn new(test_name: String) -> Self {
        IntegrationTestHarness {
            test_name,
            application: None,
            test_config: TestConfiguration::default(),
            cleanup_tasks: Vec::new(),
            assertions: Vec::new(),
        }
    }
    
    pub fn with_config(mut self, config: TestConfiguration) -> Self {
        self.test_config = config;
        self
    }
    
    pub fn add_assertion<A>(mut self, assertion: A) -> Self 
    where
        A: TestAssertion + 'static,
    {
        self.assertions.push(Box::new(assertion));
        self
    }
    
    pub fn add_cleanup_task<F>(mut self, task: F) -> Self
    where
        F: FnOnce() + Send + 'static,
    {
        self.cleanup_tasks.push(Box::new(task));
        self
    }
    
    pub async fn setup_application(&mut self) -> Result<(), TestError> {
        let app_builder = crate::bootstrap::ApplicationBuilder::new()
            .with_test_configuration()
            .with_mock_services(self.test_config.mock_external_services)
            .with_resource_limits(self.test_config.resource_limits.clone());
        
        self.application = Some(app_builder.build().await.map_err(|e| {
            TestError::ApplicationSetupFailed {
                test_name: self.test_name.clone(),
                source: Box::new(e),
            }
        })?);
        
        Ok(())
    }
    
    pub async fn run_test<F, Fut>(&mut self, test_fn: F) -> TestResult
    where
        F: FnOnce(TestContext) -> Fut,
        Fut: std::future::Future<Output = Result<(), TestError>>,
    {
        let test_start = std::time::Instant::now();
        
        // Setup application
        if let Err(e) = self.setup_application().await {
            return TestResult::failed(self.test_name.clone(), e.to_string());
        }
        
        let app = self.application.as_ref().unwrap();
        
        // Start application with timeout
        let startup_result = timeout(
            self.test_config.startup_timeout,
            app.start()
        ).await;
        
        if let Err(_) = startup_result {
            return TestResult::failed(
                self.test_name.clone(),
                "Application startup timeout".to_string(),
            );
        }
        
        if let Err(e) = startup_result.unwrap() {
            return TestResult::failed(
                self.test_name.clone(),
                format!("Application startup failed: {}", e),
            );
        }
        
        // Create test context
        let context = TestContext {
            test_name: self.test_name.clone(),
            application: Arc::new(app.clone()),
            start_time: test_start,
            metrics: TestMetrics::default(),
        };
        
        // Run the actual test with timeout
        let test_result = timeout(
            self.test_config.test_timeout,
            test_fn(context.clone())
        ).await;
        
        // Collect metrics
        let mut final_metrics = self.collect_test_metrics(&context).await;
        final_metrics.test_duration = test_start.elapsed();
        
        // Check test result
        let test_outcome = match test_result {
            Ok(Ok(())) => {
                // Run assertions
                self.run_assertions(&context).await
            }
            Ok(Err(e)) => TestResult::failed(self.test_name.clone(), e.to_string()),
            Err(_) => TestResult::failed(
                self.test_name.clone(),
                "Test execution timeout".to_string(),
            ),
        };
        
        // Shutdown application
        let shutdown_result = timeout(
            self.test_config.shutdown_timeout,
            app.shutdown()
        ).await;
        
        if let Err(_) = shutdown_result {
            tracing::warn!(
                test = %self.test_name,
                "Application shutdown timeout during test cleanup"
            );
        }
        
        // Run cleanup tasks
        self.run_cleanup_tasks();
        
        test_outcome.with_metrics(final_metrics)
    }
    
    async fn run_assertions(&self, context: &TestContext) -> TestResult {
        let mut failed_assertions = Vec::new();
        
        for assertion in &self.assertions {
            if let Err(e) = assertion.assert(context) {
                failed_assertions.push(format!("{}: {}", assertion.name(), e));
            }
        }
        
        if failed_assertions.is_empty() {
            TestResult::passed(self.test_name.clone())
        } else {
            TestResult::failed(
                self.test_name.clone(),
                format!("Assertions failed: {}", failed_assertions.join(", ")),
            )
        }
    }
    
    async fn collect_test_metrics(&self, context: &TestContext) -> TestMetrics {
        // In a real implementation, this would collect actual metrics
        // from the resource manager and other monitoring systems
        TestMetrics {
            memory_peak_mb: 50, // Mock value
            cpu_peak_percent: 25, // Mock value
            messages_processed: 100, // Mock value
            errors_encountered: 0,
            test_duration: context.start_time.elapsed(),
        }
    }
    
    fn run_cleanup_tasks(&mut self) {
        for task in self.cleanup_tasks.drain(..) {
            task();
        }
    }
}

#[derive(Debug)]
pub struct TestResult {
    pub test_name: String,
    pub success: bool,
    pub error_message: Option<String>,
    pub metrics: Option<TestMetrics>,
    pub duration: Duration,
}

impl TestResult {
    pub fn passed(test_name: String) -> Self {
        TestResult {
            test_name,
            success: true,
            error_message: None,
            metrics: None,
            duration: Duration::from_secs(0),
        }
    }
    
    pub fn failed(test_name: String, error: String) -> Self {
        TestResult {
            test_name,
            success: false,
            error_message: Some(error),
            metrics: None,
            duration: Duration::from_secs(0),
        }
    }
    
    pub fn with_metrics(mut self, metrics: TestMetrics) -> Self {
        self.duration = metrics.test_duration;
        self.metrics = Some(metrics);
        self
    }
}

/// Example test assertions
pub struct ServiceHealthAssertion {
    service_name: String,
    expected_status: HealthStatus,
}

impl ServiceHealthAssertion {
    pub fn new(service_name: String, expected_status: HealthStatus) -> Self {
        ServiceHealthAssertion {
            service_name,
            expected_status,
        }
    }
}

impl TestAssertion for ServiceHealthAssertion {
    fn name(&self) -> &str {
        "ServiceHealth"
    }
    
    fn assert(&self, context: &TestContext) -> Result<(), AssertionError> {
        // In a real implementation, this would check the actual service health
        Ok(())
    }
}

pub struct MessageProcessingAssertion {
    expected_message_count: u64,
    timeout: Duration,
}

impl MessageProcessingAssertion {
    pub fn new(expected_count: u64, timeout: Duration) -> Self {
        MessageProcessingAssertion {
            expected_message_count: expected_count,
            timeout,
        }
    }
}

impl TestAssertion for MessageProcessingAssertion {
    fn name(&self) -> &str {
        "MessageProcessing"
    }
    
    fn assert(&self, context: &TestContext) -> Result<(), AssertionError> {
        if let Some(metrics) = &context.metrics {
            if metrics.messages_processed >= self.expected_message_count {
                Ok(())
            } else {
                Err(AssertionError::new(format!(
                    "Expected {} messages, but only {} were processed",
                    self.expected_message_count,
                    metrics.messages_processed
                )))
            }
        } else {
            Err(AssertionError::new("No metrics available".to_string()))
        }
    }
}

#[derive(Debug)]
pub struct AssertionError {
    message: String,
}

impl AssertionError {
    pub fn new(message: String) -> Self {
        AssertionError { message }
    }
}

impl std::fmt::Display for AssertionError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.message)
    }
}

impl std::error::Error for AssertionError {}

#[derive(thiserror::Error, Debug)]
pub enum TestError {
    #[error("Application setup failed for test '{test_name}': {source}")]
    ApplicationSetupFailed {
        test_name: String,
        #[source]
        source: Box<dyn std::error::Error + Send + Sync>,
    },
    
    #[error("Service downcast failed for type '{type_name}'")]
    ServiceDowncastFailed {
        type_name: String,
    },
    
    #[error("Service resolution failed for type '{type_name}': {source}")]
    ServiceResolutionFailed {
        type_name: String,
        #[source]
        source: Box<dyn std::error::Error + Send + Sync>,
    },
    
    #[error("Message delivery failed for message '{message_id}'")]
    MessageDeliveryFailed {
        message_id: String,
    },
}

/// Test runner for executing multiple integration tests
pub struct TestRunner {
    tests: Vec<Box<dyn IntegrationTest>>,
    config: TestRunnerConfig,
}

#[derive(Debug, Clone)]
pub struct TestRunnerConfig {
    pub parallel_execution: bool,
    pub max_concurrent_tests: usize,
    pub stop_on_first_failure: bool,
    pub generate_report: bool,
}

pub trait IntegrationTest: Send + Sync {
    fn name(&self) -> &str;
    fn run(&self) -> std::pin::Pin<Box<dyn std::future::Future<Output = TestResult> + Send + '_>>;
    fn setup(&self) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<(), TestError>> + Send + '_>> {
        Box::pin(async { Ok(()) })
    }
    fn teardown(&self) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<(), TestError>> + Send + '_>> {
        Box::pin(async { Ok(()) })
    }
}

impl TestRunner {
    pub fn new(config: TestRunnerConfig) -> Self {
        TestRunner {
            tests: Vec::new(),
            config,
        }
    }
    
    pub fn add_test<T>(mut self, test: T) -> Self 
    where
        T: IntegrationTest + 'static,
    {
        self.tests.push(Box::new(test));
        self
    }
    
    pub async fn run_all_tests(&self) -> TestSuite {
        let mut results = Vec::new();
        let start_time = std::time::Instant::now();
        
        if self.config.parallel_execution {
            results = self.run_tests_parallel().await;
        } else {
            results = self.run_tests_sequential().await;
        }
        
        TestSuite {
            total_tests: self.tests.len(),
            passed_tests: results.iter().filter(|r| r.success).count(),
            failed_tests: results.iter().filter(|r| !r.success).count(),
            results,
            total_duration: start_time.elapsed(),
        }
    }
    
    async fn run_tests_sequential(&self) -> Vec<TestResult> {
        let mut results = Vec::new();
        
        for test in &self.tests {
            tracing::info!(test_name = %test.name(), "Running test");
            
            if let Err(e) = test.setup().await {
                results.push(TestResult::failed(
                    test.name().to_string(),
                    format!("Setup failed: {}", e),
                ));
                continue;
            }
            
            let result = test.run().await;
            
            if let Err(e) = test.teardown().await {
                tracing::warn!(
                    test_name = %test.name(),
                    error = %e,
                    "Test teardown failed"
                );
            }
            
            let success = result.success;
            results.push(result);
            
            if !success && self.config.stop_on_first_failure {
                break;
            }
        }
        
        results
    }
    
    async fn run_tests_parallel(&self) -> Vec<TestResult> {
        use futures::stream::{FuturesUnordered, StreamExt};
        
        let mut futures = FuturesUnordered::new();
        
        for test in &self.tests {
            let test_future = async move {
                if let Err(e) = test.setup().await {
                    return TestResult::failed(
                        test.name().to_string(),
                        format!("Setup failed: {}", e),
                    );
                }
                
                let result = test.run().await;
                
                if let Err(e) = test.teardown().await {
                    tracing::warn!(
                        test_name = %test.name(),
                        error = %e,
                        "Test teardown failed"
                    );
                }
                
                result
            };
            
            futures.push(test_future);
        }
        
        let mut results = Vec::new();
        while let Some(result) = futures.next().await {
            results.push(result);
        }
        
        results
    }
}

#[derive(Debug)]
pub struct TestSuite {
    pub total_tests: usize,
    pub passed_tests: usize,
    pub failed_tests: usize,
    pub results: Vec<TestResult>,
    pub total_duration: Duration,
}

impl TestSuite {
    pub fn success_rate(&self) -> f64 {
        if self.total_tests == 0 {
            0.0
        } else {
            self.passed_tests as f64 / self.total_tests as f64
        }
    }
    
    pub fn generate_report(&self) -> String {
        let mut report = String::new();
        
        report.push_str(&format!("Test Suite Report\n"));
        report.push_str(&format!("================\n"));
        report.push_str(&format!("Total tests: {}\n", self.total_tests));
        report.push_str(&format!("Passed: {}\n", self.passed_tests));
        report.push_str(&format!("Failed: {}\n", self.failed_tests));
        report.push_str(&format!("Success rate: {:.2}%\n", self.success_rate() * 100.0));
        report.push_str(&format!("Total duration: {:?}\n\n", self.total_duration));
        
        for result in &self.results {
            report.push_str(&format!(
                "{}: {} ({:?})\n",
                result.test_name,
                if result.success { "PASS" } else { "FAIL" },
                result.duration
            ));
            
            if let Some(ref error) = result.error_message {
                report.push_str(&format!("  Error: {}\n", error));
            }
            
            if let Some(ref metrics) = result.metrics {
                report.push_str(&format!(
                    "  Memory: {}MB, CPU: {}%, Messages: {}\n",
                    metrics.memory_peak_mb,
                    metrics.cpu_peak_percent,
                    metrics.messages_processed
                ));
            }
            
            report.push_str("\n");
        }
        
        report
    }
}
```

---

## 8. Implementation Roadmap

### 8.1 Development Phases and Timeline

**Phase 1: Foundation (Weeks 1-3)**
- **Week 1**: Project setup, dependency management, basic error types
- **Week 2**: Service container, dependency injection, basic module traits
- **Week 3**: Configuration system, logging infrastructure, basic testing framework

**Phase 2: Core Services (Weeks 4-6)**
- **Week 4**: Service manager, health monitoring, basic lifecycle management
- **Week 5**: Message bus, inter-module communication, resource management basics
- **Week 6**: Error handling, circuit breakers, basic fault tolerance

**Phase 3: Business Logic (Weeks 7-10)**
- **Week 7**: Streaming module, file watching, JSONL processing
- **Week 8**: Pattern detection module, rule engine, warning generation
- **Week 9**: Hook integration, Claude Code communication, IPC
- **Week 10**: CLI interface, command handlers, status reporting

**Phase 4: Performance & Reliability (Weeks 11-13)**
- **Week 11**: Memory management, garbage collection, resource pools
- **Week 12**: CPU scheduling, thread pools, load balancing
- **Week 13**: Performance optimization, monitoring, metrics collection

**Phase 5: Testing & Quality (Weeks 14-16)**
- **Week 14**: Unit tests, mock implementations, test doubles
- **Week 15**: Integration tests, end-to-end testing, test harness
- **Week 16**: Performance testing, stress testing, benchmarking

**Phase 6: Documentation & Deployment (Weeks 17-18)**
- **Week 17**: API documentation, user guides, deployment scripts
- **Week 18**: Package building, distribution, final testing

### 8.2 Key Milestones and Deliverables

**Milestone 1: Bootstrap Architecture (Week 3)**
- ✅ Service container with dependency injection
- ✅ Configuration loading and validation
- ✅ Structured logging system
- ✅ Basic error handling framework

**Milestone 2: Service Infrastructure (Week 6)**
- ✅ Service lifecycle management
- ✅ Health monitoring and metrics
- ✅ Inter-service communication
- ✅ Resource management basics

**Milestone 3: Core Functionality (Week 10)**
- ✅ Real-time file monitoring
- ✅ Pattern detection engine
- ✅ Warning generation system
- ✅ CLI interface and commands

**Milestone 4: Production Readiness (Week 16)**
- ✅ Performance optimization
- ✅ Comprehensive testing
- ✅ Monitoring and observability
- ✅ Documentation and deployment

### 8.3 Success Criteria

**Performance Targets:**
- Startup time: < 2 seconds
- Memory usage: < 50MB baseline, < 512MB peak
- CPU usage: < 5% idle, < 50% active
- File processing latency: < 100ms
- Warning delivery time: < 30 seconds

**Reliability Targets:**
- Uptime: > 99.9% (excluding planned maintenance)
- Error rate: < 0.1% of operations
- Recovery time: < 30 seconds for service failures
- Data integrity: 100% (no lost warnings)

**Quality Targets:**
- Code coverage: > 90%
- Integration test coverage: > 80%
- Performance test coverage: 100% of critical paths
- Documentation coverage: 100% of public APIs

## Conclusion

This comprehensive architectural specification provides a robust foundation for implementing Gibraltar-Rails with production-ready quality, performance, and maintainability. The modular design enables independent development and testing of components while ensuring system cohesion through well-defined interfaces and communication patterns.

The architecture emphasizes:

1. **Modularity**: Clean separation of concerns with trait-based interfaces
2. **Testability**: Comprehensive mocking and testing framework
3. **Performance**: Efficient resource management and async processing
4. **Reliability**: Fault tolerance, error handling, and recovery mechanisms
5. **Observability**: Extensive logging, metrics, and health monitoring
6. **Maintainability**: Clear structure, documentation, and extensibility

This design provides a solid roadmap for building a production-quality monitoring service that can effectively detect Claude Code hallucination patterns while maintaining excellent performance and reliability characteristics.