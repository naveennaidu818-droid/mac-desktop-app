#!/usr/bin/env bash
set -euo pipefail

# Build VitelGlobal Desktop for macOS.
# Usage:
#   ./scripts/build-macos.sh direct     # Universal .app + .dmg with Developer ID + updater
#   ./scripts/build-macos.sh appstore   # Universal .app + .pkg for Mac App Store (no updater)

MODE="${1:-direct}"
REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$REPO_ROOT"

for cmd in rustc cargo node npm xcrun; do
  if ! command -v "$cmd" >/dev/null 2>&1; then
    echo "Error: '$cmd' is required. See docs/MACOS-BUILD.md." >&2
    exit 1
  fi
done

rustup target add aarch64-apple-darwin x86_64-apple-darwin

if [ ! -d "node_modules" ]; then
  npm ci
fi

# Generate icon.icns from 1024x1024 source if present and icns missing
if [ ! -f "src-tauri/icons/icon.icns" ] && [ -f "src-tauri/icons/app-icon.png" ]; then
  npx tauri icon src-tauri/icons/app-icon.png
fi

if [ "$MODE" = "direct" ]; then
  echo "Building macOS Direct Distribution (Universal .app + .dmg)..."
  cargo test --manifest-path src-tauri/Cargo.toml
  npx tauri build --target universal-apple-darwin --bundles app,dmg
elif [ "$MODE" = "appstore" ]; then
  echo "Building macOS App Store Distribution (Universal .app, updater disabled, App Sandbox enabled)..."
  cargo test --manifest-path src-tauri/Cargo.toml --no-default-features --features appstore
  npx tauri build \
    --target universal-apple-darwin \
    --bundles app \
    --config src-tauri/tauri.appstore.conf.json \
    -- --no-default-features --features appstore
else
  echo "Unknown mode '$MODE'. Use 'direct' or 'appstore'." >&2
  exit 1
fi
