# Hiên Truyện Mobile

A Vietnamese-first guest manga reader. Android and iOS render the same Rust/GPUI views through [Parallax 0.8](https://github.com/xuckless/parallax). No embedded website. See [PRODUCT.md](PRODUCT.md) for scope and [DESIGN.md](DESIGN.md) for the mobile design.

## Run it

1. Install Rust 1.100 or newer and the pinned packaging tool:

   ```sh
   cargo install cargo-parallax --version 0.8.0 --locked --features resvg/raster-images
   ```

   The raster feature is required for the PNG artwork embedded in the launcher icon.

2. From this repository, choose a platform:

   | Platform | Prerequisites | Run |
   | --- | --- | --- |
   | Android 9+ | JDK 17+, Android SDK 35, platform-tools, NDK 27.1.12297006, `ANDROID_HOME`, one connected device or running emulator | `rustup target add aarch64-linux-android x86_64-linux-android`, then `cargo parallax run android` |
   | iOS 17+ | macOS with Xcode, an installed and booted iOS simulator | `rustup target add aarch64-apple-ios-sim aarch64-apple-ios`, then `cargo parallax run ios` (Apple Silicon) |
   | Windows desktop preview | Visual Studio Build Tools with the C++ toolchain | `cargo run --locked` |

   Android requires both Rust targets because the default APK contains ARM64 and x86_64. On Intel Macs use `x86_64-apple-ios` for the simulator. A local run on a physical iPhone needs a configured Apple development team (`ios.team` in `parallax.toml`). Use `cargo parallax build android --apk` for a debug APK or `cargo parallax build ios` for a device bundle.

## Debug with MuMuPlayer on Windows

Start your MuMu instance. In PowerShell, run the commands below from its `nx_main` directory (or use copies of `adb` and `mumu-cli` on your `PATH`). Replace `0` with the instance index and use the serial printed by `adb devices` if it differs from the example.

```powershell
.\mumu-cli.exe adb -v 0 -c connect
.\adb.exe devices
.\adb.exe -s 127.0.0.1:16384 install -r 'C:\path\to\mangam-mobile-debug.apk'
.\adb.exe -s 127.0.0.1:16384 shell am start -n online.hientruyen.reader/io.github.xuckless.parallax.ParallaxActivity
.\adb.exe -s 127.0.0.1:16384 logcat -b crash -d
```

Use the APK from GitHub Actions if Parallax 0.8.0 reports `no package with manifest` on Windows: the CLI can miscompare the canonical Windows path with Cargo's manifest path. Rebuild older debug APKs if they crash during Vulkan startup in MuMu.

## Build APK and IPA on GitHub Actions

Once this repo and its [workflow](.github/workflows/build-mobile.yml) are on GitHub's default branch:

1. Open **Actions → Build mobile packages → Run workflow** and leave **`sign_ios`** unchecked. This builds both platforms without signing secrets.
2. Download `hien-truyen-android-debug` from the run's **Artifacts**. The APK is debug-signed and supports ARM64 and x86_64. The default iOS artifact, `hien-truyen-ios-unsigned-app`, is an unsigned device build and cannot be installed as-is.

To get an installable iOS IPA for registered test devices:

1. In **Settings → Environments**, create `ios-signing` and allow deployments only from trusted branches (such as `main`).
2. Add these environment secrets. Use an Apple Distribution certificate exported with its private key and a matching ad hoc profile for `online.hientruyen.reader` that includes the target devices' UDIDs. Store the Base64 values in GitHub Secrets only; Base64 is not encryption.

   | Secret | Value |
   | --- | --- |
   | `IOS_CERTIFICATE_P12_BASE64` | Base64-encoded Apple Distribution `.p12` |
   | `IOS_CERTIFICATE_PASSWORD` | Password used to export the `.p12` |
   | `IOS_PROVISIONING_PROFILE_BASE64` | Base64-encoded ad hoc `.mobileprovision` |

3. Run the workflow with **`sign_ios`** checked. Download `hien-truyen-ios-ad-hoc` from **Artifacts**. Nothing is submitted to either app store.

## Gateway

The default origin is `https://hientruyen.online`. Set the **build-time** environment variable `HIEN_TRUYEN_GATEWAY` to an alternate HTTPS origin before running Cargo or Parallax. An origin is a scheme and host (with optional port), not a `/v1` path.

The app uses the existing public catalog, chapter-list, access, and paginated reader endpoints. It uses signed image URLs as issued, does not store them on disk, and reissues the page request when the reader taps **Tải lại ảnh**. It preserves the server's page order, including group credits and donation cards. It does not send sign-in credentials or bypass verification: a gateway that requires sign-in or a human verification flow for chapter images will block native guest reading. Use a deployment where approved guest reading through this client is supported; do not disable production safeguards to unblock the MVP.

See [Account and Turnstile configuration](docs/auth-configuration.md) for the verified web/backend settings, a staging checklist, and what is still needed before the native app can sign in.

## Verify

```sh
cargo fmt --check
cargo test --locked
```

On each mobile OS, verify a phone and a tablet in both light and dark appearance. Open recent titles, search for a Vietnamese title with accents, select a chapter, exercise system Back and large text, page forward and back, and check the permitted and denied guest states against the deployment. The Windows preview is not a substitute for this device pass.

## Asset provenance

`assets/mark.avif` is the unmodified `public/icons/logo-192.avif` from the sibling Hiên Truyện web project. `assets/icon.svg` places a PNG transcode of that mark on the app's pearl background. Covers and chapter artwork are supplied by the gateway; no catalog artwork is bundled.
