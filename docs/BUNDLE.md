# Packaging (`crates/bundle/`)

`fluyer-bundle` is a build-time tool, never linked into the app. It wraps an
already-built release binary in a platform bundle.

```
cargo build --release
cargo run -p fluyer-bundle -- macos      # -> target/Fluyer Light.app

cargo build --release --target aarch64-linux-android --lib
cargo run -p fluyer-bundle -- android    # -> target/fluyer-light.apk
```

## macOS (`macos()`)
- `target/Fluyer Light.app/Contents/{Info.plist,MacOS/fluyer-light,Resources/}`.
- `Info.plist`: `CFBundleExecutable fluyer-light`, `CFBundleIdentifier dev.fluyer.light`,
  `CFBundlePackageType APPL`, `LSMinimumSystemVersion 11.0`, `NSHighResolutionCapable`.
  Version comes from `CARGO_PKG_VERSION` of the tool crate, not the app's.
- **Ad-hoc signed**: `codesign --force --sign - --timestamp=none`. No Developer ID, no
  notarisation. Apple Silicon refuses to run a *completely* unsigned Mach-O, so ad-hoc is
  the "unknown signer" that still executes; Intel accepts it too.
- Gatekeeper on a *different* Mac still blocks the first launch of an un-notarised app:
  right-click -> Open, or
  `xattr -dr com.apple.quarantine "/Applications/Fluyer Light.app"`.
- Install: `cp -R "target/Fluyer Light.app" /Applications/`.

## Traps
- Rebuild and re-run the tool after changing `src/`; it only copies the existing binary.
- `--deep` is not needed (one Mach-O, no nested bundles); adding it does not fix Gatekeeper.
- The .app is ad-hoc (`flags=0x2(adhoc)`), so each rebuild changes the signature hash: a
  previously granted "Open anyway" may need repeating.

## Android (`android()`)
- `target/fluyer-light.apk`: `NativeActivity` (`hasCode="false"`, zero Java/Gradle), `lib/arm64-v8a/libfluyer_light.so`.
- Packaged via `aapt2` + `zip` + `zipalign` + `apksigner` (auto-generates `~/.android/debug.keystore` if missing).
- Install: `adb install -r target/fluyer-light.apk`.
