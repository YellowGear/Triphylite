# Contributing to Triphylite

Thanks for helping improve Triphylite! Issues, bug reports, and pull requests are welcome.

## Development Setup

Triphylite targets **Fedora / Linux** and uses **Rust 2024 edition** with **Iced 0.14**.

Install the build dependencies on Fedora:

```bash
sudo dnf install gcc pkgconf-pkg-config libxkbcommon-devel wayland-devel \
  libX11-devel libXcursor-devel libXrandr-devel libXi-devel \
  mesa-libEGL-devel mesa-libGL-devel fontconfig-devel
```

## Before Submitting a PR

Run the full verification suite and keep the tree warning-free:

```bash
cargo check --all-targets
cargo clippy --all-targets -- -D warnings
cargo test
```

Guidelines:

- Keep changes focused and consistent with the existing module layout (`src/core`, `src/services`, `src/theme`, `src/ui`).
- Avoid adding required runtime dependencies for optional features; detect tools with `which` and degrade gracefully.
- Never log, persist, or retain sudo passwords. Reuse the existing `CommandSpec::with_secret` path for privileged commands.
- Update `CHANGELOG.md` for user-visible changes.

## Reporting Issues

Include your Fedora version, desktop session (Wayland/X11), `dnf5 --version`, the steps to reproduce, and any relevant log output from the in-app log drawer.

By contributing, you agree that your contributions are licensed under the MIT License.
