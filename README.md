# Seam

**Read the window you choose. Review the next step before anything is copied or saved.**

Seam is a local desktop assistant for **PS4: A private AI helper that sees your screen**. One shortcut captures a focused window, runs English OCR locally, and presents an editable result. Seam can suggest a Git correction, turn a visible PDF table into spreadsheet-ready TSV, or prepare an unsent draft. It never executes the suggested command or sends a message.

## Contents

- [Demo video](#demo-video)
- [What to try](#what-to-try)
- [What we verified](#what-we-verified)
- [Install and build](#install-and-build)
- [Architecture](#architecture)
- [Privacy and limits](#privacy-and-limits)

## Demo video

- **[Watch or download the judge demo (MP4, 3:30)](https://github.com/Subhadip-Paul2006/seam-ai-mac-validation/releases/download/judge-demo-2026-12-17/SEAM-Final-Live-Evidence.mp4)** · [Release notes](https://github.com/Subhadip-Paul2006/seam-ai-mac-validation/releases/tag/judge-demo-2026-12-17) · [All Releases](https://github.com/Subhadip-Paul2006/seam-ai-mac-validation/releases).
- The silent video is a walkthrough assembled from actual Windows screenshots, not a continuous screen recording. It includes standalone PowerShell successes and two VS Code failures, not a successful VS Code run. This release includes demo materials, not a runnable installer.
- [Reproduction evidence](docs/judge-evidence.md) · [Shot index](docs/judge-video-index.md) · [Pitch deck](https://github.com/Subhadip-Paul2006/seam-ai-mac-validation/releases/download/judge-demo-2026-12-17/SEAM-Pitch-Deck-Final.pptx) · [Voiceover script](https://github.com/Subhadip-Paul2006/seam-ai-mac-validation/releases/download/judge-demo-2026-12-17/SEAM-Voiceover-Final.txt) · [Earlier walkthrough (3:37)](https://github.com/Subhadip-Paul2006/seam-ai-mac-validation/releases/download/judge-demo-2026-12-17/SEAM-Demo-Final-Screenshot-Pairs.mp4).
- **Reproduce without a video:** follow the [judge walkthrough](SETUP.md#judge-walkthrough). It uses synthetic fixtures and distinguishes a live attempt from a screenshot walkthrough.

## What to try

| Task | Input and expected behavior |
| --- | --- |
| **Fix a Git typo** | Open [a synthetic transcript](fixtures/demo/git-case-1.txt) in Notepad, or trigger the typo in a disposable terminal. Seam suggests **git status --short** without running it. |
| **Recover a visible table** | Open the [3-row](fixtures/demo/roster-3.pdf) or [10-row](fixtures/demo/roster-10.pdf) roster. Review the grid, approve **Copy TSV**, and paste to a scratch Excel sheet. [Expected cells](fixtures/demo/expected-table.tsv). |
| **Fill a local scratch form** | Open the [synthetic contact page](fixtures/contact-form-demo.html). Review first, then choose **Apply to local form**. This fills only Seam's own scratch form and produces an unsent preview. |
| **Draft a reply** | Open [a synthetic message](fixtures/ocr/email.eml) or its [image](fixtures/ocr/email.png). Review or edit the draft. Nothing is sent. |

## What we verified

These are observations from **Windows x64 review builds**, not a guarantee for every app, platform, or this checkout's exact packaged executable.

| Observed workflow | Evidence |
| --- | --- |
| Notepad Git correction | 10 transcript-based results, **398–531 ms** to review. The same Version fixture exercised all three Windows presets in individual attempts: default **853 ms**, Alt+Shift+Space **482 ms**, Ctrl+Shift+F8 **1,132 ms**. |
| Standalone PowerShell | Real typo/diagnostic pairs: **git brnach → git branch** at **447 ms**, and **git remtoe -v → git remote -v** at **503 ms**. Both were suggestions only. |
| PDF to desktop Excel | Three local imports matched **69 cells** including headers. The two tracked rosters have **12** and **33** cells; the third local fixture contributed **24**. Review timings were **2.070 s**, **2.013 s**, and **1.204 s**; they do not include approval or paste. |
| Local contact form | Two synthetic inputs showed a deliberate Apply action and an unsent-only preview, at **842 ms** and **731 ms** to review. This did not fill or submit a third-party site. |

**What remains open:** The latest live VS Code integrated PowerShell retest failed; a separate local QA change matched two real screen crops, which are not a live shortcut test or part of this main branch. An earlier **macOS arm64** PDF preview passed, but later rebuilt apps hit macOS screen-capture permission errors. Full Mac acceptance, Intel Mac, and physical Linux X11/Wayland walkthroughs are not verified. Independent no-egress monitoring, cold/warm benchmarks, and the full **under 1.5 seconds** target are also not verified.

For commands and evidence boundaries, see [testing](SETUP.md#tests-and-evidence) and [the independent verification protocol](docs/verification.md).

## Install and build

| Platform | Start here |
| --- | --- |
| Windows x64 | [Windows setup](SETUP.md#windows): WebView2 Evergreen, MSVC/SDK, trusted Tesseract 5 DLLs beside Seam.exe. |
| macOS | [macOS setup](SETUP.md#macos): Xcode Command Line Tools, trusted Tesseract 5, normal permission for the exact app. |
| Linux | [Linux setup](SETUP.md#linux): distro dependencies and the normal X11 or Wayland capture flow. |

Prefer a trusted distribution. If an OS blocks a package, use the approved source-build path or request a trusted package; do not disable system protections.

## Architecture

![Seam architecture: selected window capture, local OCR and evidence routing, and a human approval gate before output](docs/architecture/seam-architecture.svg)

[Diagram guide and attribution](docs/architecture/) · [Standalone HTML diagram](docs/architecture/seam-architecture.html) · [Editable JSON](docs/architecture/seam-architecture.json). Download the HTML and open it locally for the interactive view; no plugin installation is needed.

Rust handles the request lifecycle, platform capture, OCR, routing and output policy. [Tauri](src-tauri/) hosts the [React review panel](src/) and invokes native confirmation where needed. [Core policy](crates/seam-core/) and [OCR](crates/seam-ocr/) are separate crates so the classifier can be tested without touching a live screen.

## Privacy and limits

- Seam reads one chosen source per trigger, not a continuous recording. Denied or unavailable capture is not a reason to switch to a broader source.
- OCR and task recognition are local by design. That is **not** proof of zero network attempts by the packaged app, OS, or webview. Report an independent audit separately.
- Copy and saving a new TSV require confirmation. Clipboard history and synced folders can retain approved output. Use local synthetic inputs when demonstrating.
- Match scores are heuristics, not accuracy percentages. Small text, clutter, unsupported Git cases, or competing tasks can produce **No clear match**. Review the result before using it.
