# Seam Setup & Demo Guide (PS4)

This guide covers setting up, building, and verifying **Seam** for **PS4: A private AI helper that sees your screen** — a 100% local desktop helper that captures your active window on a single shortcut, understands the visible task on-device, suggests an editable next step with explicit confirmation, and keeps all screen data off the network.

---

## PS4 Problem Statement Alignment

| PS4 Requirement | How Seam Implements It | Reference |
| --- | --- | --- |
| **Capture active window on shortcut** | Single global hotkey (`Ctrl + Shift + J` on macOS, `Ctrl + Shift + Space` on Windows/X11) or Wayland **Choose source** captures the foreground window only | [window-capture.md](docs/window-capture.md) |
| **Understand what the user is doing** | Local Tesseract 5 CPU OCR + deterministic rule/geometry classifier recognizes terminal errors, PDF/visible tables, and email/message requests (with opt-in **Review detected text** when unmatched) | [ocr.md](docs/ocr.md) |
| **Take a useful action + ask before acting** | Proposes a fixed Git command, editable TSV table, or reply draft; requires a one-use Rust ticket + native OS confirmation dialog before copying or saving a new file | [README.md](README.md#design-boundaries) |
| **Complete flow under 1.5 seconds** | Built-in monotonic stage timer tracks `Capture`, `OCR`, `Routing`, `Action`, and `Render` ms in the UI (target `< 1,500 ms` on packaged release builds) | [verification.md](docs/verification.md#14--shortcut-to-visible-result) |
| **Keep all screen data on the device** | Zero cloud calls, zero remote LLMs, strict WebView CSP (`default-src 'none'`), and SHA-256 verified local English OCR assets | [verification.md](docs/verification.md#15--independent-runtime-network-check) |

---

## Hardware Environments

| Platform | CPU / Chip | RAM | Storage | GPU | Status |
| --- | --- | --- | --- | --- | --- |
| **macOS** (14+ `arm64`) | **Apple M3** | **24 GB** | **1 TB** | Apple M3 integrated (OCR runs on CPU) | Active / running locally (packaged `.app` and Screen Recording workflow exercised; full `< 1,500 ms` acceptance ledger in progress) |
| **Windows** (10 1903+ `x64`) | **Intel Core i5 (12th Gen)** | **8 GB** | — | **NVIDIA GeForce RTX 2050** (capture uses D3D11/WGC; OCR runs on CPU) | Source adapter & offline staging checks ready; native hardware build and live checks pending |
| **Linux** (X11 / Wayland) | `x86_64` | — | — | — | Isolated adapter tests pass; live desktop session pending |

> [!NOTE]
> Seam runs Tesseract 5 English LSTM inference directly on the CPU and uses a deterministic classifier rather than a GPU-heavy LLM. That keeps behavior predictable across both **Apple M3 (24 GB / 1 TB)** and **Intel i5 12th Gen + 8 GB RAM + RTX 2050** laptops without downloading multi-gigabyte model weights.

---

## Common Prerequisites

Install these core build tools once on your machine (not required at runtime once packaged):

- **Rust `1.95.0`** (with `rustfmt` and `clippy`, pinned in [rust-toolchain.toml](rust-toolchain.toml))
- **Node.js `22.22.3+`** and **npm `10.9.8+`**
- **Python `3.10+`** (for build-time OCR asset verification and offline evidence checks)
- **Tesseract 5** native runtime and checked-in English LSTM data (`src-tauri/resources/ocr/eng.traineddata`)

Clone the full repository including lockfiles, local English model, fixtures, notices, and icons:

```sh
git clone https://github.com/Subhadip-Paul2006/seam-ai-mac-validation.git
cd seam-ai-mac-validation
```

---

## macOS Setup

**Tested Hardware Profile:** Apple M3 chip · 24 GB RAM · 1 TB storage · macOS 14+ (`arm64`)

### 1. Install toolchain and Tesseract 5

```sh
xcode-select --install
brew install tesseract
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y --default-toolchain 1.95.0 --profile minimal --component rustfmt,clippy
```

### 2. Install Node packages and verify local OCR assets

```sh
npm ci --ignore-scripts --no-audit --no-fund
python3 -B tools/prepare_ocr.py
```

Expected output confirms both `eng.traineddata` and `LICENSE` pass SHA-256 verification locally (no network download needed).

### 3. Run in development mode vs. packaged release `.app`

- **Development mode** (for coding/debugging):
  ```sh
  MACOSX_DEPLOYMENT_TARGET=14.0 npm run tauri -- dev
  ```
- **Packaged release bundle** (required for `< 1,500 ms` latency and zero-network demos, as dev mode uses the local Vite server at `127.0.0.1:1420`):
  ```sh
  MACOSX_DEPLOYMENT_TARGET=14.0 npm run tauri -- build --bundles app
  ```
  The bundle is created under `src-tauri/target/release/bundle/macos/Seam.app`.

### 4. Grant macOS Screen Recording permission

Seam uses `ScreenCaptureKit` and `CGPreflightScreenCaptureAccess()` in [window.m](src-tauri/native/window.m):

1. Launch `Seam.app` (or run in dev mode) and trigger capture once (`Ctrl + Shift + J`).
2. macOS intentionally blocks the first capture and opens/prompts **System Settings → Privacy & Security → Screen & System Audio Recording**.
3. Toggle **Seam** (or your terminal/IDE host when running `tauri dev`) **ON**.
4. **Quit Seam completely** (click **Quit** in the top-right header; closing or minimizing the window keeps Seam running in the background) and reopen it so macOS applies the permission.

> [!IMPORTANT]
> **Ad-hoc signed `.app` tip:** Local builds use an ad-hoc signature (`TeamIdentifier=not set`). If you rebuild or copy a new `Seam.app` into `/Applications`, remove the old **Seam** entry (`-`) in **Screen & System Audio Recording**, re-add (`+`) the new `Seam.app`, and relaunch. Also ensure only **one** Seam process is running so two instances don't conflict over `Ctrl + Shift + J`.

---

## Windows Setup

**Target Hardware Profile:** Intel Core i5 (12th Gen) · 8 GB RAM · NVIDIA GeForce RTX 2050 · Windows 10 1903+ (`x64`)

### 1. Install build prerequisites

- **Visual Studio Build Tools / Visual Studio** with **Desktop development with C++** (`C++20` support) and a recent **Windows 10/11 SDK** (provides `C++/WinRT` and `D3D11` used by [window.cpp](src-tauri/native/window.cpp))
- **Microsoft Edge WebView2 Evergreen Runtime** (the NSIS installer skips WebView2 bundling; verify or install the x64 Evergreen Standalone Installer per [windows-offline.md](docs/windows-offline.md))
- **Rust `1.95.0`** (`x86_64-pc-windows-msvc`) with `rustfmt` and `clippy`
- **Node.js `22.22.3+`**, **npm `10.9.8+`**, and **Python `3.10+`**
- **x64 Tesseract 5 DLLs** from a reviewed/trusted Windows build

### 2. Install dependencies and verify local OCR assets

Run in **Git Bash** (or PowerShell where noted) from the repo root:

```sh
rustup toolchain install 1.95.0 --profile minimal --component rustfmt,clippy
npm ci --ignore-scripts --no-audit --no-fund
python3 -B tools/prepare_ocr.py
```

### 3. Build the Windows NSIS package

```sh
npm run tauri -- build --bundles nsis
```

Outputs are written to `src-tauri/target/release/bundle/`.

### 4. Stage Tesseract 5 DLLs beside `Seam.exe`

Windows bundles are **not standalone**: Seam loads Tesseract dynamically from the executable directory (never from `PATH` or working directory).

1. Place the verified x64 Tesseract 5 DLL and all of its non-OS dependent DLLs directly beside `Seam.exe` (do not copy into `System32`).
2. Follow the full checklist and SHA-256 verification script in [docs/windows-offline.md](docs/windows-offline.md):
   ```powershell
   py -3 -B tools/check_windows_stage.py "C:\Seam Review\Seam.exe" "C:\Evidence\seam-x64-hashes.json"
   py -3 -B tools/check_bundle.py "C:\Seam Review"
   ```

> [!WARNING]
> While the Windows Graphics Capture (`WGC`) adapter and offline staging verifier are implemented, full native build and live capture checks on the Intel i5 / RTX 2050 Windows machine are still pending hardware execution.

---

## Linux Setup

For **X11** and **Wayland** builds on Debian/Ubuntu:

```sh
sudo apt-get install build-essential pkg-config libwebkit2gtk-4.1-dev libgtk-3-dev \
  libayatana-appindicator3-dev librsvg2-dev libxdo-dev libssl-dev \
  libgstreamer1.0-dev libgstreamer-plugins-base1.0-dev gstreamer1.0-plugins-base \
  gstreamer1.0-pipewire libtesseract5
```

Build the `.deb` bundle with:

```sh
npm run tauri -- build --bundles deb
```

See [docs/wayland.md](docs/wayland.md) for XDG Desktop Portal (`GlobalShortcuts` + `ScreenCast` + PipeWire) notes and [docs/window-capture.md](docs/window-capture.md) for X11 requirements.

---

## Running the Three-App Demo

Use the synthetic fixtures in [fixtures/ocr/](fixtures/ocr) across **three separate native apps** (avoid triggering capture while your IDE/editor is the active foreground window):

1. **Launch Seam** and wait for the header status to turn green (**Local reader**).
2. **Task 1 — Terminal Git Correction:**
   - Open **Terminal** (macOS Terminal / Windows Terminal) and display a Git typo + error:
     ```sh
     cat fixtures/ocr/terminal-dark.txt
     ```
   - Focus the Terminal window and press **Ctrl + Shift + J** (macOS) or **Ctrl + Shift + Space** (Windows/X11).
   - Expect **Git correction** (`git branch`). Press **Esc** to dismiss or **Copy…** to confirm via dialog (nothing is executed).
3. **Task 2 — PDF Table Extraction:**
   - Open [fixtures/ocr/table.pdf](fixtures/ocr/table.pdf) in a PDF viewer (**Preview** on macOS / Edge or PDF viewer on Windows).
   - Focus the PDF window and trigger the shortcut.
   - Expect **Table review** with editable cells. Use **Copy TSV…** or **Save TSV…** (cancel once to show non-destructive behavior, then approve into a new local `.tsv` file and open in a spreadsheet).
4. **Task 3 — Offline Email / Reply Draft:**
   - Open [fixtures/ocr/email.eml](fixtures/ocr/email.eml) (or [fixtures/ocr/email.png](fixtures/ocr/email.png)) in TextEdit / offline mail viewer.
   - Focus that window and trigger the shortcut.
   - Expect **Reply draft** addressing Tuesday at 3 PM without promising attendance. Edit if desired and confirm **Copy…**.
5. **Negative Control (No Hallucination):**
   - Trigger Seam on a complex IDE or unrelated prose window. Expect **No clear match** (with optional **Review detected text** to inspect ordinary OCR text locally).

See [docs/demo.md](docs/demo.md) and [docs/acceptance-matrix.md](docs/acceptance-matrix.md) for the complete presenter script and acceptance checklist (`terminal-light.txt`, `table-alt.pdf`, `email-alt.eml`).

---

## Latency and Zero-Network Verification

Always measure latency and network isolation on the **packaged release build** (`Seam.app` / `Seam.exe`), **never** in `tauri dev` mode.

### Measuring End-to-End Time (`< 1,500 ms` Target)

- Every result screen displays the rounded total elapsed time (`ms`) from shortcut trigger to UI render, plus an expandable **Timing breakdown** (`Capture · OCR · Routing · Action · Render ms`).
- Record cold and warm runs in an external CSV and validate against the 1,500 ms threshold using:
  ```sh
  python3 -B scripts/evidence.py bench /path/to/runs.csv
  ```

### Proving Zero Network Traffic

- **macOS (Activity Monitor + CLI):**
  - Open **Activity Monitor → View → All Processes, Hierarchically → Network** tab, filter `Seam`, and verify **Sent Bytes = 0** and **Rcvd Bytes = 0** across all captures.
  - Or monitor live in Terminal:
    ```sh
    nettop -m tcp -m udp -p Seam
    lsof -i -a -p $(pgrep -x Seam)
    ```
  - Turn **Wi-Fi OFF** and run a capture live to prove full offline operation.
- **Windows:** Use Sysmon (Process/DNS/Network events) + `pktmon` as documented in [docs/verification.md](docs/verification.md#platform-specific-observation), and verify offline operation with networking disabled.

---

## Verification Commands

Run these checks at the repository root before packaging:

```sh
# Frontend checks
npm run lint
npm run typecheck
npm test
npm run build

# Python verification suites
python3 -B -m unittest discover -s tests -p 'test_evidence.py'
python3 -B -m unittest discover -s tests -p 'test_windows_stage.py'

# Rust formatting, linting, and unit tests
for crate in crates/seam-core crates/seam-ocr src-tauri; do
  cargo fmt --manifest-path "$crate/Cargo.toml" -- --check
  cargo clippy --locked --manifest-path "$crate/Cargo.toml" --all-targets -- -D warnings
  cargo test --locked --manifest-path "$crate/Cargo.toml"
done

# OCR corpus benchmark (release)
cargo test --locked --release --manifest-path crates/seam-ocr/Cargo.toml --test corpus -- --ignored --nocapture

# Inspect staged bundle resources (e.g. macOS Seam.app/Contents/Resources)
python3 -B tools/check_bundle.py src-tauri/target/release/bundle/macos/Seam.app/Contents/Resources
```

---

## Troubleshooting

- **`Capture was denied` on macOS:** Grant Screen Recording in **System Settings → Privacy & Security → Screen & System Audio Recording**, then click **Quit** in Seam and reopen it. If using a newly built ad-hoc `Seam.app`, remove (`-`) the stale entry and re-add (`+`) it.
- **Shortcut triggers another app or does nothing:** Choose a different preset in Seam's **Shortcut** dropdown, or ensure no second copy of `Seam` is running in the background (`pgrep -fl -i seam`).
- **`No clear match` on IDE / browser windows:** Seam intentionally abstains unless the focused window clearly shows a Git diagnostic, a structured table, or a reply request. Focus a dedicated Terminal, PDF viewer, or mail/text window (or use **Review detected text** to inspect ordinary text).
- **Closing or minimizing the Seam window:** Closing or minimizing keeps Seam running in the background so the shortcut stays active; click **Quit** to release the shortcut and exit.
