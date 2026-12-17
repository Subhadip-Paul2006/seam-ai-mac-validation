# Seam

**A private, 100% local screen helper for PS4 — review a Git correction, recover a visible table, or draft a reply without opening a browser.** Seam reads a single source you choose. Local Tesseract 5 OCR and a small deterministic classifier return one editable result or an explicit “No clear match.” When no task matches, choose **Review detected text** to inspect and edit ordinary text. Seam never runs the suggested command or sends mail, and nothing is sent over the network.

Built for **PS4: A private AI helper that sees your screen**. This is a **review branch**: the live three-app demo, the strict 1,500 ms target, and independent network/retention audits should be recorded on the packaged release build. Start with the [Setup Guide (`SETUP.md`)](SETUP.md), [progress](docs/progress.md), [acceptance matrix](docs/acceptance-matrix.md), [the operator guide](docs/demo.md), and [the evidence procedure](docs/verification.md).

> [!CAUTION]
> **REQUIRED SECURITY & SYSTEM ACCESS NOTICE — READ BEFORE TESTING:**
> Because this is an **unsigned local review build** that captures your screen and registers global hotkeys, your operating system's built-in protections will block it by default. **To test Seam, you must bypass/override local OS security gates (e.g., macOS Gatekeeper / `xattr -cr`, Windows SmartScreen, and unsigned-app warnings) and grant the application full required system permissions (Screen Recording / screen sharing access) on your computer.** If any of these OS safety restrictions remain enabled or access is withheld, window capture will be denied and the app will **not** work. Only test this build in a disposable or controlled environment without sensitive personal data.

## Quick Links to Setup (`SETUP.md`)

