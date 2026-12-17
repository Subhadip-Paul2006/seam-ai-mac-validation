# Setup and judge walkthrough

Use a synthetic workspace and keep personal tabs, documents and notifications out of recordings.

## Build from source

Install Rust **1.95.0** (rustfmt and Clippy), Node **22.22.3+**, npm **10.9.8+**, and Python **3.10+**. Clone or extract the complete checkout with lockfiles and OCR assets. From its root:

    npm ci --ignore-scripts --no-audit --no-fund
    python -B tools/prepare_ocr.py
    npm run lint
    npm run typecheck
    npm test
    npm run build

Use python3 where appropriate. Dependency installation can use registries. Running npm run tauri -- dev starts a loopback Vite server; use the packaged release for runtime privacy tests and timing.

### Windows setup

1. Use x64 Windows, Microsoft Edge WebView2 Evergreen, and Visual Studio Build Tools with **Desktop development with C++** and recent Windows SDK. Build from a Visual Studio developer terminal with the pinned Rust MSVC toolchain.
2. Run **npm run tauri -- build --bundles nsis**. The package is under src-tauri/target/release/bundle/nsis unless Cargo's target directory was overridden.
3. Follow the [trusted runtime staging guide](docs/windows-offline.md). Put verified x64 Tesseract 5 and dependent DLLs directly beside Seam.exe, retain the OCR resources, and do not copy files into System32.
4. Open Seam and wait for **Local reader**. Use **Ctrl + Shift + Space**, or a different preset if the shortcut is taken.

### macOS setup

Install Xcode Command Line Tools and trusted Tesseract 5. Run **MACOSX_DEPLOYMENT_TARGET=14.0 npm run tauri -- build --bundles app**. If macOS requests permission, use **System Settings → Privacy & Security → Screen & System Audio Recording** for the exact app, then quit and reopen it. Default shortcut: **Control + Shift + J**. Use trusted packages and do not bypass system protections.

### Linux setup

Install distro Tauri requirements (GTK3, WebKitGTK 4.1, GStreamer and development packages) plus Tesseract 5. On Debian-family distros use **npm run tauri -- build --bundles deb**. X11 default is **Ctrl + Shift + Space**. On Wayland choose the intended synthetic source through the [normal portal flow](docs/wayland.md). See [window capture](docs/window-capture.md).

## Rehearse the demo

1. **Startup:** Show the launch command then the **Local reader** indicator. It confirms OCR readiness, not a networking test.
2. **Git in Notepad and Terminal:** Use the four synthetic transcripts in [fixtures/demo](fixtures/demo). Open a transcript in Notepad; display one at a time in Terminal with Get-Content or cat. Verify each separately: **statsu → status**, **remtoe → remote**, **brnach → branch**, and **lgo → log**, including the provided safe options. A real typo can be entered manually in a scratch repository to generate Git's own diagnostic. Seam doesn't execute a correction.
3. **PDF to desktop Excel:** Open the [3-row roster PDF](fixtures/demo/roster-3.pdf) and capture; choose **Copy TSV** and approve the review. In a blank workbook preformat the code column as **Text**, select **A1**, paste, and verify. Repeat for the [10-row roster PDF](fixtures/demo/roster-10.pdf) on another sheet. The [compact 3-row](fixtures/demo/seam-3-rows.pdf) and [compact 10-row](fixtures/demo/seam-10-rows.pdf) alternatives are parser stress fixtures, not the live-tested roster layout. Both PDFs have three columns and one header in addition to the data rows. Compare with [expected-table.tsv](fixtures/demo/expected-table.tsv); the short case uses its first three data rows.
4. **Contact form:** Open [the synthetic contact page](fixtures/contact-form-demo.html) and trigger capture. Check that fields begin blank. Choose **Apply to local form** and verify the name, email, topic and unsent preview. Seam fills only its own local scratch form; it does not submit a form or send mail.
5. **Reply draft:** Open the synthetic [email fixture](fixtures/ocr/email.eml) or [image](fixtures/ocr/email.png) and capture. Review or edit the proposal. Do not send.
6. **Negative control:** Capture an unrelated window and verify that Seam abstains. Use **Quit** to exit; minimize can keep Seam available for the shortcut.

## Verify and troubleshoot

    cargo test --locked --manifest-path crates/seam-core/Cargo.toml
    cargo test --locked --manifest-path crates/seam-ocr/Cargo.toml
    cargo test --locked --manifest-path src-tauri/Cargo.toml

- No **Local reader**: check the platform runtime, architecture, local assets and checksums.
- **No clear match**: use one clear source, enlarge text and keep the target window focused.
- **Capture denied**: use the normal OS permission flow for the exact build. If it still fails, mark live capture blocked.
- Record build, OS/hardware, attempt timings, expected and observed output, and pass/fail/blocked result. Measure shortcut-to-preview separately from operator approval or paste. Use the [verification protocol](docs/verification.md) for network and retention claims.
