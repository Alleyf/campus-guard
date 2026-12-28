#!/usr/bin/env bash
# 在 macOS + Xcode 环境一键构建 CampusGuard iOS IPA
# 用法：TEAM_ID=XXXXXXXXXX ./mobile/ios/build_ios.sh
# 未设置 TEAM_ID 时生成未签名 IPA（可验证编译与包结构，真机安装需自行签名）
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
IOS="$ROOT/mobile/ios"
LIB_DIR="$IOS/CampusGuard/CampusCore/lib"
BUILD="$IOS/build"
TEAM_ID="${TEAM_ID:-}"
EXPORT_METHOD="${EXPORT_METHOD:-development}"
PROJECT="$IOS/CampusGuard.xcodeproj"

echo "==> 1/4 编译 Rust 共享核心 (aarch64-apple-ios)"
rustup target add aarch64-apple-ios
(cd "$ROOT" && cargo build -p campus-mobile --release --target aarch64-apple-ios)
mkdir -p "$LIB_DIR" "$BUILD"
cp "$ROOT/target/aarch64-apple-ios/release/libcampus_mobile.a" "$LIB_DIR/libcampus_mobile.a"

echo "==> 2/4 生成 XCFramework（真机 + 模拟器，便于分发集成）"
rustup target add aarch64-apple-ios-sim
(cd "$ROOT" && cargo build -p campus-mobile --release --target aarch64-apple-ios-sim)
mkdir -p "$BUILD/ios-arm64" "$BUILD/ios-sim"
cp "$ROOT/target/aarch64-apple-ios/release/libcampus_mobile.a" "$BUILD/ios-arm64/"
cp "$ROOT/target/aarch64-apple-ios-sim/release/libcampus_mobile.a" "$BUILD/ios-sim/"
xcodebuild -create-xcframework \
  -library "$BUILD/ios-arm64/libcampus_mobile.a" -headers "$IOS/CampusGuard/CampusCore/include" \
  -library "$BUILD/ios-sim/libcampus_mobile.a" -headers "$IOS/CampusGuard/CampusCore/include" \
  -output "$BUILD/CampusCore.xcframework"

mkdir -p "$BUILD/ipa"
if [ -n "$TEAM_ID" ]; then
  echo "==> 3/4 Archive + 正式签名导出 IPA (TEAM_ID=$TEAM_ID)"
  sed "s/REPLACE_WITH_TEAM_ID/$TEAM_ID/; s|<string>development</string>|<string>$EXPORT_METHOD</string>|" \
    "$IOS/exportOptions.plist" > "$BUILD/exportOptions.plist"
  xcodebuild -project "$PROJECT" -scheme CampusGuard -configuration Release \
    -sdk iphoneos -archivePath "$BUILD/CampusGuard.xcarchive" \
    DEVELOPMENT_TEAM="$TEAM_ID" archive
  xcodebuild -exportArchive -archivePath "$BUILD/CampusGuard.xcarchive" \
    -exportOptionsPlist "$BUILD/exportOptions.plist" -exportPath "$BUILD/ipa"
  echo "==> 4/4 完成：$BUILD/ipa/CampusGuard.ipa"
else
  echo "==> 3/4 未设置 TEAM_ID，构建未签名 App 并打包 IPA 结构"
  xcodebuild -project "$PROJECT" -scheme CampusGuard -configuration Release \
    -sdk iphoneos -derivedDataPath "$BUILD/derived" \
    CODE_SIGNING_ALLOWED=NO build
  APP="$BUILD/derived/Build/Products/Release-iphoneos/CampusGuard.app"
  rm -rf "$BUILD/ipa/Payload" "$BUILD/ipa/CampusGuard-unsigned.ipa"
  mkdir -p "$BUILD/ipa/Payload"
  cp -R "$APP" "$BUILD/ipa/Payload/"
  (cd "$BUILD/ipa" && zip -qry "$BUILD/ipa/CampusGuard-unsigned.ipa" Payload)
  echo "==> 4/4 完成：$BUILD/ipa/CampusGuard-unsigned.ipa（真机安装需在 Xcode 中选择团队重签名）"
fi