- [PS4 Problem Statement Alignment](SETUP.md#ps4-problem-statement-alignment)
- [Hardware Environments (Apple M3 · 24 GB / 1 TB & Windows i5 12th Gen · 8 GB · RTX 2050)](SETUP.md#hardware-environments)
- [Common Prerequisites](SETUP.md#common-prerequisites)
- [macOS Setup (Apple M3)](SETUP.md#macos-setup)
- [Windows Setup (Intel i5 12th Gen · RTX 2050)](SETUP.md#windows-setup)
- [Linux Setup (X11 & Wayland)](SETUP.md#linux-setup)
- [Running the Three-App Demo](SETUP.md#running-the-three-app-demo)
- [Latency & Zero-Network Verification](SETUP.md#latency-and-zero-network-verification)
- [Verification Commands](SETUP.md#verification-commands)
- [Troubleshooting](SETUP.md#troubleshooting)

## Try it

1. Prepare the local runtime below (or follow [macOS Setup](SETUP.md#macos-setup) / [Windows Setup](SETUP.md#windows-setup)). Launch Seam and wait for **Local reader**.
2. In Windows, macOS, or X11, focus a different app’s visible window. Use the **Shortcut** shown in Seam. The first choice is **Ctrl + Shift + J** on macOS and **Ctrl + Shift + Space** on Windows and X11. If a shortcut is taken or opens another app, try a different preset. Capture starts immediately on the hotkey. Closing or minimizing the window keeps Seam running; choose **Quit** to exit.
3. On Wayland, follow the portal shortcut dialog or use **Choose source**. Select one source each time and check what is included. The timing breakdown shows the system picker interval within capture time. No permission means no result. Do not choose personal content for a demo.
4. Review the suggestion. Edit draft text or table cells as needed. **Esc** while Seam is focused clears the preview. Copy or Save starts a separate native review. Confirm the exact content and destination, or cancel. Existing files cannot be overwritten.

Clipboard managers and sync folders may retain or transmit approved outputs. Use a local destination and disable syncing for the demonstration. Use **Quit** to release the shortcut. See [Running the Three-App Demo](SETUP.md#running-the-three-app-demo) for the three-app walkthrough.

## Build prerequisites

Use **Rust 1.95.0** with rustfmt and Clippy, **Node 22.22.3**, **npm 10.9.8**, and Python 3.10+ (see [Common Prerequisites](SETUP.md#common-prerequisites)). Check out the whole tree including the lockfiles, local English model, fixtures, notices, and icons. Install compiler and OS libraries once on a build machine. Runtime has no package-manager or Python requirement.

| Target | Toolchain, Hardware Profile & Offline Prerequisites | Status | Setup Guide |
| --- | --- | --- | --- |
| **Windows 10 1903+ x64** | **Target profile: Intel Core i5 (12th Gen) · 8 GB RAM · NVIDIA RTX 2050.** Current MSVC Desktop C++ with C++20, recent Windows SDK with C++/WinRT, D3D11, installed WebView2 Evergreen runtime. Supply the trusted Tesseract 5 DLL **and its dependencies beside the executable**. | Source adapter; native build and live checks pending | [Windows Setup](SETUP.md#windows-setup) |
| **macOS 14+ arm64 / x86_64** | **Tested on Apple M3 · 24 GB RAM · 1 TB.** Xcode Command Line Tools, macOS 14+ SDK, built-in WebKit, Tesseract 5 via Homebrew. Set `MACOSX_DEPLOYMENT_TARGET=14.0`. | Apple silicon native tests; Intel and live authorization pending | [macOS Setup](SETUP.md#macos-setup) |
| **Linux X11** | GTK3, WebKitGTK 4.1, GStreamer, system Tesseract 5, local X11 display and EWMH window manager with active window and PID metadata. | Isolated adapter tests; desktop pending | [Linux Setup](SETUP.md#linux-setup) |
| **Linux Wayland** | Same plus D-Bus, XDG Desktop Portal backend, PipeWire + GStreamer PipeWire plugin. | Isolated adapter tests; real portal pending | [Linux Setup](SETUP.md#linux-setup) |

On Debian/Ubuntu install the build prerequisites and native runtime:

~~~sh
sudo apt-get install build-essential pkg-config libwebkit2gtk-4.1-dev libgtk-3-dev \
  libayatana-appindicator3-dev librsvg2-dev libxdo-dev libssl-dev \
  libgstreamer1.0-dev libgstreamer-plugins-base1.0-dev gstreamer1.0-plugins-base \
  gstreamer1.0-pipewire libtesseract5
~~~

See [window permissions](docs/window-capture.md), [Wayland setup](docs/wayland.md), and [OCR assets and licenses](docs/ocr.md). Linux packaging does not install a desktop portal backend. There is no installer-time WebView2 download in Seam. Windows bundles require a separately provisioned native OCR runtime; they are **not standalone**. Use the [Windows offline installation check](docs/windows-offline.md) to stage and verify those prerequisites before the native demo.

## Commands

Run at the repository root in Bash (Git Bash on Windows; use `python` instead of `python3` where appropriate). Dependency setup can access package registries. The checked-in model is verified locally, not fetched by the app. See [Verification Commands](SETUP.md#verification-commands) for details.

~~~sh
rustup toolchain install 1.95.0 --profile minimal --component rustfmt,clippy
npm ci --ignore-scripts --no-audit --no-fund
python3 -B tools/prepare_ocr.py
npm run lint
npm run typecheck
npm test
npm run build
python3 -B -m unittest discover -s tests -p 'test_evidence.py'
for crate in crates/seam-core crates/seam-ocr src-tauri; do
  cargo fmt --manifest-path "$crate/Cargo.toml" -- --check
  cargo clippy --locked --manifest-path "$crate/Cargo.toml" --all-targets -- -D warnings
  cargo test --locked --manifest-path "$crate/Cargo.toml"
done
cargo test --locked --release --manifest-path crates/seam-ocr/Cargo.toml --test corpus -- --ignored --nocapture
npm run tauri -- dev
~~~

The development UI uses a local Vite loopback server. Use the packaged release, **not dev mode**, for [network and performance measurements](SETUP.md#latency-and-zero-network-verification). The release UI comes from local bundled files. Run just the applicable command:

~~~sh
npm run tauri -- build --bundles app   # macOS; target follows the Rust host
npm run tauri -- build --bundles nsis  # Windows MSVC
npm run tauri -- build --bundles deb   # Debian-family Linux
~~~

Outputs live under `src-tauri/target/release/bundle/`. Inspect extracted resources with `python3 -B tools/check_bundle.py RESOURCE_DIR`; for macOS use `Seam.app/Contents/Resources`. Set `SEAM_STAGED_RESOURCES` to that same directory and run `cargo test --locked --manifest-path crates/seam-ocr/Cargo.toml --test packaged -- --ignored` to exercise model loading without screen access. Unsigned development packages are for local inspection only.

## Design boundaries

- **Rust owns the request.** A global shortcut edge or manual trigger starts a monotonic timer. A source-specific adapter acquires a single frame. A newer request cancels the previous one. Raw pixels and window metadata stay outside the webview. For an unmatched capture, Rust can hold up to 4,096 UTF-8 bytes of recognized text in the active session. Only **Review detected text** opens this preview in the webview. Partial previews are marked. Dismissal, expiry or a new capture clears the session.
- **No generic bridge.** The panel receives only the proposed result and evidence. A one-use Rust ticket binds request, revision, operation, payload and destination. A system confirmation is required at commit time; clipboard and new-TSV writes are the only output operations. An unapproved choice is discarded.
- **Local, bounded decisions.** Tesseract 5 runs English LSTM inference on CPU. A reproducible decision tree uses text patterns, spatial rows, diagnostic matching and OCR legibility. Its score is a heuristic, not a calibrated probability. No remote model, general-purpose language generator, shell, email API, updater or analytics plugin.
- **Limits.** One readable region works best. Complex page layouts, tiny fonts and unrelated foreground controls can cause false matches or abstention. The table recognizer expects an alphabetic header and at least two aligned numeric rows; merged cells are unsupported. The reply composer uses explicit slots and cautious templates. Inspect every output. Dismissed content is not an app history entry; that does not guarantee OS-level memory erasure.

Review [SETUP.md](SETUP.md), the [three-app rehearsal](docs/demo.md), [acceptance matrix](docs/acceptance-matrix.md), [verification matrix](docs/progress.md), and [network, timing and retention protocol](docs/verification.md) before making performance or privacy claims.
