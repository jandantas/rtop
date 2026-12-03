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

export PATH="$HOME/.cargo/bin:$PATH"

# 1. Compilação Release Otimizada
echo "==> [1/5] Compilando binário release otimizado (LTO)..."
cargo build --release
echo "✓ Binário gerado: target/release/rtop"

# 2. Empacotamento Debian (.deb)
echo "==> [2/5] Gerando pacote Debian (.deb)..."
if command -v cargo-deb &>/dev/null; then
    cargo deb --no-build
    cp -v target/debian/*.deb "$DIST_DIR/"
    echo "✓ Pacote .deb gerado com sucesso em dist/"
elif command -v dpkg-deb &>/dev/null; then
    ARCH="$(dpkg --print-architecture 2>/dev/null || echo amd64)"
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
Architecture: ${ARCH}
Section: utils
Priority: optional
Maintainer: rtop developers <support@rtop.local>
Installed-Size: ${INSTALLED_SIZE}
Depends: libc6, libgtk-4-1, libadwaita-1-0
Description: Monitor de sistema e gerenciador de tarefas 100% em Rust inspirado no Mission Center
 Monitor de sistema e gerenciador de tarefas nativo 100% em Rust puro com
 interface moderna GTK4 e Libadwaita.
EOF
    DEB_OUT="$DIST_DIR/rtop_${VERSION}-1_${ARCH}.deb"
    dpkg-deb --build --root-owner-group "$DEB_STAGE" "$DEB_OUT"
    rm -rf "$DEB_STAGE"
    echo "✓ Pacote .deb gerado via dpkg-deb em $DEB_OUT"
else
    echo "⚠ cargo-deb e dpkg-deb não encontrados, pulando geração direta de .deb"
fi

# 3. Empacotamento RedHat/Fedora/openSUSE (.rpm)
echo "==> [3/5] Gerando pacote RPM (.rpm)..."
if command -v cargo-generate-rpm &>/dev/null; then
    cargo generate-rpm
    cp -v target/generate-rpm/*.rpm "$DIST_DIR/"
    echo "✓ Pacote .rpm gerado com sucesso em dist/"
else
    echo "⚠ cargo-generate-rpm não encontrado, pulando geração direta de .rpm"
fi

# 4. Empacotamento Arch Linux (PKGBUILD)
echo "==> [4/5] Preparando pacote Arch Linux / pacman..."
ARCH_DIST="$DIST_DIR/arch"
mkdir -p "$ARCH_DIST"
cp -v packaging/arch/PKGBUILD "$ARCH_DIST/"
cp -v packaging/assets/rtop.desktop "$ARCH_DIST/"
cp -v packaging/assets/rtop.svg "$ARCH_DIST/"

# Criar tarball da release para makepkg
tar --exclude="./target" --exclude="./dist" \
    --exclude="./.git" -czf "$ARCH_DIST/rtop-${VERSION}.tar.gz" -C "$PROJECT_ROOT" .
echo "✓ Pacote Arch Linux (PKGBUILD + tarball) pronto em dist/arch/"

# 5. Flatpak e AppImage
echo "==> [5/5] Preparando Flatpak e AppImage..."
FLATPAK_DIST="$DIST_DIR/flatpak"
mkdir -p "$FLATPAK_DIST"
cp -v packaging/flatpak/io.github.rtop.Rtop.yml "$FLATPAK_DIST/"
echo "✓ Manifesto Flatpak pronto em dist/flatpak/"

# Estrutura do AppDir para AppImage
APPDIR="$DIST_DIR/rtop.AppDir"
mkdir -p "$APPDIR/usr/bin"
mkdir -p "$APPDIR/usr/share/applications"
mkdir -p "$APPDIR/usr/share/icons/hicolor/scalable/apps"

cp -v target/release/rtop "$APPDIR/usr/bin/"
cp -v packaging/assets/rtop.desktop "$APPDIR/usr/share/applications/io.github.rtop.Rtop.desktop"
cp -v packaging/assets/rtop.svg "$APPDIR/usr/share/icons/hicolor/scalable/apps/"
cp -v packaging/assets/rtop.desktop "$APPDIR/rtop.desktop"
cp -v packaging/assets/rtop.svg "$APPDIR/rtop.svg"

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
    appimagetool "$APPDIR" "$DIST_DIR/rtop-${VERSION}-x86_64.AppImage"
    echo "✓ AppImage gerado com sucesso em dist/rtop-${VERSION}-x86_64.AppImage"
else
    echo "✓ AppDir preparado com sucesso em dist/rtop.AppDir (pronto para execução ou appimagetool)"
fi

echo ""
echo "=========================================================="
echo "                Artefatos Gerados em dist/                "
echo "=========================================================="
ls -lh "$DIST_DIR"
echo "=========================================================="
echo "Processo de empacotamento concluído com sucesso!"
