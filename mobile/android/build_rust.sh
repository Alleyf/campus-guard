#!/usr/bin/env bash
# 编译 Rust 共享核心为 Android 三架构 .so，并拷贝到 jniLibs
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
JNI="$ROOT/mobile/android/app/src/main/jniLibs"

ANDROID_NDK_HOME="${1:-${ANDROID_NDK_HOME:-}}"
ANDROID_NDK_HOME="${ANDROID_NDK_HOME//\\//}"
if [ -z "${ANDROID_NDK_HOME:-}" ]; then
  SDK="${ANDROID_SDK_ROOT:-${LOCALAPPDATA:-}/Android/Sdk}"
  SDK="${SDK//\\//}"
  ANDROID_NDK_HOME="$(ls -d "$SDK"/ndk/* 2>/dev/null | sort -V | tail -1 || true)"
fi
if [ -z "$ANDROID_NDK_HOME" ] || [ ! -d "$ANDROID_NDK_HOME" ]; then
  echo "未找到 Android NDK，请设置 ANDROID_NDK_HOME" >&2
  exit 1
fi

case "$(uname -s)" in
  MINGW*|MSYS*|CYGWIN*) HOST="windows-x86_64" ;;
  Darwin*) HOST="darwin-x86_64" ;;
  *) HOST="linux-x86_64" ;;
esac
TC="$ANDROID_NDK_HOME/toolchains/llvm/prebuilt/$HOST/bin"
export AR="$TC/llvm-ar"
export RANLIB="$TC/llvm-ranlib"

build_one() {
  local target="$1" cc="$2" abi="$3" linker_var="$4"
  echo "==> 编译 $target -> $abi/libcampus_mobile.so"
  local driver="$TC/$cc"
  if [ -f "$driver.cmd" ]; then driver="$driver.cmd"; fi
  local ar="$TC/llvm-ar"
  if [ -f "$ar.exe" ]; then ar="$ar.exe"; fi
  export CC="$driver"
  export AR="$ar"
  export "$linker_var=$driver"
  cargo build --manifest-path "$ROOT/Cargo.toml" -p campus-mobile --release --target "$target"
  mkdir -p "$JNI/$abi"
  cp "$ROOT/target/$target/release/libcampus_mobile.so" "$JNI/$abi/libcampus_mobile.so"
}

rustup target add aarch64-linux-android armv7-linux-androideabi x86_64-linux-android
build_one aarch64-linux-android aarch64-linux-android27-clang arm64-v8a CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER
build_one armv7-linux-androideabi armv7a-linux-androideabi27-clang armeabi-v7a CARGO_TARGET_ARMV7_LINUX_ANDROIDEABI_LINKER
build_one x86_64-linux-android x86_64-linux-android27-clang x86_64 CARGO_TARGET_X86_64_LINUX_ANDROID_LINKER
echo "==> Android Rust 库已就绪：$JNI"
