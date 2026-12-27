#!/usr/bin/env bash
# 统一的 macOS 打包脚本：生成 手写字体工坊.app（带 .icns 图标）+ ad-hoc 签名 + 标准 .dmg（含 Applications 拖放链接）。
# 仅在 macOS 上运行（依赖系统自带 hdiutil / codesign / sips / iconutil，无需 brew 安装第三方工具）。
# 用法：scripts/package_macos.sh <release二进制路径> [版本号或tag/auto(默认 auto 读 Cargo.toml)] [输出dmg路径]
set -euo pipefail

BIN=${1:?"请传入 release 二进制路径（如 target/release/handwriting-font-studio）"}
VER_RAW=${2:-auto}
OUT_DMG=${3:-"dist/handwriting-font-studio-macos-arm64.dmg"}

SCRIPT_DIR=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
REPO_ROOT=$(cd "$SCRIPT_DIR/.." && pwd)
# 版本单一真源：根目录 Cargo.toml 的 workspace version；CFBundleShortVersionString 需纯 X.Y.Z 数字格式
CARGO_VER=$(grep -m1 '^version = ' "$REPO_ROOT/Cargo.toml" | cut -d'"' -f2 | tr -cd '0-9.' | cut -d. -f1-3)
VER=${VER_RAW#v}
VER=$(printf '%s' "$VER" | tr -cd '0-9.')
if ! printf '%s' "$VER" | grep -qE '^[0-9]+\.[0-9]+(\.[0-9]+)?$'; then VER="$CARGO_VER"; fi
[ -f "$BIN" ] || { echo "二进制不存在: $BIN（请先 cargo build --release -p app-gui --bin handwriting-font-studio）" >&2; exit 1; }
command -v hdiutil >/dev/null 2>&1 || { echo "本脚本只能在 macOS 上运行（缺少 hdiutil）" >&2; exit 1; }
WORK=$(mktemp -d)
trap 'rm -rf "$WORK"' EXIT

APP="$WORK/手写字体工坊.app"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources/LICENSES"
install -m755 "$BIN" "$APP/Contents/MacOS/handwriting-font-studio"
cp "$REPO_ROOT/LICENSE" "$APP/Contents/Resources/LICENSE"
cp "$REPO_ROOT/README.md" "$APP/Contents/Resources/README.md"
cp "$REPO_ROOT/LICENSES/"* "$APP/Contents/Resources/LICENSES/"

# 从仓库内已提交的 assets/icon.png（1024×1024，与 icon.svg 同步生成）用系统自带工具制作 .icns 应用图标
ICONSET="$WORK/AppIcon.iconset"
mkdir -p "$ICONSET"
SRC_ICON="$REPO_ROOT/assets/icon.png"
for spec in "16:16x16" "32:16x16@2x" "32:32x32" "64:32x32@2x" "128:128x128" "256:128x128@2x" "256:256x256" "512:256x256@2x" "512:512x512" "1024:512x512@2x"; do
  px=${spec%%:*}; name=${spec#*:}
  sips -z "$px" "$px" "$SRC_ICON" --out "$ICONSET/icon_${name}.png" >/dev/null
done
iconutil -c icns "$ICONSET" -o "$APP/Contents/Resources/AppIcon.icns"

cat > "$APP/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleExecutable</key><string>handwriting-font-studio</string>
  <key>CFBundleIdentifier</key><string>com.local.handwriting-font-studio</string>
  <key>CFBundleIconFile</key><string>AppIcon</string>
  <key>CFBundleName</key><string>手写字体工坊</string>
  <key>CFBundleDisplayName</key><string>手写字体工坊</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>${VER}</string>
  <key>CFBundleVersion</key><string>${VER}</string>
  <key>LSMinimumSystemVersion</key><string>12.0</string>
  <key>NSHighResolutionCapable</key><true/>
</dict>
</plist>
PLIST

# Apple Silicon 芯片没有签名无法启动：开源未购证书时用 ad-hoc 签名保证本机与下载可执行
codesign --force --deep --sign - "$APP"
codesign --verify --deep --strict "$APP"

STAGING="$WORK/dmg_staging"
mkdir -p "$STAGING"
cp -R "$APP" "$STAGING/"
ln -s /Applications "$STAGING/Applications"

OUT_ABS_DIR=$(mkdir -p "$(dirname "$OUT_DMG")" && cd "$(dirname "$OUT_DMG")" && pwd)
OUT_ABS="$OUT_ABS_DIR/$(basename "$OUT_DMG")"
hdiutil create -volname "手写字体工坊" -srcfolder "$STAGING" -ov -format UDZO "$OUT_ABS" >/dev/null
echo "[OK] dmg: ${OUT_ABS}（版本 ${VER}）"
