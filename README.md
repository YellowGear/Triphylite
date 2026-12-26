# Triphylite

**A native, local-first Linux package manager, Flathub store, and multi-engine download manager — built in Rust with Iced.**

## Currently Only Available in Fedora Linux and other RPM based distros.

[![Rust](https://img.shields.io/badge/Rust-2024%20Edition-orange?logo=rust&logoColor=white)](https://www.rust-lang.org/)
[![Iced](https://img.shields.io/badge/UI-Iced%200.14-5C6BC0)](https://iced.rs/)
[![License: MIT](https://img.shields.io/badge/License-MIT-yellow.svg)](LICENSE)
[![CI](https://github.com/YOUR_USERNAME/triphylite/actions/workflows/ci.yml/badge.svg)](https://github.com/YOUR_USERNAME/triphylite/actions/workflows/ci.yml)

![Triphylite](docs/preview.png)

---

## Features

- **Flathub App Store** — browse and search Flathub with application icons, descriptions, and one-click install/remove.
- **Parallel Updates** — run DNF5, Flatpak, and firmware updates concurrently, with a dedicated kernel restart banner when a new Linux kernel is installed.
- **DNF5, Flatpak & Copr Management** — inspect packages, search and install/remove/reinstall, manage repositories, and enable or remove Copr projects.
- **Multi-Engine Download Manager** — download files and media with automatic engine selection across `aria2c`, `yt-dlp`, and BitTorrent, with live progress, speed, ETA, and cancellation.
- **Customizable UI** — literally what it says what are you expecting

## Installation

### Ubuntu/Debian (˙.deb˙ from Releases)

Arch Linux support isn't out yet expect it to come soon.

### Fedora (`.rpm` from Releases)

Download the latest RPM from the [Releases](https://github.com/YOUR_USERNAME/triphylite/releases) page, then install it:

```bash
sudo dnf install ./triphylite-*.rpm
```

The RPM recommends optional runtime tools, so it installs cleanly even if some of them are not yet present.

### AUR Packages

Arch Linux support isn't out yet expect it to come soon.

### From Source (Universal)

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

## Notice

This app was developed via help of AI.

## Security Note

Privileged actions (DNF5 operations, repository changes, and firmware updates) are confirmed in an in-app modal that asks for your `sudo` password. The password is passed to `sudo -S` over stdin only, is never written to disk, logged, or persisted in configuration, and the transient byte buffer holding it is explicitly zeroed in memory immediately after it is written to the child process. Flatpak updates run unprivileged and never request your password.

## License

Triphylite is open source under the [MIT License](LICENSE).
