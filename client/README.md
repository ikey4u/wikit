# Wikit clients

The desktop application uses GPUI Kit 0.9.1 and zebkit 0.7.0. Android uses Kotlin and Jetpack Compose, and iOS uses SwiftUI. Dictionary HTML and previews use the official zebkit 0.7.1 Viewer on each phone platform. The mobile SDK wraps Android System WebView and WKWebView. The desktop embeds zebkit's Chromium engine.

Both interfaces call the same client service for dictionary loading, lookup,
import, history, favorites, notes, settings and HTML previews. Desktop uses typed
Rust requests scheduled on GPUI's background executor; mobile calls the JSON
adapter through JNI on Android and a C ABI on iOS. The app id `com.zhqli.wikit`, `client.json` format
and private data locations are preserved. `--data-dir` selects an isolated desktop
profile for testing; existing `[cltcfg].uris` can be reused on first launch.

## Develop

From the repository root:

```sh
mise trust
mise install
mise run check
mise run test
mise run check:native
mise run desktop
mise run desktop -- --dictionary /absolute/path/dictionary.wikit --word hello
mise exec -- scripts/wikit.sh run ios
mise exec -- scripts/wikit.sh run android
mise exec -- scripts/wikit.sh test android
mise exec -- scripts/wikit.sh test ios
mise run package:desktop
mise exec -- scripts/wikit.sh package android
mise run smoke:desktop
```

The desktop wrapper also supports `scripts/wikit.sh check desktop`, `test desktop`
and `package desktop`. `mise run desktop:zebkit` is an alias for the GPUI desktop.
The smoke test creates an isolated real dictionary, checks embedded CSS/JavaScript
and relative CSS/image/font resources in Chromium, captures a nonblank page, and
exits. It needs a display; on Linux it uses Xvfb automatically when installed and
`DISPLAY` is absent. Restricted CI hosts can opt into `--no-sandbox` for this test.

macOS desktop requires macOS 15+ and Xcode Command Line Tools. Windows requires
Windows 10+, the MSVC toolchain and Windows SDK; Cargo enables the static C runtime
for Chromium's sandbox subprocess startup. Linux needs GPUI's build libraries and
a working Vulkan driver (Mesa software rendering can be used for CI). For Ubuntu:

```sh
sudo apt-get install libfontconfig-dev libwayland-dev libxkbcommon-x11-dev \
  libx11-xcb-dev libssl-dev libzstd-dev libvulkan1 mesa-vulkan-drivers
```

Desktop uses X11, or XWayland in a Wayland session, because zebkit's native page
attachment uses X11 child windows. GPUI Fast composition surfaces keep pages in
the content area on Linux and macOS; Windows uses a native child HWND with GPUI
DirectComposition disabled. Switching pages hides the browser and restores it
with the appropriate dictionary/preview. Native mouse, scrolling, selection and
keyboard input stay in Chromium; reserved application shortcuts return to GPUI.

Android requires API 29 or later for the zebkit AAR. Use JDK 17, SDK 35 and NDK 27.2.12479018. Run `mise run setup:android` before building. The Gradle wrapper builds ARM64 and x86-64 JNI libraries. Connect an emulator or device for instrumentation tests.

iOS uses Xcode on an Apple Silicon Mac, XcodeGen, and the Rust targets `aarch64-apple-ios` and `aarch64-apple-ios-sim`. Install XcodeGen with `brew install xcodegen`. Use `scripts/wikit.sh run ios` to install and launch on an available iPhone simulator. Set `IOS_SIMULATOR_UDID` to select a specific one. The project is generated in `client/mobile/ios`. To repeat the iPad checks, use `xcrun simctl list devices available` to find its simulator UUID, then run `IOS_SIMULATOR_UDID=<UUID> scripts/wikit.sh test ios`. The test runner starts two loopback services. The UI test downloads a local MDX, connects to the Wikit server, switches between the two same-name books and taps both the archived MP3 and the external WAV in each entry.

Both builds use the pinned SDK archives verified by `scripts/mobile-sdk.py`. For offline builds set `ZEBKIT_ARCHIVES` to a directory containing the official compressed releases. Android and iOS tests use the same two dictionaries under `client/mobile/fixtures`. First lacks the word cat and Second contains it.

## Dictionary content and data

The desktop serves local HTML and its resources through the internal `wikit-page:`
scheme. A local base URL is mapped to the dictionary's canonical directory; paths
and symlinks escaping the allowed directory are rejected. Remote HTTP(S) bases
are preserved. Dictionary CSS and JavaScript remain authored content; appearance
settings change the app chrome without injecting replacement dictionary colors.

In Library, import a Wikit, MDX, StarDict, DICT or XDXF dictionary or connect a Wikit server base URL. A server
uses `/wikit/list`, `query`, `style`, `script` and the per-dictionary resource base
when available. Older servers retain the legacy base fallback. URL prefixes,
encoded queries and HTTP Basic credentials remain supported; source lists hide
credentials.

On desktop, open or drop the main file and keep its companions in the same directory.
On mobile, select the main file and its companions together in the system file picker.
For a download, enter the URL of the main file. For a live catalog, enter the Wikit
server base URL. See [dictionary formats and media limits](../docs/dictionary-formats.md).

Desktop provides Search, Favorites, History, Notes, Library and Preview, with
back/forward reading, theme preferences and live HTML preview. Cmd/Ctrl+F focuses
search, Cmd/Ctrl+1..6 changes pages, Cmd/Ctrl+S saves notes, and Alt+Left/Right
revisits the current reading trail. Mobile uses platform navigation, a system file importer, and native search and reading controls.

## Packaging and verification

`scripts/package-desktop.py` builds the Rust application and bundles the matching
published zebkit engine. It produces `Wikit.app` on macOS or a portable `Wikit/`
directory on Linux/Windows. The macOS compatibility entry `package-macos.py` calls
the same packager. The macOS app includes an
ICNS icon and is signed ad hoc and verified, without notarization. Chromium's
engine and helper must travel with the executable. Linux system libraries and a
GPU driver remain runtime prerequisites; the portable directory does not bundle
them. Windows portable packaging includes the engine DLL, helper, data and locales.

Release CI continues distributing macOS ARM64 and Android ARM64 apps plus tools.
Linux/Windows desktop builds have local packaging entry points; adding signed
release artifacts for those targets is a separate release decision. Source checks
and headless tests do not certify native rendering, OS signing, input methods or
mobile device behavior. Validate each target on its actual OS before shipping.
