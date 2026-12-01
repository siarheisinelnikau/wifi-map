# WifiMap 0.2.1 Preview

This preview updates the first-run experience on Windows and Android and lets a second Windows launch reopen the existing workspace.

## Improved

- Windows uses one workspace per user profile. A second launch restores the existing window and opens a requested project through the same unsaved-changes confirmation as the Open button.
- The launch screens and application icons share a blue floor-plan and Wi-Fi mark. Windows shows it while opening the initial project when loading takes time. Android uses the system launch screen across supported Android versions.
- The empty Windows workspace highlights floor-plan import and keeps the example project alongside it. The Android header keeps Settings visible while the document toolbar scrolls.
- The Windows Settings footer and both apps' license details reflect the GPL-3.0 license included in the repository.

## Fixed

- The offline Android preview stores and aligns its resource table so Android 11 and later can install it.

## Build outputs

- `WifiMap-v0.2.1.exe` is the portable Windows x64 application.
- `WifiMap-v0.2.1-debug.apk` is the Android development preview built by the offline release recipe. Android packages require the same signing certificate for an in-place update.
- SHA-256 files accompany the locally packaged binaries.

[Changes since 0.2.0](https://github.com/siarheisinelnikau/wifi-map/compare/v0.2.0...main)
