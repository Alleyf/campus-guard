#!/usr/bin/env bash
# 在 macOS + Xcode 环境构建 CampusGuard 的 iOS Simulator .app（免证书），
# 产物供 mobile-runner / xcodebuild 自动化验证使用。
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
IOS="$ROOT/mobile/ios"
LIB_DIR="$IOS/CampusGuard/CampusCore/lib"
BUILD="$IOS/build/sim"
PROJECT="$IOS/CampusGuard.xcodeproj"
BUNDLE_ID="${BUNDLE_ID:-com.campusguard.mobile}"
APP_VERSION="$(grep -m1 '^version = ' "$ROOT/Cargo.toml" | sed -E 's/.*"([^"]+)".*/\1/' || true)"
APP_VERSION="${APP_VERSION:-1.9.6}"
BUILD_NUMBER="${BUILD_NUMBER:-$(echo "$APP_VERSION" | awk -F. '{printf "%d%02d%02d", $1, $2, $3}')}"

echo "==> 1/3 编译 Rust 模拟器静态库（arm64 + x86_64）"
rustup target add aarch64-apple-ios-sim x86_64-apple-ios
(cd "$ROOT" && cargo build -p campus-mobile --release --locked --target aarch64-apple-ios-sim)
(cd "$ROOT" && cargo build -p campus-mobile --release --locked --target x86_64-apple-ios)
mkdir -p "$LIB_DIR"
lipo -create \
  "$ROOT/target/aarch64-apple-ios-sim/release/libcampus_mobile.a" \
  "$ROOT/target/x86_64-apple-ios/release/libcampus_mobile.a" \
  -output "$LIB_DIR/libcampus_mobile.a"
lipo -info "$LIB_DIR/libcampus_mobile.a"

echo "==> 2/3 编译模拟器 App"
rm -rf "$BUILD"
xcodebuild -project "$PROJECT" -scheme CampusGuard -configuration Debug \
  -sdk iphonesimulator -destination 'generic/platform=iOS Simulator' \
  -derivedDataPath "$BUILD" \
  PRODUCT_BUNDLE_IDENTIFIER="$BUNDLE_ID" \
  MARKETING_VERSION="$APP_VERSION" \
  CURRENT_PROJECT_VERSION="$BUILD_NUMBER" \
  CODE_SIGNING_ALLOWED=NO CODE_SIGNING_REQUIRED=NO CODE_SIGN_IDENTITY="" \
  clean build

APP="$BUILD/Build/Products/Debug-iphonesimulator/CampusGuard.app"
test -d "$APP"
echo "==> 3/3 模拟器 App 已就绪：$APP"
echo "$APP"
