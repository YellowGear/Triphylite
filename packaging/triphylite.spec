Name:           triphylite
Version:        0.1.0
Release:        1%{?dist}
Summary:        Native Fedora package manager, Flathub store, and download manager

License:        MIT
URL:            https://github.com/YOUR_USERNAME/triphylite
Source0:        %{url}/archive/refs/tags/v%{version}.tar.gz

BuildRequires:  cargo
BuildRequires:  rust
BuildRequires:  gcc
BuildRequires:  pkgconf-pkg-config
BuildRequires:  libxkbcommon-devel
BuildRequires:  wayland-devel
BuildRequires:  libX11-devel
BuildRequires:  libXcursor-devel
BuildRequires:  libXrandr-devel
BuildRequires:  libXi-devel
BuildRequires:  mesa-libEGL-devel
BuildRequires:  mesa-libGL-devel
BuildRequires:  fontconfig-devel

Requires:       sudo

Recommends:     dnf5
Recommends:     flatpak
Recommends:     aria2
Recommends:     yt-dlp

%description
Triphylite is a native Linux desktop application for Fedora. It provides a
Flathub app store browser, parallel DNF5, Flatpak, and firmware updates with
kernel restart notifications, DNF5/Flatpak/Copr repository management, and a
multi-engine download manager supporting aria2c, yt-dlp, and BitTorrent.

%prep
%autosetup -n triphylite-%{version}

%build
cargo build --release --locked

%install
install -Dm755 target/release/triphylite %{buildroot}%{_bindir}/triphylite
install -Dm644 assets/triphylite.desktop %{buildroot}%{_datadir}/applications/triphylite.desktop
install -Dm644 assets/icons/triphylite.svg %{buildroot}%{_datadir}/icons/hicolor/scalable/apps/triphylite.svg

%files
%license LICENSE
%{_bindir}/triphylite
%{_datadir}/applications/triphylite.desktop
%{_datadir}/icons/hicolor/scalable/apps/triphylite.svg

%changelog
* Sat Dec 26 2026 Triphylite Contributors <noreply@example.com> - 0.1.0-1
- Initial release
