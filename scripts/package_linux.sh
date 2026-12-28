#!/usr/bin/env bash
# 统一的 Linux 打包脚本：生成 .deb 与 .rpm（不含 .tar.gz）。
# 用法：scripts/package_linux.sh <release二进制路径> [版本号或tag/auto(默认 auto 读 Cargo.toml)] [输出目录]
# 环境变量：REQUIRE_RPM=1 时若没有 rpmbuild 则报错退出（CI 使用，防止悄悄漏掉 rpm 包）。
# 兼容性说明：固定建议在 Ubuntu 22.04（glibc 2.35）构建，打出的二进制可在 Ubuntu 22.04+/24.04、
# Debian 12（glibc 2.36）、Debian 13（glibc 2.41）上直接运行；不要改到 glibc 更新的机器上打包。
set -euo pipefail

BIN=${1:?"请传入二进制文件路径"}
VER_RAW=${2:-auto}
OUT_DIR=${3:-"dist-linux"}
SCRIPT_DIR=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
REPO_ROOT=$(cd "$SCRIPT_DIR/.." && pwd)
# 版本单一真源：根目录 Cargo.toml 的 workspace version；参数传 auto/空或非数字版本时都用它
CARGO_VER=$(grep -m1 '^version = ' "$REPO_ROOT/Cargo.toml" | cut -d'"' -f2)
VER=${VER_RAW#v}
VER=$(printf '%s' "$VER" | tr -cd '0-9.')
if ! printf '%s' "$VER" | grep -qE '^[0-9]+\.[0-9]+'; then VER="$CARGO_VER"; fi
[ -x "$BIN" ] || { echo "二进制不存在或不可执行: $BIN" >&2; exit 1; }

NAME="handwriting-font-studio"
OUT_ABS=$(mkdir -p "$OUT_DIR" && cd "$OUT_DIR" && pwd)
WORK=$(mktemp -d)
trap 'rm -rf "$WORK"' EXIT

STAGE="$WORK/stage"
mkdir -p "$STAGE/usr/bin" "$STAGE/usr/share/applications" \
  "$STAGE/usr/share/icons/hicolor/scalable/apps" "$STAGE/usr/share/doc/$NAME"

install -m755 "$BIN" "$STAGE/usr/bin/$NAME"

cat > "$STAGE/usr/share/applications/$NAME.desktop" <<DESKTOP
[Desktop Entry]
Type=Application
Name=手写字体工坊
Name[en]=Handwriting Font Studio
Comment=把手写字变成自己的字体
Exec=$NAME
Icon=$NAME
Terminal=false
Categories=Graphics;
DESKTOP

if [ -f "$REPO_ROOT/assets/icon.svg" ]; then
  install -m644 "$REPO_ROOT/assets/icon.svg" "$STAGE/usr/share/icons/hicolor/scalable/apps/$NAME.svg"
fi
[ -f "$REPO_ROOT/LICENSE" ] && install -m644 "$REPO_ROOT/LICENSE" "$STAGE/usr/share/doc/$NAME/LICENSE" || true
[ -f "$REPO_ROOT/README.md" ] && install -m644 "$REPO_ROOT/README.md" "$STAGE/usr/share/doc/$NAME/README.md" || true
if [ -d "$REPO_ROOT/LICENSES" ]; then
  for lf in "$REPO_ROOT/LICENSES/"*; do [ -f "$lf" ] && cp "$lf" "$STAGE/usr/share/doc/$NAME/"; done || true
fi

BUILT=0

# 1) Debian / Ubuntu .deb 包
if command -v dpkg-deb >/dev/null 2>&1; then
  DEB_ROOT="$WORK/deb"
  mkdir -p "$DEB_ROOT/DEBIAN"
  cp -r "$STAGE/." "$DEB_ROOT/"
  DEB_VER="${VER}-1"
  cat > "$DEB_ROOT/DEBIAN/control" <<CONTROL
Package: $NAME
Version: $DEB_VER
Section: graphics
Priority: optional
Architecture: amd64
Maintainer: 骆庚 <luo-geng@users.noreply.github.com>
Homepage: https://github.com/luo-geng/font_builder
Depends: libc6, libx11-6, libxcb1, libxkbcommon0, libxkbcommon-x11-0, libwayland-client0, libvulkan1, libfontconfig1, libfreetype6
Description: Turn handwriting on paper into installable TTF fonts
 Local offline tool: print template sheets, write by hand, scan and export TTF fonts.
 把手写字帖变成自己的 .ttf 字体，全程本地离线运行，不做 OCR 猜测。
CONTROL
  dpkg-deb --build --root-owner-group "$DEB_ROOT" "$OUT_ABS/${NAME}_${VER}_amd64.deb" >/dev/null
  echo "[OK] deb: $OUT_ABS/${NAME}_${VER}_amd64.deb"
  BUILT=$((BUILT + 1))
else
  echo "[SKIP] 未安装 dpkg-deb，跳过 deb 打包" >&2
fi

# 2) RPM 包（Fedora / RHEL / openSUSE 等，用 rpmbuild 标准 spec 构建）
if command -v rpmbuild >/dev/null 2>&1; then
  RPM_TOP="$WORK/rpmbuild"
  mkdir -p "$RPM_TOP"/{BUILD,BUILDROOT,RPMS,SOURCES,SPECS,SRPMS}
  RPM_SRC_DIR="$WORK/rpm_src/$NAME-$VER"
  mkdir -p "$RPM_SRC_DIR"
  cp -r "$STAGE/." "$RPM_SRC_DIR/"
  tar -czf "$RPM_TOP/SOURCES/$NAME-$VER.tar.gz" -C "$WORK/rpm_src" "$NAME-$VER"

  SPEC="$RPM_TOP/SPECS/$NAME.spec"
  cat > "$SPEC" <<SPEC_EOF
Name:           $NAME
Version:        ${VER%%-*}
Release:        1%{?dist}
Summary:        Turn handwriting on paper into installable TTF fonts
License:        MIT
URL:            https://github.com/luo-geng/font_builder
Source0:        $NAME-$VER.tar.gz
BuildArch:      x86_64

%description
Handwriting Font Studio - local offline handwriting to TTF font generator.
手写字体工坊：本地离线把手写字帖转换成可安装的 .ttf 字体。

%prep
%setup -q

%build
:

%install
rm -rf %{buildroot}
mkdir -p %{buildroot}/usr/bin
mkdir -p %{buildroot}/usr/share/applications
mkdir -p %{buildroot}/usr/share/icons/hicolor/scalable/apps
mkdir -p %{buildroot}/usr/share/doc/$NAME
install -m755 usr/bin/$NAME %{buildroot}/usr/bin/$NAME
install -m644 usr/share/applications/$NAME.desktop %{buildroot}/usr/share/applications/$NAME.desktop
if [ -f usr/share/icons/hicolor/scalable/apps/$NAME.svg ]; then
  install -m644 usr/share/icons/hicolor/scalable/apps/$NAME.svg %{buildroot}/usr/share/icons/hicolor/scalable/apps/$NAME.svg
fi
cp -r usr/share/doc/$NAME/. %{buildroot}/usr/share/doc/$NAME/

%files
# 注意：doc 写整个目录 /usr/share/doc/$NAME 而非逐个写死文件名——LICENSES/ 下增删第三方许可文件时不会报 unpackaged file
/usr/bin/$NAME
/usr/share/applications/$NAME.desktop
/usr/share/icons/hicolor/scalable/apps/$NAME.svg
/usr/share/doc/$NAME

%changelog
* Sun Dec 27 2026 骆庚 - $VER-1
- Release build
SPEC_EOF

  rpmbuild --define "_topdir $RPM_TOP" -bb "$SPEC" >/dev/null
  find "$RPM_TOP/RPMS" -name '*.rpm' -exec cp {} "$OUT_ABS/" \;
  echo "[OK] rpm: 已输出到 $OUT_ABS"
  BUILT=$((BUILT + 1))
else
  if [ "${REQUIRE_RPM:-0}" = "1" ]; then
    echo "需要 rpmbuild 才能生成 rpm 包（Ubuntu/Debian 执行 sudo apt-get install -y rpm）" >&2
    exit 1
  fi
  echo "[SKIP] 未安装 rpmbuild（安装 rpm 包后本脚本即可生成 .rpm）" >&2
fi

if [ "$BUILT" -eq 0 ]; then
  echo "未生成任何安装包：请在 Linux 上运行本脚本（需系统安装 dpkg 或 rpm/rpmbuild 工具）。" >&2
  exit 1
fi
