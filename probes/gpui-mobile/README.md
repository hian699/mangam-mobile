# GPUI Kit mobile probe

This is a separate application (`online.hientruyen.probe`). It uses the real GPUI Kit 0.13.0 button and changes its status text on a tap. It does not use Parallax, access the gateway, or include authentication. The existing reader still builds separately.

## Prepare the backend

From the repository root:

```sh
bash probes/gpui-mobile/prepare-backend.sh
```

This checks out a pinned Longbridge revision under the ignored `target/` directory and applies `android-gpui-pre-0.3.16.patch`. The released `gpui-pre-mobile` 0.1.0 uses `gpui-pre` 0.3.5; the pinned revision used 0.3.10 before the patch. Kit 0.13.0 requires 0.3.16. The patch adapts the surface and texture-atlas APIs and matches GPUI's AccessKit version. It also disables optional GPU debug labels (not validation) to prevent a MuMu Vulkan driver crash and drains foreground tasks without holding the platform state lock, so GPUI can open its window asynchronously. The upstream offscreen renderer is not enabled. iOS uses the published `gpui-pre-ios` 0.3.16 rather than the patched Android backend.

The Android probe registers [Noto Sans Regular](https://github.com/notofonts/noto-fonts/blob/ffebf8c1ee449e544955a7e813c54f9b73848eac/hinted/ttf/NotoSans/NotoSans-Regular.ttf) before Kit initialization so GPUI has a fallback when desktop fonts are absent. The unmodified font is distributed with its [SIL Open Font License](assets/NotoSans-LICENSE.txt).

## Android

Install JDK 17+, Gradle 9.8.2, Android SDK 35, NDK 27.1.12297006, `cargo-ndk` and `adb`. Set `ANDROID_HOME` to the SDK. From the repository root:

```sh
rustup target add aarch64-linux-android x86_64-linux-android
probe=probes/gpui-mobile
cargo ndk -t arm64-v8a -t x86_64 -P 28 \
  -o "$probe/android/build/generated/gpui/jniLibs" \
  build --manifest-path "$probe/Cargo.toml" --locked --lib
gradle -p "$probe/android" assembleDebug
adb install -r "$probe/android/build/outputs/apk/debug/hien-truyen-gpui-probe-debug.apk"
adb shell am start -n online.hientruyen.probe/dev.gpui.mobile.GpuiInputActivity
```

Tap **Kiểm tra thao tác**. The line above it should change from **GPUI Kit 0.13.0** to **Đã nhận thao tác**. Background and reopen the app, then tap again to check that input still reaches GPUI. If launch fails, use `adb logcat -b crash -d`.

## iOS simulator (Apple Silicon)

Run on macOS with Xcode, the Metal toolchain and a booted simulator. This tests the stock UIKit host only, not a SwiftUI or Liquid Glass shell.

```sh
rustup target add aarch64-apple-ios-sim
probe=probes/gpui-mobile
export IPHONEOS_DEPLOYMENT_TARGET=17.0
cargo build --manifest-path "$probe/Cargo.toml" --locked \
  --target aarch64-apple-ios-sim --bin hien-truyen-gpui-probe \
  --target-dir target/gpui-kit-probe-ios
bundle=target/gpui-kit-probe-ios/HienTruyenProbe.app
mkdir -p "$bundle"
cp "$probe/ios/Info.plist" "$bundle/Info.plist"
cp target/gpui-kit-probe-ios/aarch64-apple-ios-sim/debug/hien-truyen-gpui-probe "$bundle/"
xcrun simctl install booted "$bundle"
xcrun simctl launch booted online.hientruyen.probe
```

## When to replace the reader host

1. Run the button test on Android and iOS. Check lifecycle, safe areas, appearance and accessibility before porting screens. Add an actual Kit input to test Vietnamese IME composition before moving sign-in.
2. Port Home, Discovery, Detail and Reader while retaining scroll restoration and server-authorized image batches. Match the reference shelves and brand palette using Kit theme tokens. Start with the flat Kit theme on Android; evaluate Material adapters after device validation.
3. On iOS, prove GPUI can render inside a UIKit/SwiftUI container without taking over the app's window. The stock iOS backend creates its own window and root controller; the probe does not solve embedding. Keep native navigation standard on older OS versions and respect Reduce Transparency. Do not replace the renderer just for a glass effect.
4. Wire native account state and the first-party browser Turnstile handoff. Keep gateway access decisions, CSRF and signed images intact. Only replace the production APK/IPA pipeline after both new hosts pass device tests.
