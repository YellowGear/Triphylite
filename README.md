# Triphylite

**A native, local-first Fedora package manager, Flathub store, and multi-engine download manager — built in Rust with Iced.**

[![Rust](https://img.shields.io/badge/Rust-2024%20Edition-orange?logo=rust&logoColor=white)](https://www.rust-lang.org/)
[![Iced](https://img.shields.io/badge/UI-Iced%200.14-5C6BC0)](https://iced.rs/)
[![License: MIT](https://img.shields.io/badge/License-MIT-yellow.svg)](LICENSE)
[![CI](https://github.com/YOUR_USERNAME/triphylite/actions/workflows/ci.yml/badge.svg)](https://github.com/YOUR_USERNAME/triphylite/actions/workflows/ci.yml)

![Triphylite](docs/screenshot.png)

> **Screenshot placeholder:** drop a screenshot of the app at `docs/screenshot.png` (recommended 1600×1000 or similar 16:10 capture of the main window) to display it here.

---

## Features

- **Flathub App Store** — browse and search Flathub with application icons, descriptions, and one-click install/remove.
- **Parallel Updates** — run DNF5, Flatpak, and firmware updates concurrently, with a dedicated kernel restart banner when a new Linux kernel is installed.
- **DNF5, Flatpak & Copr Management** — inspect packages, search and install/remove/reinstall, manage repositories, and enable or remove Copr projects.
- **Multi-Engine Download Manager** — download files and media with automatic engine selection across `aria2c`, `yt-dlp`, and BitTorrent, with live progress, speed, ETA, and cancellation.
- **Amber Mineral UI** — a crisp native Iced interface with an Obsidian dark base and warm amber accents, plus selectable theme presets.

## Installation

### Fedora (`.rpm` from Releases)

Download the latest RPM from the [Releases](https://github.com/YOUR_USERNAME/triphylite/releases) page, then install it:

```bash
sudo dnf install ./triphylite-*.rpm
```

The RPM recommends optional runtime tools, so it installs cleanly even if some of them are not yet present.

### From Source

Requires a recent Rust toolchain (Rust 2024 edition) and the usual Iced build dependencies on Fedora:

```bash
sudo dnf install gcc pkgconf-pkg-config libxkbcommon-devel wayland-devel \
  libX11-devel libXcursor-devel libXrandr-devel libXi-devel \
  mesa-libEGL-devel mesa-libGL-devel fontconfig-devel
```

Then build and install for your user:

```bash
cargo build --release
./scripts/install-local.sh
```

`install-local.sh` builds the release binary and installs it to `~/.local/bin`, the desktop launcher to `~/.local/share/applications`, and the icon to `~/.local/share/icons/hicolor/scalable/apps`. Make sure `~/.local/bin` is on your `PATH`.

To build an RPM locally:

```bash
cargo install cargo-generate-rpm
./scripts/build-rpm.sh
sudo dnf install ./target/generate-rpm/triphylite-*.rpm
```

## Optional Runtime Tools

Triphylite works best with these tools installed:

```bash
sudo dnf install aria2 yt-dlp flatpak
```

`dnf5` and `sudo` are standard on Fedora. Firmware updates use `fwupd` when available.

## Security Note

Privileged actions (DNF5 operations, repository changes, and firmware updates) are confirmed in an in-app modal that asks for your `sudo` password. The password is passed to `sudo -S` over stdin only, is never written to disk, logged, or persisted in configuration, and the transient byte buffer holding it is explicitly zeroed in memory immediately after it is written to the child process. Flatpak updates run unprivileged and never request your password.

## License

Triphylite is open source under the [MIT License](LICENSE).
