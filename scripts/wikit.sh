#!/usr/bin/env bash
set -euo pipefail
project_dir="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
client_dir="$project_dir/client"
action="${1:-run}"
platform="${2:-desktop}"
if [[ $# -ge 2 ]]; then shift 2; else set --; fi
case "$platform" in
  desktop)
    case "$action" in
      run) exec cargo run --manifest-path "$project_dir/Cargo.toml" --locked -p wikit-desktop -- "$@" ;;
      package) exec python3 "$project_dir/scripts/package-desktop.py" "$@" ;;
      check) exec cargo check --manifest-path "$project_dir/Cargo.toml" --locked -p wikit-desktop "$@" ;;
      test) exec cargo test --manifest-path "$project_dir/Cargo.toml" --locked -p wikit-desktop "$@" ;;
      *) echo 'Action must be run, package, check or test' >&2; exit 2 ;;
    esac ;;
  android)
    cd "$client_dir/mobile/android"
    case "$action" in
      run) ./gradlew installDebug "$@" && exec adb shell am start -n com.zhqli.wikit/.MainActivity ;;
      package|check) exec ./gradlew assembleDebug "$@" ;;
      test) exec ./gradlew connectedDebugAndroidTest "$@" ;;
    esac ;;
  ios)
    cd "$client_dir/mobile/ios"
    python3 "$project_dir/scripts/mobile-sdk.py" ios
    xcodegen generate
    project=(-project Wikit.xcodeproj -scheme Wikit)
    case "$action" in
      package) exec xcodebuild "${project[@]}" -destination 'generic/platform=iOS' archive "$@" ;;
      check) exec xcodebuild "${project[@]}" -destination 'generic/platform=iOS Simulator' build "$@" ;;
      run|test)
        udid="${IOS_SIMULATOR_UDID:-$(xcrun simctl list devices available -j | python3 -c 'import json,sys; print(next(d["udid"] for ds in json.load(sys.stdin)["devices"].values() for d in ds if d["name"].startswith("iPhone")))')}"
        if [[ "$action" == test ]]; then exec python3 "$project_dir/scripts/test-ios.py" xcodebuild "${project[@]}" -destination "id=$udid" -parallel-testing-enabled NO test "$@"; fi
        xcrun simctl bootstatus "$udid" -b
        products="$project_dir/target/ios-build"
        xcodebuild "${project[@]}" -destination "id=$udid" -derivedDataPath "$products" build "$@"
        xcrun simctl install "$udid" "$products/Build/Products/Debug-iphonesimulator/Wikit.app"
        exec xcrun simctl launch "$udid" com.zhqli.wikit ;;
    esac ;;
esac
echo 'Usage: wikit.sh [run|package|check|test] [desktop|ios|android] [options]' >&2
exit 2
