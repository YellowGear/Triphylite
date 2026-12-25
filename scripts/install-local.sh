#!/usr/bin/env bash
set -euo pipefail

# Build and install Triphylite into the current user's local prefixes.
ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT_DIR"

BIN_DIR="${HOME}/.local/bin"
APP_DIR="${HOME}/.local/share/applications"
ICON_DIR="${HOME}/.local/share/icons/hicolor/scalable/apps"

echo "==> Building release binary..."
cargo build --release

echo "==> Installing binary to ${BIN_DIR}"
install -Dm755 target/release/triphylite "${BIN_DIR}/triphylite"

echo "==> Installing desktop entry to ${APP_DIR}"
install -Dm644 assets/triphylite.desktop "${APP_DIR}/triphylite.desktop"

echo "==> Installing icon to ${ICON_DIR}"
install -Dm644 assets/icons/triphylite.svg "${ICON_DIR}/triphylite.svg"

if command -v update-desktop-database >/dev/null 2>&1; then
    update-desktop-database "${APP_DIR}" >/dev/null 2>&1 || true
fi

if command -v gtk-update-icon-cache >/dev/null 2>&1; then
    gtk-update-icon-cache -f -t "${HOME}/.local/share/icons/hicolor" >/dev/null 2>&1 || true
fi

echo
echo "Triphylite installed."
echo "Make sure ${BIN_DIR} is on your PATH, then launch 'triphylite' or use the app menu."
