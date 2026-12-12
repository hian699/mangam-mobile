#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/../.."
target=${1:-aarch64-apple-ios-sim}
case "$target" in
  aarch64-apple-ios) sdk=iphoneos; platform=iPhoneOS ;;
  aarch64-apple-ios-sim|x86_64-apple-ios) sdk=iphonesimulator; platform=iPhoneSimulator ;;
  *) printf 'Unsupported iOS target: %s\n' "$target" >&2; exit 2 ;;
esac
export SDKROOT=$(xcrun --sdk "$sdk" --show-sdk-path)
export IPHONEOS_DEPLOYMENT_TARGET=17.0
export CARGO_TARGET_DIR=target/mobile-ios
cargo build --release --locked --target "$target" --bin hien-truyen-reader
bundle="$CARGO_TARGET_DIR/$target/HienTruyen.app"
mkdir -p "$bundle"
cp mobile/ios/Info.plist "$bundle/Info.plist"
/usr/libexec/PlistBuddy -c "Add :CFBundleSupportedPlatforms array" -c "Add :CFBundleSupportedPlatforms:0 string $platform" "$bundle/Info.plist"
install -m 755 "$CARGO_TARGET_DIR/$target/release/hien-truyen-reader" "$bundle/hien-truyen-reader"
if [[ $sdk == iphonesimulator ]]; then codesign --force --sign - "$bundle"; fi
printf '%s\n' "$bundle"
