#!/bin/bash
# Gibraltar-Rails Installation Script
# Simple, focused installation for a local-first development tool

set -e

# Colors for output
RED='\033[0;31m'
GREEN='\033[0;32m'
YELLOW='\033[1;33m'
NC='\033[0m' # No Color

# Configuration
REPO="guard8ai/gibraltar-rails"
INSTALL_DIR="$HOME/.local/bin"

echo -e "${GREEN}🚀 Gibraltar-Rails Installer${NC}"
echo "Installing Gibraltar-Rails monitoring service for Claude Code"
echo

# Detect platform
OS=$(uname -s | tr '[:upper:]' '[:lower:]')
ARCH=$(uname -m)

case $OS in
    linux)
        BINARY_NAME="gibraltar-rails-linux-x86_64"
        ;;
    darwin)
        if [ "$ARCH" = "arm64" ]; then
            BINARY_NAME="gibraltar-rails-darwin-aarch64"
        else
            BINARY_NAME="gibraltar-rails-darwin-x86_64"
        fi
        ;;
    *)
        echo -e "${RED}❌ Unsupported operating system: $OS${NC}"
        echo "Supported platforms: Linux, macOS"
        exit 1
        ;;
esac

echo -e "📋 Platform: $OS ($ARCH)"

# Create install directory if it doesn't exist
mkdir -p "$INSTALL_DIR"

# Download latest release
echo -e "${YELLOW}📥 Downloading Gibraltar-Rails...${NC}"
DOWNLOAD_URL="https://github.com/$REPO/releases/latest/download/$BINARY_NAME"
TEMP_FILE=$(mktemp)

if command -v curl >/dev/null 2>&1; then
    curl -L "$DOWNLOAD_URL" -o "$TEMP_FILE" --fail --silent --show-error
elif command -v wget >/dev/null 2>&1; then
    wget "$DOWNLOAD_URL" -O "$TEMP_FILE" -q
else
    echo -e "${RED}❌ Neither curl nor wget is available${NC}"
    exit 1
fi

# Install binary
chmod +x "$TEMP_FILE"
mv "$TEMP_FILE" "$INSTALL_DIR/gibraltar-rails"

echo -e "${GREEN}✅ Binary installed to $INSTALL_DIR/gibraltar-rails${NC}"

# Check if install directory is in PATH
if [[ ":$PATH:" != *":$INSTALL_DIR:"* ]]; then
    echo -e "${YELLOW}⚠️  $INSTALL_DIR is not in your PATH${NC}"
    echo "Add this to your shell profile (.bashrc, .zshrc, etc.):"
    echo "export PATH=\"$INSTALL_DIR:\$PATH\""
    echo
fi

# Run first-time setup
echo -e "${YELLOW}🔧 Running initial setup...${NC}"
if "$INSTALL_DIR/gibraltar-rails" setup; then
    echo -e "${GREEN}✅ Setup completed successfully!${NC}"
    echo
    echo -e "${GREEN}🎉 Gibraltar-Rails is ready to use!${NC}"
    echo
    echo "Quick commands:"
    echo "  gibraltar-rails status    - Check monitoring status"
    echo "  gibraltar-rails --help    - Show all commands"
    echo
    echo "Gibraltar-Rails will now automatically monitor your Claude Code sessions"
    echo "and provide non-intrusive warnings for hallucination patterns."
else
    echo -e "${YELLOW}⚠️  Setup completed with warnings${NC}"
    echo "Gibraltar-Rails is installed but may need manual configuration."
    echo "Run 'gibraltar-rails setup' again or check 'gibraltar-rails --help'"
fi