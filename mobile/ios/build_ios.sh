#!/usr/bin/env bash
# 在 macOS + Xcode 环境构建「免证书、可由用户自签」的 CampusGuard iOS IPA。
# 产物为未包含 Apple 描述文件的 IPA（已做结构校验与可选 ad-hoc 签名）：
# 用户下载后使用 Sideloadly / AltStore / 爱思助手 / ESign 等工具，用自己的 Apple ID 重签即可安装；
# TrollStore 也可直接使用 ad-hoc 签名版本。无需 Apple Developer 证书或描述文件。
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
IOS="$ROOT/mobile/ios"
LIB_DIR="$IOS/CampusGuard/CampusCore/lib"
BUILD="$IOS/build"
PROJECT="$IOS/CampusGuard.xcodeproj"
BUNDLE_ID="${BUNDLE_ID:-com.campusguard.mobile}"

# 从 Cargo.toml 同步版本号
APP_VERSION="$(grep -m1 '^version = ' "$ROOT/Cargo.toml" | sed -E 's/.*"([^"]+)".*/\1/' || true)"
APP_VERSION="${APP_VERSION:-1.3.6}"
BUILD_NUMBER="${BUILD_NUMBER:-$(echo "$APP_VERSION" | awk -F. '{printf "%d%02d%02d", $1, $2, $3}')}"

echo "==> CampusGuard iOS 自签底包构建 v${APP_VERSION} (${BUILD_NUMBER}) · BundleID=${BUNDLE_ID}"

echo "==> 1/5 编译 Rust 共享核心 (aarch64-apple-ios)"
rustup target add aarch64-apple-ios aarch64-apple-ios-sim
(cd "$ROOT" && cargo build -p campus-mobile --release --target aarch64-apple-ios)
mkdir -p "$LIB_DIR" "$BUILD"
cp "$ROOT/target/aarch64-apple-ios/release/libcampus_mobile.a" "$LIB_DIR/libcampus_mobile.a"

echo "==> 2/5 生成 XCFramework（真机 + 模拟器）"
(cd "$ROOT" && cargo build -p campus-mobile --release --target aarch64-apple-ios-sim)
rm -rf "$BUILD/ios-arm64" "$BUILD/ios-sim" "$BUILD/CampusCore.xcframework"
mkdir -p "$BUILD/ios-arm64" "$BUILD/ios-sim"
cp "$ROOT/target/aarch64-apple-ios/release/libcampus_mobile.a" "$BUILD/ios-arm64/"
cp "$ROOT/target/aarch64-apple-ios-sim/release/libcampus_mobile.a" "$BUILD/ios-sim/"
xcodebuild -create-xcframework \
  -library "$BUILD/ios-arm64/libcampus_mobile.a" -headers "$IOS/CampusGuard/CampusCore/include" \
  -library "$BUILD/ios-sim/libcampus_mobile.a" -headers "$IOS/CampusGuard/CampusCore/include" \
  -output "$BUILD/CampusCore.xcframework"

rm -rf "$BUILD/ipa" "$BUILD/derived" "$BUILD/CampusGuard.xcarchive"
mkdir -p "$BUILD/ipa"

echo "==> 3/5 编译 Release App（不签名，无需证书/描述文件）"
xcodebuild -project "$PROJECT" -scheme CampusGuard -configuration Release \
  -sdk iphoneos -derivedDataPath "$BUILD/derived" \
  PRODUCT_BUNDLE_IDENTIFIER="$BUNDLE_ID" \
  MARKETING_VERSION="$APP_VERSION" \
  CURRENT_PROJECT_VERSION="$BUILD_NUMBER" \
  CODE_SIGNING_ALLOWED=NO \
  CODE_SIGNING_REQUIRED=NO \
  CODE_SIGN_IDENTITY="" \
  clean build

APP="$BUILD/derived/Build/Products/Release-iphoneos/CampusGuard.app"
test -d "$APP"

echo "==> 4/5 打包可自签 IPA"
rm -rf "$BUILD/ipa/Payload"
mkdir -p "$BUILD/ipa/Payload"
 cp -R "$APP" "$BUILD/ipa/Payload/"
# Info.plist 的 CFBundleDisplayName 保持 ASCII（AltStore 创建 App ID 时用作 appIdName），中文名通过本地化资源显示
mkdir -p "$BUILD/ipa/Payload/CampusGuard.app/zh-Hans.lproj"
cp "$IOS/CampusGuard/zh-Hans.lproj/InfoPlist.strings" \
  "$BUILD/ipa/Payload/CampusGuard.app/zh-Hans.lproj/InfoPlist.strings"

# 清理扩展属性与 macOS 元数据，避免 zip 混入 __MACOSX / AppleDouble 导致安装器解析失败
xattr -cr "$BUILD/ipa/Payload" 2>/dev/null || true
find "$BUILD/ipa/Payload" \( -name '.DS_Store' -o -name '._*' -o -name '_CodeSignature' \) -prune -exec rm -rf {} +
EXEC_NAME="$(/usr/libexec/PlistBuddy -c 'Print :CFBundleExecutable' "$BUILD/ipa/Payload/CampusGuard.app/Info.plist")"
chmod +x "$BUILD/ipa/Payload/CampusGuard.app/$EXEC_NAME"

# 可选 ad-hoc 签名：让包结构自洽（用户自签工具会剥离后重签）
if command -v codesign >/dev/null 2>&1; then
  codesign --force --sign - --timestamp=none --deep "$BUILD/ipa/Payload/CampusGuard.app" || true
fi

OUT_IPA="$BUILD/ipa/CampusGuard-${APP_VERSION}-unsigned.ipa"
(cd "$BUILD/ipa" && COPYFILE_DISABLE=1 zip -qry "$OUT_IPA" Payload)
rm -rf "$BUILD/ipa/Payload" "$BUILD/ipa-verify"

echo "==> 5/5 校验 IPA 包结构"
test -f "$OUT_IPA"
mkdir -p "$BUILD/ipa-verify"
unzip -q "$OUT_IPA" -d "$BUILD/ipa-verify"
APP_DIR="$BUILD/ipa-verify/Payload/CampusGuard.app"
test -d "$APP_DIR"
test -f "$APP_DIR/Info.plist"
test -f "$APP_DIR/Assets.car"
ACTUAL_EXEC="$(/usr/libexec/PlistBuddy -c 'Print :CFBundleExecutable' "$APP_DIR/Info.plist")"
test -x "$APP_DIR/$ACTUAL_EXEC"
if unzip -l "$OUT_IPA" | grep -q '__MACOSX'; then
  echo "IPA 中混入了 __MACOSX 元数据" >&2
  exit 1
fi
ARCHS="$(lipo -archs "$APP_DIR/$ACTUAL_EXEC")"
case "$ARCHS" in
  *arm64*) ;;
  *) echo "可执行文件缺少 arm64 架构: $ARCHS" >&2; exit 1 ;;
esac
echo "    - 可执行文件: $ACTUAL_EXEC · 架构: $ARCHS"
echo "    - BundleID: $(/usr/libexec/PlistBuddy -c 'Print :CFBundleIdentifier' "$APP_DIR/Info.plist")"
echo "    - 版本: $(/usr/libexec/PlistBuddy -c 'Print :CFBundleShortVersionString' "$APP_DIR/Info.plist") ($(/usr/libexec/PlistBuddy -c 'Print :CFBundleVersion' "$APP_DIR/Info.plist"))"
echo "    - IPA 大小: $(du -h "$OUT_IPA" | awk '{print $1}')"
rm -rf "$BUILD/ipa-verify"

echo "==> 完成：$OUT_IPA"
echo "    这是免证书的自签底包（未包含 Apple 描述文件，不能直接安装）。"
echo "    请下载后使用 Sideloadly / AltStore / 爱思助手 / ESign 等工具，用你自己的 Apple ID 重签安装。"