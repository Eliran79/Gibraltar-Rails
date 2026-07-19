#!/bin/bash
#
# Gibraltar-Rails Installation Script
# 
# This script automatically detects your platform and installs the appropriate
# Gibraltar-Rails binary with minimal friction.
#
# Usage:
#   curl -sSL https://releases.gibraltar-rails.dev/install.sh | sh
#   # or
#   curl -sSL https://github.com/guard8ai/gibraltar-rails/releases/latest/download/install.sh | sh
#

set -e

# Configuration
GITHUB_REPO="guard8ai/gibraltar-rails"
BINARY_NAME="gibraltar-rails"

# Colors for output
RED='\033[0;31m'
GREEN='\033[0;32m'
YELLOW='\033[1;33m'
BLUE='\033[0;34m'
NC='\033[0m' # No Color

# Logging functions
info() {
    echo -e "${BLUE}ℹ${NC} $1"
}

success() {
    echo -e "${GREEN}✅${NC} $1"
}

warn() {
    echo -e "${YELLOW}⚠${NC} $1"
}

error() {
    echo -e "${RED}❌${NC} $1" >&2
}

fatal() {
    error "$1"
    exit 1
}

# Platform detection
detect_platform() {
    local os=$(uname -s | tr '[:upper:]' '[:lower:]')
    local arch=$(uname -m)
    
    case "$os" in
        linux*)
            OS="linux"
            ;;
        darwin*)
            OS="darwin"
            ;;
        mingw*|msys*|cygwin*)
            OS="windows"
            ;;
        *)
            fatal "Unsupported operating system: $os"
            ;;
    esac
    
    case "$arch" in
        x86_64|amd64)
            ARCH="x86_64"
            ;;
        aarch64|arm64)
            ARCH="aarch64"
            ;;
        *)
            fatal "Unsupported architecture: $arch"
            ;;
    esac
    
    # Special handling for macOS ARM
    if [[ "$OS" == "darwin" && "$ARCH" == "aarch64" ]]; then
        TARGET="aarch64-apple-darwin"
    elif [[ "$OS" == "darwin" ]]; then
        TARGET="x86_64-apple-darwin"
    elif [[ "$OS" == "linux" ]]; then
        TARGET="x86_64-unknown-linux-gnu"
    elif [[ "$OS" == "windows" ]]; then
        TARGET="x86_64-pc-windows-msvc"
    fi
    
    info "Detected platform: $OS $ARCH ($TARGET)"
}

# Check if command exists
has_command() {
    command -v "$1" >/dev/null 2>&1
}

# Get latest release version from GitHub
get_latest_version() {
    if has_command curl; then
        VERSION=$(curl -s "https://api.github.com/repos/$GITHUB_REPO/releases/latest" | grep '"tag_name"' | cut -d'"' -f4)
    elif has_command wget; then
        VERSION=$(wget -qO- "https://api.github.com/repos/$GITHUB_REPO/releases/latest" | grep '"tag_name"' | cut -d'"' -f4)
    else
        fatal "Neither curl nor wget found. Please install one of them."
    fi
    
    if [[ -z "$VERSION" ]]; then
        fatal "Failed to get latest version from GitHub"
    fi
    
    info "Latest version: $VERSION"
}

# Determine installation directory
get_install_dir() {
    if [[ "$OS" == "windows" ]]; then
        INSTALL_DIR="$USERPROFILE/.local/bin"
        BINARY_PATH="$INSTALL_DIR/gibraltar-rails.exe"
    else
        # Try standard locations in order of preference
        if [[ -w "/usr/local/bin" ]]; then
            INSTALL_DIR="/usr/local/bin"
        elif [[ -w "$HOME/.local/bin" ]]; then
            INSTALL_DIR="$HOME/.local/bin"
        else
            INSTALL_DIR="$HOME/.local/bin"
            warn "Creating $INSTALL_DIR (may need to add to PATH)"
        fi
        BINARY_PATH="$INSTALL_DIR/gibraltar-rails"
    fi
    
    info "Installing to: $BINARY_PATH"
}

