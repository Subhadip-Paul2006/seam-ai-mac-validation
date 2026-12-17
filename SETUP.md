# Seam: Setup and judge walkthrough

Use an approved test machine and a synthetic workspace. Keep personal tabs, messages, notifications and credentials out of captures. Preserve both successes and failures.

## Contents

- [Demo video](#demo-video)
- [Before you start](#before-you-start)
- [Windows](#windows)
- [macOS](#macos)
- [Linux](#linux)
- [Judge walkthrough](#judge-walkthrough)
- [Tests and evidence](#tests-and-evidence)
- [Architecture diagram](README.md#architecture)
- [Troubleshooting](#troubleshooting)

## Demo video

**[Download the judge demo (MP4, 3:30)](https://github.com/Subhadip-Paul2006/seam-ai-mac-validation/releases/download/judge-demo-2026-12-17/SEAM-Final-Live-Evidence.mp4)** from the [judge demo release](https://github.com/Subhadip-Paul2006/seam-ai-mac-validation/releases/tag/judge-demo-2026-12-17). This silent walkthrough uses actual Windows screenshots; it is not continuous footage. It includes standalone PowerShell successes and two VS Code failures, not a successful VS Code run. See [all releases](https://github.com/Subhadip-Paul2006/seam-ai-mac-validation/releases) for future assets. The walkthrough does not replace a live reproduction or an independent benchmark.

[Reproduction evidence](docs/judge-evidence.md) · [Shot index](docs/judge-video-index.md) · [Pitch deck](https://github.com/Subhadip-Paul2006/seam-ai-mac-validation/releases/download/judge-demo-2026-12-17/SEAM-Pitch-Deck-Final.pptx) · [Voiceover script](https://github.com/Subhadip-Paul2006/seam-ai-mac-validation/releases/download/judge-demo-2026-12-17/SEAM-Voiceover-Final.txt) · [Earlier walkthrough (3:37)](https://github.com/Subhadip-Paul2006/seam-ai-mac-validation/releases/download/judge-demo-2026-12-17/SEAM-Demo-Final-Screenshot-Pairs.mp4).

## Before you start

1. For a **prebuilt app**, use a trusted package for your OS and get its independently supplied checksum. Install the native runtime and OS prerequisites listed below. If an asset is unavailable or an OS gate blocks it, build from approved source instead of weakening security controls.
2. For a **source build**, clone the complete repository. Use Git, Rust **1.95.0** with rustfmt and Clippy, Node **22.22.3**, npm **10.9.8**, and Python **3.10+** for asset verification. Install the platform dependencies before packaging.
3. From the repository root run:

~~~sh
git clone https://github.com/Subhadip-Paul2006/seam-ai-mac-validation.git
cd seam-ai-mac-validation
rustup toolchain install 1.95.0 --profile minimal --component rustfmt --component clippy
npm ci --ignore-scripts --no-audit --no-fund
python -B tools/prepare_ocr.py
~~~

Use **python3** where needed, or **py -3** on Windows. The asset check verifies the local English OCR model and license, not a Tesseract binary. Toolchain and package installation can fetch build dependencies; normal runtime does not download model assets. Keep the lockfiles and all of **src-tauri/resources/**. For a timed or privacy run use a release build; **npm run tauri -- dev** runs a local Vite server.

## Windows

1. On x64 Windows install **Microsoft Edge WebView2 Evergreen**. For source builds also install **Visual Studio Build Tools** with **Desktop development with C++** and a recent Windows SDK. Use the x64 MSVC developer terminal.
2. Build the NSIS package from the repo root after the common steps:

~~~powershell
rustup target add x86_64-pc-windows-msvc --toolchain 1.95.0
npm.cmd run tauri -- build --bundles nsis
~~~

3. Use an approved installed package from **src-tauri/target/release/bundle/nsis/**, unless you set a different Cargo target directory. NSIS skips WebView2 installation. The application includes the model, not the Tesseract engine. Follow the [Windows runtime staging guide](docs/windows-offline.md): place the verified x64 **Tesseract 5** DLL and its verified non-OS dependencies beside **Seam.exe**, and keep the bundled **resources/ocr** directory. Do not rely on PATH, copy libraries into System32, or substitute an unverified DLL.
4. Launch the installed copy from Explorer or PowerShell. Substitute your verified install path:

~~~powershell
$SeamExe = 'C:\Path\to\Seam.exe'
Get-FileHash -Algorithm SHA256 -LiteralPath $SeamExe
Start-Process -FilePath $SeamExe
~~~

5. Wait for **Local reader**. Focus Notepad, standalone PowerShell, or a local PDF viewer. The default is **Ctrl + Shift + Space**. Seam also offers **Alt + Shift + Space** and **Ctrl + Shift + F8** on Windows if the default conflicts.

## macOS

1. Install **Xcode Command Line Tools** for source builds, plus a trusted **Tesseract 5** runtime. Homebrew is one documented [runtime setup path](docs/ocr.md#setup-and-optional-regeneration). Build and run on the target architecture.
2. Package and open:

~~~sh
xcode-select --install
brew install tesseract
MACOSX_DEPLOYMENT_TARGET=14.0 npm run tauri -- build --bundles app
open src-tauri/target/release/bundle/macos/Seam.app
~~~

3. If prompted, open **System Settings > Privacy & Security > Screen & System Audio Recording** and allow the exact Seam copy you are testing. Quit that copy completely and reopen it before the first capture. Do not grant unrelated permissions or change Gatekeeper settings.
4. Focus the fixture window and press **Control + Shift + J**. If capture is denied, return to the normal permission screen or label the run blocked. Apple silicon capture was exercised on an earlier build; recent rebuilt apps hit permission issues, and Intel Mac live acceptance is unverified.

## Linux

1. Install your distro's Tauri dependencies, trusted **Tesseract 5** and GStreamer. The [repo build workflow](.github/workflows/check.yml) uses this Debian/Ubuntu-family dependency set:

~~~sh
sudo apt-get update
sudo apt-get install build-essential pkg-config libwebkit2gtk-4.1-dev   libgtk-3-dev libayatana-appindicator3-dev librsvg2-dev libxdo-dev   libssl-dev libgstreamer1.0-dev libgstreamer-plugins-base1.0-dev   gstreamer1.0-plugins-base gstreamer1.0-pipewire libtesseract5
npm run tauri -- build --bundles deb
~~~

2. Install the reviewed package from **src-tauri/target/release/bundle/deb/** using the normal distro workflow and open Seam.
3. On **X11**, focus the intended synthetic window and use **Ctrl + Shift + Space**. On **Wayland**, follow the [desktop portal flow](docs/wayland.md). Select only the intended window when offered, and cancel if the requested scope cannot be limited. The compositor may require a chooser per capture. Label a chooser-based attempt accurately rather than calling it a silent one-key pass.
4. Linux adapter support and CI build configuration do not establish live desktop acceptance on the tested distro or compositor.

## Judge walkthrough

### 1. Start Seam and establish the source

Show the normal launch and the **Local reader** indicator. Close other Seam instances and use a clean synthetic workspace. A ready reader confirms OCR initialization, not network isolation.

### 2. Review a Git correction

1. Open one of the [four synthetic transcripts](fixtures/demo/) in Notepad. Keep the typo and matching diagnostic on screen. In Terminal, display the transcript with **Get-Content** or **cat**; do not paste the entire transcript into a shell to execute.
2. To see a real diagnostic, type one intentional typo such as **git brnach** or **git remtoe -v** in a disposable standalone PowerShell window. Trigger Seam from that terminal and expect **git branch** or **git remote -v**, respectively. Verify the suggestion without executing it.
3. On another attempt, show an unrelated error or competing task. Seam should abstain. A Notepad transcript is not proof of an actual shell integration. The latest integrated VS Code PowerShell live retest failed. Use the verified Notepad and standalone PowerShell workflows for judging.

To create a fresh disposable Git context on Windows, run this in standalone PowerShell. The final line is an intentional typo. Read the correction in Seam without executing it.

~~~powershell
$Scratch = Join-Path ([System.IO.Path]::GetTempPath()) ("seam-git-demo-" + [guid]::NewGuid().ToString("N"))
New-Item -ItemType Directory -Path $Scratch | Out-Null
Set-Location -LiteralPath $Scratch
git init
git brnach
~~~

### 3. Paste PDF table data into desktop Excel

Open the [3-row roster](fixtures/demo/roster-3.pdf), focus the PDF viewer and capture it. Check **4 rows × 3 columns** including headers, then select **Copy TSV** and approve the payload. In a blank Excel sheet preformat **Code** as **Text**, select **A1** and paste. Repeat on a separate sheet with the [10-row roster](fixtures/demo/roster-10.pdf): expect **11 × 3** including headers. Compare against [expected-table.tsv](fixtures/demo/expected-table.tsv); the small table uses the first three data rows. Verify all names, blanks, leading zeros, negative values and grouped amounts. The compact [3-row](fixtures/demo/seam-3-rows.pdf) and [10-row](fixtures/demo/seam-10-rows.pdf) versions are parser stress fixtures, not the live-tested roster layouts.

### 4. Apply to a local form without sending

Open the [synthetic contact page](fixtures/contact-form-demo.html), capture it, and check that the scratch fields start blank. Select **Apply to local form**; check the values and the unsent preview. This changes only Seam's own scratch form, never the browser page or an external service. The separate [email fixture](fixtures/ocr/email.eml) and [image](fixtures/ocr/email.png) can be used to verify editable reply drafting; do not send.

### 5. Exit

Dismiss the result and use **Quit** to exit completely. Minimize leaves the shortcut available. Never save over an existing file; paste only into the disposable workbook or confirm a new local TSV destination.

## Tests and evidence

From the repo root with the listed platform toolchain:

~~~sh
npm run lint
npm run typecheck
npm test
npm run build
cargo test --locked --manifest-path crates/seam-core/Cargo.toml
cargo test --locked --manifest-path crates/seam-ocr/Cargo.toml
cargo test --locked --manifest-path src-tauri/Cargo.toml
python -B -m unittest discover -s tests
~~~

For native Tesseract corpus or staged-runtime checks, see [OCR setup](docs/ocr.md#setup-and-optional-regeneration). Some cases are opt-in and require a trusted local engine, local model, and fixtures. A skipped test is not a pass. Maintainers can run **Desktop review builds** manually from the [Actions tab](https://github.com/Subhadip-Paul2006/seam-ai-mac-validation/actions); the current workflow runs on pull requests or manual dispatch, not direct pushes.

| Evidence layer | What the documented checks establish |
| --- | --- |
| Submission source at [f1f0e2b](https://github.com/Subhadip-Paul2006/seam-ai-mac-validation/commit/f1f0e2b0d030851380dc372faf62d3e1d1013fe7) | **47 Rust core**, **13 frontend**, and **9 Windows Tauri** tests passed locally, plus frontend lint, typecheck and build. Core tests include two table OCR-box fixtures; those are not live screenshots. |
| Windows review builds | See [observed workflow results](README.md#what-we-verified). Counts and time-to-review measurements are observations, not full cross-platform acceptance. |
| Independent acceptance | Use the [verification protocol](docs/verification.md) to log revision/hash, hardware, OS and DPI, cold/warm attempts including misses, approval time, and process/network observations. The 1.5 s threshold and zero-egress are not independently verified. |

## Troubleshooting

| Symptom | First check |
| --- | --- |
| **Local reader** never appears | Confirm matching runtime architecture, model assets, and the verified Tesseract runtime in the supported location. On Windows also verify WebView2 Evergreen. |
| Shortcut does not trigger | Close duplicate Seam processes, select a different preset, and focus the intended fixture window. |
| Capture denied | Check the normal system permission for the exact app and source. Do not bypass a permission gate. Use the designated portal chooser on Wayland. |
| No clear match or low-quality output | Zoom in, show one supported task, keep the matching evidence visible, and capture again. Some app layouts and commands remain unsupported. |
| Excel strips leading zeros | Format the Code column as Text before pasting, or import TSV with tab as delimiter and Code explicitly typed as Text. |
