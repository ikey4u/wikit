#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
case "$1" in
android)
    python3 scripts/mobile-sdk.py android
    export ANDROID_NDK_HOME="${ANDROID_NDK_HOME:-${ANDROID_HOME:?}/ndk/27.2.12479018}"
    IFS=, read -ra abis <<< "$2"
    toolchains=("$ANDROID_NDK_HOME"/toolchains/llvm/prebuilt/*/bin)
    bin="${toolchains[0]}"
    for abi in "${abis[@]}"; do
        case "$abi" in
            arm64-v8a) triple=aarch64-linux-android; key=AARCH64_LINUX_ANDROID ;;
            x86_64) triple=x86_64-linux-android; key=X86_64_LINUX_ANDROID ;;
            *) echo "Unsupported Android ABI: $abi" >&2; exit 2 ;;
        esac
        compiler="$bin/${triple}29-clang"
        env "CC_${triple//-/_}=$compiler" "AR_${triple//-/_}=$bin/llvm-ar" \
            "CARGO_TARGET_${key}_LINKER=$compiler" cargo build --locked --release --target "$triple" -p wikit-mobile
        dest="client/mobile/android/build/rust/$abi"
        mkdir -p "$dest"
        cp "target/$triple/release/libwikit_mobile.so" "$dest/"
    done
    ;;
ios)
    case "${PLATFORM_NAME:-iphonesimulator}" in
      iphoneos) triple=aarch64-apple-ios ;;
      iphonesimulator) triple=aarch64-apple-ios-sim ;;
      *) exit 2 ;;
    esac
    cargo rustc --locked --release --target "$triple" -p wikit-mobile --crate-type staticlib
    ;;
esac
