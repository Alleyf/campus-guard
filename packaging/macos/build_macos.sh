#!/bin/bash
# CampusGuard macOS 桌面端打包脚本
# 产物：dist/CampusGuard-<版本>-macOS.zip（内含通用二进制 CampusGuard.app，支持 Apple Silicon 与 Intel）
# 依赖：macOS + Xcode Command Line Tools（lipo / sips / iconutil / codesign / ditto / plutil）与 Rust 工具链
set -euo pipefail

if [ "$(uname -s)" != "Darwin" ]; then
  echo "build_macos.sh 只能在 macOS 上运行（需要 lipo / iconutil / codesign）" >&2
  exit 1
fi

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
cd "$ROOT"

APP_VERSION="$(grep -m1 '^version = ' "$ROOT/Cargo.toml" | sed -E 's/.*"([^"]+)".*/\1/')"
if [ -z "$APP_VERSION" ]; then
  echo "无法从 Cargo.toml 读取版本号" >&2
  exit 1
fi

APP_NAME="CampusGuard"
BUNDLE_ID="com.campusguard.desktop"
EXEC_NAME="campus_guard"
ARM_TARGET="aarch64-apple-darwin"
INTEL_TARGET="x86_64-apple-darwin"
DIST="$ROOT/dist"
BUILD="$DIST/macos-build"
APP="$DIST/macos/$APP_NAME.app"
OUT_ZIP="$DIST/${APP_NAME}-${APP_VERSION}-macOS.zip"

echo "==> 构建 CampusGuard macOS v${APP_VERSION}（${ARM_TARGET} + ${INTEL_TARGET}）"
rustup target add "$ARM_TARGET" "$INTEL_TARGET" >/dev/null 2>&1 || true

cargo build --release -p campus_guard --target "$ARM_TARGET"
cargo build --release -p campus_guard --target "$INTEL_TARGET"

ARM_BIN="$ROOT/target/$ARM_TARGET/release/$EXEC_NAME"
INTEL_BIN="$ROOT/target/$INTEL_TARGET/release/$EXEC_NAME"
for bin in "$ARM_BIN" "$INTEL_BIN"; do
  if [ ! -f "$bin" ]; then
    echo "缺少构建产物：$bin" >&2
    exit 1
  fi
done

rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"

echo "==> 合成通用二进制"
lipo -create "$ARM_BIN" "$INTEL_BIN" -output "$APP/Contents/MacOS/$EXEC_NAME"
chmod +x "$APP/Contents/MacOS/$EXEC_NAME"
lipo -archs "$APP/Contents/MacOS/$EXEC_NAME"

echo "==> 生成应用图标 AppIcon.icns"
ICONSET="$BUILD/AppIcon.iconset"
rm -rf "$ICONSET"
mkdir -p "$ICONSET"
SRC_ICON="$ROOT/assets/brand/brand_mark.png"
for size in 16 32 128 256 512; do
  sips -z "$size" "$size" "$SRC_ICON" --out "$ICONSET/icon_${size}x${size}.png" >/dev/null
  double=$((size * 2))
  sips -z "$double" "$double" "$SRC_ICON" --out "$ICONSET/icon_${size}x${size}@2x.png" >/dev/null
done
iconutil -c icns "$ICONSET" -o "$APP/Contents/Resources/AppIcon.icns"

echo "==> 写入 Info.plist"
cat > "$APP/Contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleDevelopmentRegion</key>
  <string>zh_CN</string>
  <key>CFBundleDisplayName</key>
  <string>${APP_NAME}</string>
  <key>CFBundleName</key>
  <string>${APP_NAME}</string>
  <key>CFBundleExecutable</key>
  <string>${EXEC_NAME}</string>
  <key>CFBundleIdentifier</key>
  <string>${BUNDLE_ID}</string>
  <key>CFBundleInfoDictionaryVersion</key>
  <string>6.0</string>
  <key>CFBundlePackageType</key>
  <string>APPL</string>
  <key>CFBundleShortVersionString</key>
  <string>${APP_VERSION}</string>
  <key>CFBundleVersion</key>
  <string>${APP_VERSION}</string>
  <key>CFBundleIconFile</key>
  <string>AppIcon</string>
  <key>LSMinimumSystemVersion</key>
  <string>11.0</string>
  <key>LSApplicationCategoryType</key>
  <string>public.app-category.utilities</string>
  <key>NSHighResolutionCapable</key>
  <true/>
  <key>NSPrincipalClass</key>
  <string>NSApplication</string>
  <key>NSLocalNetworkUsageDescription</key>
  <string>CampusGuard 需要访问校园网门户与自助服务，以完成登录认证、连接保活与断线自愈。</string>
  <key>NSHumanReadableCopyright</key>
  <string>CampusGuard · 多高校认证自愈助手</string>
</dict>
</plist>
EOF
printf 'APPL????' > "$APP/Contents/PkgInfo"
plutil -lint "$APP/Contents/Info.plist"

echo "==> Ad-hoc 签名应用包"
codesign --force --deep --sign - "$APP"
codesign --verify --deep --strict "$APP"

echo "==> 打包 zip"
mkdir -p "$DIST"
rm -f "$OUT_ZIP"
ditto -c -k --sequesterRsrc --keepParent "$APP" "$OUT_ZIP"
echo "==> 完成：$OUT_ZIP"
ls -lh "$OUT_ZIP"
