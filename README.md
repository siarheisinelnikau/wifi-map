# WifiMap

WifiMap maps Wi-Fi observations onto a floor plan. Import a PNG or JPEG, calibrate the scale, choose an access point, and record measurements around the room. Open the example project to try the workflow without scanning.

The Windows and Android apps read and write the same `.wifimap` project format. Both support survey sessions, before-and-after comparisons, and self-contained SVG reports.

## Windows

![WifiMap workspace on Windows](docs/windows-workspace.png)

![WifiMap settings on Windows](docs/windows-settings.png)

Windows 10 and 11 x64 are supported. Run the portable executable directly. Opening a project from another launch sends it to the existing window. At launch, the walls of a steel floor plan draw in, a map pin drops onto the router and a Wi-Fi heat map blooms before the workspace opens from the pin. Click or press Esc to open the workspace at once.

The Windows app restores the main window within the available desktop work area. In **Settings → Appearance**, choose **Dark** or **Light**. New profiles start in Dark, and either choice is saved on both platforms.

## Android

![WifiMap workspace on Android](docs/android-workspace.png)

![WifiMap settings on Android](docs/android-settings.png)

Android 8.0 or later is supported. Wi-Fi scans run on request in the foreground and require Android's Wi-Fi and location permissions. Android reports received signal strength (RSSI). Some metrics available on Windows are unavailable in Android scans.

On Android the same scene follows the system splash screen: the steel plan draws in, the pin drops onto the router and the heat map blooms before the workspace opens from the pin. Tap or press Back to open the workspace at once. On either platform, clear **Show splash screen on launch** under **Settings → Appearance** to open the workspace directly. The app also skips the animation when you enable **Reduce motion** in WifiMap or disable animations in the operating system.

The preview APK is development-signed and uses the separate `com.siarheisinelnikau.wifimap.debug` package. An in-place update must use the same signing certificate.

## Downloads and source

- [Published previews](https://github.com/siarheisinelnikau/wifi-map/releases)
- [Build artifacts](https://github.com/siarheisinelnikau/wifi-map/actions)
- [WifiMap 0.2.5 preview notes](docs/release-notes-v0.2.5.md)
- [WifiMap 0.2.4 preview notes](docs/release-notes-v0.2.4.md)
- [WifiMap 0.2.3 Windows preview notes](docs/release-notes-v0.2.3.md)
- [WifiMap 0.2.2 Windows preview notes](docs/release-notes-v0.2.2.md)
- [WifiMap 0.2.1 preview notes](docs/release-notes-v0.2.1.md)
- [GPL-3.0 license](LICENSE)
