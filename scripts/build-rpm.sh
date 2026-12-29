#!/usr/bin/env bash
set -euo pipefail

# Build a native Fedora RPM using cargo-generate-rpm.
ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT_DIR"

if ! command -v cargo-generate-rpm >/dev/null 2>&1; then
    echo "error: cargo-generate-rpm is not installed." >&2
    echo "Install it with: cargo install cargo-generate-rpm" >&2
    exit 1
fi

echo "==> Building release binary..."
cargo build --release

echo "==> Stripping binary..."
strip -s target/release/triphylite

echo "==> Generating RPM into target/generate-rpm/..."
cargo generate-rpm

echo
echo "RPM built successfully:"
ls -lh target/generate-rpm/*.rpm
echo
echo "Install with: sudo dnf install ~/triphylite/target/generate-rpm/triphylite-*.rpm"
