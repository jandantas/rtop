#!/usr/bin/env bash
set -euo pipefail

# Diretório raiz do projeto
PROJECT_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$PROJECT_ROOT"

echo "=========================================================="
echo "      rtop - Construção de Pacotes Multi-Distribuição     "
echo "=========================================================="

DIST_DIR="$PROJECT_ROOT/dist"
mkdir -p "$DIST_DIR"
VERSION=$(awk -F'"' '/^version =/{print $2; exit}' Cargo.toml)
UNAME_ARCH="$(uname -m)"
if [ "$UNAME_ARCH" = "aarch64" ] || [ "$UNAME_ARCH" = "arm64" ]; then
    UNAME_ARCH="aarch64"
    DEFAULT_DEB_ARCH="arm64"
else
    UNAME_ARCH="x86_64"
    DEFAULT_DEB_ARCH="amd64"
fi
DEB_ARCH="$(dpkg --print-architecture 2>/dev/null || echo "$DEFAULT_DEB_ARCH")"

export PATH="$HOME/.cargo/bin:$PATH"

# 1. Compilação Release Otimizada
echo "==> [1/6] Compilando binário release otimizado (LTO) para ${UNAME_ARCH}..."
cargo build --release
echo "✓ Binário gerado: target/release/rtop"

# 2. Empacotamento Debian (.deb)
echo "==> [2/6] Gerando pacote Debian (.deb - ${DEB_ARCH})..."
if command -v cargo-deb &>/dev/null; then
    cargo deb --no-build
    cp -v target/debian/*.deb "$DIST_DIR/"
    echo "✓ Pacote .deb gerado com sucesso em dist/"
elif command -v dpkg-deb &>/dev/null; then
    DEB_STAGE="$(mktemp -d)"
    chmod 755 "$DEB_STAGE"
    mkdir -p "$DEB_STAGE/DEBIAN" \
        "$DEB_STAGE/usr/bin" \
        "$DEB_STAGE/usr/share/applications" \
        "$DEB_STAGE/usr/share/icons/hicolor/scalable/apps" \
        "$DEB_STAGE/usr/share/doc/rtop"
    install -m 755 target/release/rtop "$DEB_STAGE/usr/bin/rtop"
    install -m 644 packaging/assets/rtop.desktop "$DEB_STAGE/usr/share/applications/io.github.rtop.Rtop.desktop"
    install -m 644 packaging/assets/rtop.svg "$DEB_STAGE/usr/share/icons/hicolor/scalable/apps/rtop.svg"
    install -m 644 COPYING "$DEB_STAGE/usr/share/doc/rtop/copyright"
    INSTALLED_SIZE="$(du -sk "$DEB_STAGE/usr" | awk '{print $1}')"
    cat << EOF > "$DEB_STAGE/DEBIAN/control"
Package: rtop
Version: ${VERSION}-1
Architecture: ${DEB_ARCH}
Section: utils
Priority: optional
Maintainer: rtop developers <support@rtop.local>
Installed-Size: ${INSTALLED_SIZE}
Depends: libc6, libgtk-4-1, libadwaita-1-0
Description: Monitor de sistema e gerenciador de tarefas 100% em Rust inspirado no Mission Center
 Monitor de sistema e gerenciador de tarefas nativo 100% em Rust puro com
 interface moderna GTK4 e Libadwaita.
EOF
    DEB_OUT="$DIST_DIR/rtop_${VERSION}-1_${DEB_ARCH}.deb"
    dpkg-deb --build --root-owner-group "$DEB_STAGE" "$DEB_OUT"
    rm -rf "$DEB_STAGE"
    echo "✓ Pacote .deb gerado via dpkg-deb em $DEB_OUT"
else
    echo "⚠ cargo-deb e dpkg-deb não encontrados, pulando geração direta de .deb"
fi

# 3. Empacotamento RedHat/Fedora/openSUSE (.rpm)
echo "==> [3/6] Gerando pacote RPM (.rpm - ${UNAME_ARCH})..."
if command -v cargo-generate-rpm &>/dev/null; then
    cargo generate-rpm
    cp -v target/generate-rpm/*.rpm "$DIST_DIR/"
    echo "✓ Pacote .rpm gerado com sucesso em dist/"
elif command -v rpmbuild &>/dev/null; then
    RPM_TOPDIR="$(mktemp -d)"
    mkdir -p "$RPM_TOPDIR"/{BUILD,RPMS,SOURCES,SPECS,SRPMS}
    cat << EOF > "$RPM_TOPDIR/SPECS/rtop.spec"
%global debug_package %{nil}
%define _build_id_links none

Name:           rtop
Version:        ${VERSION}
Release:        1%{?dist}
Summary:        Monitor de sistema e gerenciador de tarefas 100% em Rust inspirado no Mission Center
License:        GPL-3.0-or-later
URL:            https://github.com/jandantas/rtop
Requires:       gtk4, libadwaita

%description
Monitor de sistema e gerenciador de tarefas nativo 100% em Rust puro com
interface moderna GTK4 e Libadwaita.

%install
mkdir -p %{buildroot}/usr/bin
mkdir -p %{buildroot}/usr/share/applications
mkdir -p %{buildroot}/usr/share/icons/hicolor/scalable/apps
mkdir -p %{buildroot}/usr/share/doc/rtop
install -m 755 "${PROJECT_ROOT}/target/release/rtop" %{buildroot}/usr/bin/rtop
install -m 644 "${PROJECT_ROOT}/packaging/assets/rtop.desktop" %{buildroot}/usr/share/applications/io.github.rtop.Rtop.desktop
install -m 644 "${PROJECT_ROOT}/packaging/assets/rtop.svg" %{buildroot}/usr/share/icons/hicolor/scalable/apps/rtop.svg
install -m 644 "${PROJECT_ROOT}/COPYING" %{buildroot}/usr/share/doc/rtop/copyright

%files
/usr/bin/rtop
/usr/share/applications/io.github.rtop.Rtop.desktop
/usr/share/icons/hicolor/scalable/apps/rtop.svg
%doc /usr/share/doc/rtop/copyright
EOF
    rpmbuild --define "_topdir $RPM_TOPDIR" --define "dist %{nil}" --target "$UNAME_ARCH" -bb "$RPM_TOPDIR/SPECS/rtop.spec"
    RPM_OUT="$DIST_DIR/rtop-${VERSION}-1.${UNAME_ARCH}.rpm"
    cp -v "$RPM_TOPDIR"/RPMS/"$UNAME_ARCH"/rtop-"${VERSION}"-1."$UNAME_ARCH".rpm "$RPM_OUT"
    rm -rf "$RPM_TOPDIR"
    echo "✓ Pacote .rpm gerado via rpmbuild em $RPM_OUT"
else
    echo "⚠ cargo-generate-rpm e rpmbuild não encontrados, pulando geração direta de .rpm"
fi

# 4. Tarball binário portável (.tar.gz)
echo "==> [4/6] Gerando tarball binário portável (.tar.gz - ${UNAME_ARCH})..."
TAR_STAGE="$(mktemp -d)"
TAR_NAME="rtop-${VERSION}-linux-${UNAME_ARCH}"
mkdir -p "$TAR_STAGE/$TAR_NAME"
install -m 755 target/release/rtop "$TAR_STAGE/$TAR_NAME/rtop"
install -m 644 packaging/assets/rtop.desktop "$TAR_STAGE/$TAR_NAME/io.github.rtop.Rtop.desktop"
install -m 644 packaging/assets/rtop.svg "$TAR_STAGE/$TAR_NAME/rtop.svg"
install -m 644 README.md "$TAR_STAGE/$TAR_NAME/README.md"
install -m 644 COPYING "$TAR_STAGE/$TAR_NAME/COPYING"
tar -czf "$DIST_DIR/${TAR_NAME}.tar.gz" -C "$TAR_STAGE" "$TAR_NAME"
rm -rf "$TAR_STAGE"
echo "✓ Tarball portável gerado: dist/${TAR_NAME}.tar.gz"

# 5. Empacotamento Arch Linux (PKGBUILD) e Flatpak
echo "==> [5/6] Preparando pacote Arch Linux / pacman e Flatpak..."
ARCH_DIST="$DIST_DIR/arch"
mkdir -p "$ARCH_DIST"
cp -v packaging/arch/PKGBUILD "$ARCH_DIST/"
cp -v packaging/assets/rtop.desktop "$ARCH_DIST/"
cp -v packaging/assets/rtop.svg "$ARCH_DIST/"

tar --exclude="./target" --exclude="./dist" \
    --exclude="./.git" -czf "$ARCH_DIST/rtop-${VERSION}.tar.gz" -C "$PROJECT_ROOT" .
echo "✓ Pacote Arch Linux (PKGBUILD + tarball) pronto em dist/arch/"

FLATPAK_DIST="$DIST_DIR/flatpak"
mkdir -p "$FLATPAK_DIST"
cp -v packaging/flatpak/io.github.rtop.Rtop.yml "$FLATPAK_DIST/"
echo "✓ Manifesto Flatpak pronto em dist/flatpak/"

# 6. AppImage
echo "==> [6/6] Preparando AppImage (${UNAME_ARCH})..."
APPDIR="$DIST_DIR/rtop.AppDir"
rm -rf "$APPDIR"
mkdir -p "$APPDIR/usr/bin"
mkdir -p "$APPDIR/usr/share/applications"
mkdir -p "$APPDIR/usr/share/icons/hicolor/scalable/apps"

install -m 755 target/release/rtop "$APPDIR/usr/bin/rtop"
install -m 644 packaging/assets/rtop.desktop "$APPDIR/usr/share/applications/io.github.rtop.Rtop.desktop"
install -m 644 packaging/assets/rtop.svg "$APPDIR/usr/share/icons/hicolor/scalable/apps/rtop.svg"
install -m 644 packaging/assets/rtop.desktop "$APPDIR/io.github.rtop.Rtop.desktop"
install -m 644 packaging/assets/rtop.svg "$APPDIR/rtop.svg"
ln -sf rtop.svg "$APPDIR/.DirIcon"

cat << 'EOF' > "$APPDIR/AppRun"
#!/bin/sh
SELF=$(readlink -f "$0")
HERE=${SELF%/*}
export PATH="${HERE}/usr/bin:${PATH}"
export LD_LIBRARY_PATH="${HERE}/usr/lib:${HERE}/usr/lib64:${LD_LIBRARY_PATH}"
export XDG_DATA_DIRS="${HERE}/usr/share:${XDG_DATA_DIRS}"
exec "${HERE}/usr/bin/rtop" "$@"
EOF
chmod +x "$APPDIR/AppRun"

if command -v appimagetool &>/dev/null; then
    APPIMAGE_EXTRACT_AND_RUN=1 ARCH="$UNAME_ARCH" appimagetool "$APPDIR" "$DIST_DIR/rtop-${VERSION}-${UNAME_ARCH}.AppImage"
    chmod +x "$DIST_DIR/rtop-${VERSION}-${UNAME_ARCH}.AppImage"
    echo "✓ AppImage gerado com sucesso em dist/rtop-${VERSION}-${UNAME_ARCH}.AppImage"
else
    echo "✓ AppDir preparado com sucesso em dist/rtop.AppDir (appimagetool não encontrado)"
fi

echo ""
echo "=========================================================="
echo "                Artefatos Gerados em dist/                "
echo "=========================================================="
ls -lh "$DIST_DIR"
echo "=========================================================="
echo "Processo de empacotamento concluído com sucesso!"