# Create installation directory if needed
ensure_install_dir() {
    if [[ ! -d "$INSTALL_DIR" ]]; then
        info "Creating installation directory: $INSTALL_DIR"
        mkdir -p "$INSTALL_DIR" || fatal "Failed to create installation directory"
    fi
}

# Download binary
download_binary() {
    local download_url
    local temp_file
    
    if [[ "$OS" == "windows" ]]; then
        download_url="https://github.com/$GITHUB_REPO/releases/download/$VERSION/gibraltar-rails-$TARGET.exe"
        temp_file="/tmp/gibraltar-rails.exe"
    else
        download_url="https://github.com/$GITHUB_REPO/releases/download/$VERSION/gibraltar-rails-$TARGET"
        temp_file="/tmp/gibraltar-rails"
    fi
    
    info "Downloading from: $download_url"
    
    if has_command curl; then
        curl -L "$download_url" -o "$temp_file" || fatal "Download failed"
    elif has_command wget; then
        wget "$download_url" -O "$temp_file" || fatal "Download failed"
    else
        fatal "Neither curl nor wget found"
    fi
    
    # Verify download
    if [[ ! -f "$temp_file" ]]; then
        fatal "Download failed - file not found"
    fi
    
    # Move to final location
    mv "$temp_file" "$BINARY_PATH" || fatal "Failed to install binary"
    chmod +x "$BINARY_PATH" || true
    
    success "Binary installed to $BINARY_PATH"
}

# Verify installation
verify_installation() {
    if [[ ! -x "$BINARY_PATH" ]]; then
        fatal "Binary is not executable at $BINARY_PATH"
    fi
    
    # Test binary execution
    local version_output
    if version_output=$("$BINARY_PATH" --version 2>/dev/null); then
        success "Installation verified: $version_output"
    else
        fatal "Binary test failed - installation may be corrupted"
    fi
}

# Check PATH
check_path() {
    if [[ ":$PATH:" != *":$INSTALL_DIR:"* ]]; then
        warn "$INSTALL_DIR is not in your PATH"
        info "Add this line to your shell profile (.bashrc, .zshrc, etc.):"
        info "  export PATH=\"$INSTALL_DIR:\$PATH\""
    fi
}

# Run initial setup
run_setup() {
    info "Running initial setup..."
    if "$BINARY_PATH" init; then
        success "Gibraltar-Rails setup completed!"
    else
        warn "Setup failed - you may need to run 'gibraltar-rails init' manually"
    fi
}

# Check for existing installation
check_existing() {
    if [[ -f "$BINARY_PATH" ]]; then
        warn "Existing installation found at $BINARY_PATH"
        info "This will overwrite the existing installation"
    fi
}

# Main installation function
main() {
    echo "🚀 Gibraltar-Rails Installation Script"
    echo "================================="
    echo ""
    
    # Detect platform and get version
    detect_platform
    get_latest_version
    get_install_dir
    
    # Check for existing installation
    check_existing
    
    # Install
    ensure_install_dir
    download_binary
    verify_installation
    check_path
    
    echo ""
    echo "🎉 Installation completed successfully!"
    echo ""
    info "Next steps:"
    info "  1. Ensure $INSTALL_DIR is in your PATH"
    info "  2. Gibraltar-Rails will automatically monitor your Claude Code sessions"
    info "  3. Use 'gibraltar-rails status' to check monitoring status"
    info "  4. Use '/gibraltar-rails' command in Claude Code for status"
    echo ""
    
    # Run setup if Claude Code is available
    if has_command claude-code || has_command claude; then
        run_setup
    else
        warn "Claude Code not found in PATH"
        info "Install Claude Code first, then run: gibraltar-rails init"
    fi
}

# Error handling
trap 'fatal "Installation interrupted"' INT TERM

# Run main function
main "$@"