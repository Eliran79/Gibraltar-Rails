# Gibraltar-Rails Makefile
# Simple development and build automation

.PHONY: help build build-release build-all test clean install dev-install

# Default target
help:
	@echo "Gibraltar-Rails Build Automation"
	@echo "============================"
	@echo ""
	@echo "Available targets:"
	@echo "  build         - Build for current platform (debug)"
	@echo "  build-release - Build optimized release for current platform"
	@echo "  build-all     - Build for all supported platforms"
	@echo "  test          - Run tests"
	@echo "  clean         - Clean build artifacts"
	@echo "  install       - Install binary to system"
	@echo "  dev-install   - Install from source for development"
	@echo "  help          - Show this help message"

# Development build (fast, with debug info)
build:
	@echo "🔨 Building Gibraltar-Rails (debug)..."
	cargo build

# Release build for current platform
build-release:
	@echo "🔨 Building Gibraltar-Rails (release)..."
	cargo build --release

# Cross-platform build for all targets
build-all:
	@echo "🔨 Building Gibraltar-Rails for all platforms..."
	./scripts/build-all.sh

# Run tests
test:
	@echo "🧪 Running tests..."
	cargo test

# Clean build artifacts
clean:
	@echo "🧹 Cleaning build artifacts..."
	cargo clean
	rm -rf releases/

# Install binary to system (from release build)
install: build-release
	@echo "📦 Installing Gibraltar-Rails..."
	@if [ -w "/usr/local/bin" ]; then \
		cp target/release/gibraltar-rails /usr/local/bin/; \
		echo "✅ Installed to /usr/local/bin/gibraltar-rails"; \
	elif [ -d "$$HOME/.local/bin" ]; then \
		cp target/release/gibraltar-rails "$$HOME/.local/bin/"; \
		echo "✅ Installed to $$HOME/.local/bin/gibraltar-rails"; \
	else \
		mkdir -p "$$HOME/.local/bin"; \
		cp target/release/gibraltar-rails "$$HOME/.local/bin/"; \
		echo "✅ Installed to $$HOME/.local/bin/gibraltar-rails"; \
		echo "⚠️  Add $$HOME/.local/bin to your PATH if needed"; \
	fi

# Development installation (using cargo install)
dev-install:
	@echo "📦 Installing Gibraltar-Rails from source..."
	cargo install --path .

# Additional development targets
check:
	@echo "🔍 Running cargo check..."
	cargo check

fmt:
	@echo "🎨 Formatting code..."
	cargo fmt

clippy:
	@echo "📎 Running clippy..."
	cargo clippy -- -D warnings

# Quick development cycle
dev: fmt clippy check test
	@echo "✅ Development checks completed"