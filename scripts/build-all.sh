#!/bin/bash
#
# Cross-Platform Build Script for Gibraltar-Rails
# 
# Builds Gibraltar-Rails binaries for all supported platforms and creates
# a releases directory with properly named binaries ready for distribution.
#
# Usage:
#   ./scripts/build-all.sh
#

set -e

# Colors for output
GREEN='\033[0;32m'
BLUE='\033[0;34m'
YELLOW='\033[1;33m'
NC='\033[0m'

info() {
    echo -e "${BLUE}ℹ${NC} $1"
}

success() {
    echo -e "${GREEN}✅${NC} $1"
}

warn() {
    echo -e "${YELLOW}⚠${NC} $1"
}

# Build targets
TARGETS=(
    "x86_64-unknown-linux-gnu"
    "x86_64-apple-darwin"
    "aarch64-apple-darwin"
    "x86_64-pc-windows-msvc"
)

# Extract version from Cargo.toml
VERSION=$(grep '^version = ' Cargo.toml | sed 's/version = "\(.*\)"/\1/')

echo "🔨 Gibraltar-Rails Cross-Platform Build"
echo "=================================="
echo "Version: $VERSION"
echo ""

# Create releases directory
RELEASES_DIR="releases"
rm -rf "$RELEASES_DIR"
mkdir -p "$RELEASES_DIR"

info "Building for ${#TARGETS[@]} platforms..."
echo ""

# Build for each target
for target in "${TARGETS[@]}"; do
    info "Building for $target..."
    
    # Check if target is installed
    if ! rustup target list --installed | grep -q "$target"; then
        info "Installing Rust target: $target"
        rustup target add "$target"
    fi
    
    # Build with optimizations
    if cargo build --release --target "$target" --quiet; then
        # Copy binary with platform-specific name
        if [[ $target == *"windows"* ]]; then
            binary_name="gibraltar-rails-${target}.exe"
            cp "target/$target/release/gibraltar-rails.exe" "$RELEASES_DIR/$binary_name"
        else
            binary_name="gibraltar-rails-${target}"
            cp "target/$target/release/gibraltar-rails" "$RELEASES_DIR/$binary_name"
        fi
        
        # Get file size for verification
        size=$(stat -f%z "$RELEASES_DIR/$binary_name" 2>/dev/null || stat -c%s "$RELEASES_DIR/$binary_name")
        size_mb=$((size / 1024 / 1024))
        
        success "Built $target (${size_mb}MB)"
    else
        warn "Failed to build for $target"
    fi
    
    echo ""
done

echo "📦 Build Summary"
echo "==============="
echo "Release directory: $RELEASES_DIR/"
echo ""

# List all built binaries
if ls "$RELEASES_DIR"/* >/dev/null 2>&1; then
    info "Built binaries:"
    for binary in "$RELEASES_DIR"/*; do
        if [[ -f "$binary" ]]; then
            filename=$(basename "$binary")
            size=$(stat -f%z "$binary" 2>/dev/null || stat -c%s "$binary")
            size_mb=$((size / 1024 / 1024))
            echo "  📄 $filename (${size_mb}MB)"
        fi
    done
else
    warn "No binaries were built successfully"
    exit 1
fi

echo ""
success "All builds completed!"
echo ""

info "Next steps:"
info "  • Test binaries: ./$RELEASES_DIR/gibraltar-rails-<target> --version"
info "  • Upload to releases: Copy binaries to your distribution server"
info "  • Create GitHub release: Use GitHub CLI or web interface"
echo ""

# Optionally test binaries
if command -v file >/dev/null 2>&1; then
    echo "🔍 Binary Information"
    echo "===================="
    for binary in "$RELEASES_DIR"/*; do
        if [[ -f "$binary" ]]; then
            filename=$(basename "$binary")
            file_info=$(file "$binary")
            echo "  $filename: $file_info"
        fi
    done
    echo ""
fi