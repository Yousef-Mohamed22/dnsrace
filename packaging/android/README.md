# dnsrace Android packaging

dnsrace 0.9.2 ships as one universal APK. By default the release workflow signs
it with a generated debug keystore; configuring the Android signing secrets
produces a release-key-signed APK instead. It is a 100% Rust application built
with `cargo-apk` 0.10 and an `android-native-activity` entry point. There is no
Java/Kotlin code, no `VpnService`, no root, and no background service: Android
is a benchmark and guided-setup app only.

## Toolchain

- JDK 27
- Android SDK platform 37.2, build-tools 37.0.0, platform-tools 37.0.3
- Android NDK 30.0.16248370 (`r30`), required for compile SDK 37
- Rust targets `armv7-linux-androideabi`, `aarch64-linux-android`,
  `x86_64-linux-android`
- `cargo-apk` 0.10.0

Point the build at the SDK and NDK:

```sh
export ANDROID_HOME="$HOME/Android/Sdk"
export ANDROID_NDK_HOME="$HOME/Android/android-ndk-r30"
```

Android CLI (`android sdk`) installs platform 37.2 as `platforms/android-37.2`,
while `cargo-apk` 0.10 only scans integer platform directories. Install the
packages and link the platform directory after setup:

```sh
android sdk install \
  platforms/android-37.2 \
  build-tools/37.0.0 \
  ndk/30.0.16248370
ln -sfn android-37.2 "$ANDROID_HOME/platforms/android-37"
```

The Android CLI ships with current command-line tools (22.0+); the legacy
`sdkmanager` command is deprecated.

NDK r27c tops out at platform 35; cargo-apk rejects API 37 with it. Use r30 or
newer.

## Build

`[package.metadata.android]` in `Cargo.toml` pins package
`io.github.yousef_mohamed22.dnsrace`, minSdk 26 (Android 8.0), target and
compile SDK 37, and the three ABIs in one APK. `target_sdk_version` also
selects the compiled-against `platforms/android-37/android.jar` (linked to
37.2); cargo-apk 0.10 has no separate `compile_sdk` key.

```sh
cargo run -p xtask -- icons
cargo apk build --lib
mkdir -p dist
cp target/debug/apk/dnsrace.apk dist/dnsrace-0.9.2-android-debug.apk
aapt2 dump badging dist/dnsrace-0.9.2-android-debug.apk
```

`--lib` is required because the crate also has a desktop binary; without it
cargo-apk would try to package `src/main.rs` as well.

The debug-signed dev APK is large and slow. For a phone, build the optimized
release profile and sign it with the debug keystore:

```sh
export CARGO_APK_RELEASE_KEYSTORE="$HOME/.android/debug.keystore"
export CARGO_APK_RELEASE_KEYSTORE_PASSWORD=android
cargo apk build --lib --release
cp target/release/apk/dnsrace.apk \
  dist/dnsrace-0.9.2-android-release-debugkey.apk
```

`[profile.release]` uses `lto`, `codegen-units = 1`, and `strip = true`, and
`[package.metadata.android]` sets `strip = "strip"` for the native libraries;
the result is about 15 MB instead of the much larger debug APK. Release APKs
compress the `.so` files, so `[package.metadata.android.application]` sets
`extract_native_libs = true`. Put it under `application`, not at the top level
of `[package.metadata.android]`, or cargo-apk silently ignores it and install
fails with `Failed to extract native libraries, res=-2`.

Both APKs are debug-key signed (`~/.android/debug.keystore`, generated on first
use). They install normally on Android 8.0+ and in Waydroid (the x86_64 ABI is
included for that reason), but they are not suitable for Play Store
distribution.

## Release signing

The release workflow reads a real keystore from the CI secrets
`ANDROID_KEYSTORE_BASE64`, `ANDROID_KEYSTORE_PASSWORD`, `ANDROID_KEY_ALIAS` and
`ANDROID_KEY_PASSWORD`. When `ANDROID_KEYSTORE_BASE64` is present it decodes the
keystore, passes `CARGO_APK_RELEASE_KEYSTORE` and the other signing variables
to `cargo-apk`, and publishes `dnsrace-0.9.2-android.apk`.

When the keystore secret is absent, the workflow generates a temporary debug
keystore and publishes `dnsrace-0.9.2-android-release-debugkey.apk` instead;
it does not fail the release. The larger development artifact
`dnsrace-0.9.2-android-debug.apk` is built manually with the debug command
above. Both fallback artifacts are debug-key signed and not suitable for Play
Store distribution.

## Phone testing

```sh
adb install -r dist/dnsrace-0.9.2-android-release-debugkey.apk
adb shell am start -W -n \
  io.github.yousef_mohamed22.dnsrace/android.app.NativeActivity
```

On HyperOS, enable **Install via USB** first. Use plain `adb install -r`;
`adb install -g` fails on this device.

## Resources

`packaging/android/res` contains:

- legacy `mipmap-*/ic_launcher.png` icons at 48/72/96/144/192 px;
- `mipmap-*/ic_launcher_foreground.png` adaptive foregrounds inside the
  centred 66 dp safe zone;
- `mipmap-anydpi-v26/ic_launcher.xml` with the deep-ink background colour;
- `drawable/ic_launcher_monochrome.xml` for Android 13 themed icons.

Everything is regenerated from the two SVG sources by
`cargo run -p xtask -- icons`; do not edit the PNGs by hand.

## Android behaviour

The app can:

- benchmark resolvers over UDP, TCP, DoT, and DoH using `INTERNET`;
- read the active network's DNS servers through
  `ConnectivityManager`/`LinkProperties` using `ACCESS_NETWORK_STATE`;
- copy a DoT hostname, open Private DNS settings (Android 9+), open Wi-Fi
  settings (Android 8.0/8.1), and share a text report.

It never changes DNS itself and never requests storage or VPN permissions.
