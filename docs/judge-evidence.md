# SEAM judge evidence

This manifest separates observed desktop behavior from automated tests and replay. Start with [setup and reproduction](../SETUP.md), the [demo index](../README.md#demo-video), the [shot-by-shot video index](judge-video-index.md), or the [public release assets](https://github.com/Subhadip-Paul2006/seam-ai-mac-validation/releases/tag/judge-demo-2026-12-17).

[Final screenshot walkthrough (3:30)](https://github.com/Subhadip-Paul2006/seam-ai-mac-validation/releases/download/judge-demo-2026-12-17/SEAM-Final-Live-Evidence.mp4) · [Download shot index](https://github.com/Subhadip-Paul2006/seam-ai-mac-validation/releases/download/judge-demo-2026-12-17/SEAM-Final-Evidence-Index.md) · [Pitch deck](https://github.com/Subhadip-Paul2006/seam-ai-mac-validation/releases/download/judge-demo-2026-12-17/SEAM-Pitch-Deck-Final.pptx) · [Voiceover script](https://github.com/Subhadip-Paul2006/seam-ai-mac-validation/releases/download/judge-demo-2026-12-17/SEAM-Voiceover-Final.txt)

## Windows desktop observations

| Workflow | Observed result | SEAM result timing |
| --- | --- | --- |
| Git correction, Notepad | 10 synthetic error transcripts returned suggestions. Notepad was a transcript input, not a shell. See [four example fixtures](../fixtures/demo). | 398–531 ms |
| Git correction, standalone PowerShell | `git brnach` → `git branch`; `git remtoe -v` → `git remote -v`. Suggestions only. | 447 ms and 503 ms |
| Hotkey presets, Notepad | Same Git version case worked with Ctrl+Shift+Space, Alt+Shift+Space, and Ctrl+Shift+F8, respectively. | 853, 482, and 1,132 ms |
| PDF review → desktop Excel | [3-row PDF](../fixtures/demo/roster-3.pdf) and [10-row PDF](../fixtures/demo/roster-10.pdf) matched all 12 and 33 cells including headers; a separate synthetic review matched 24 more. Across the three runs: 69 cells, including leading zeros, an empty cell and negative values where present. Destination cells were formatted as Text. | 2.070 s, 2.013 s, and 1.204 s, respectively |
| Local form fill | Two synthetic inputs produced reviewable values. Applying them filled a local scratch form; nothing was submitted. [Demo fixture](../fixtures/contact-form-demo.html). | 842 ms and 731 ms |

Times are individual app-reported result observations, not spreadsheet-import time, and not a claim that every workflow meets the 1.5-second target. They span Windows QA builds, not a benchmark of every artifact at the submission head. Capture is shortcut-triggered, not continuous. Git coverage is curated; every Git or GitHub CLI command was not verified.

## VS Code integrated PowerShell: open limitation

The live acceptance case was a focused VS Code integrated PowerShell panel with a mistyped Git command and matching diagnostic. It did **not** return a Git correction on any of the three experimental retests.

| Attempt | Live result |
| --- | --- |
| V1 | `Detected text` (440 ms) on the inspected attempt; no correction. |
| V2 | `Detected text` (599 ms); no correction. |
| V3 | `Detected text` (1,823 ms); no correction. This is an unsuccessful-capture time, not a performance benchmark. |

Isolated native OCR and classifier replay recognized `git status --short` from two cropped terminal inputs with the V2 candidate. V3 also passed focused replay. Replay bypasses the actual live capture and focus path and does not override these failures. These experimental builds are not release binaries. The [source-only experiment](https://github.com/Subhadip-Paul2006/seam-ai-mac-validation/tree/experiment/windows-vscode-ocr-failed-live) is separate from main.

## Automated checks and platform scope

- Submission source baseline at `f1f0e2b`: 47 Rust core tests, 13 frontend tests and 9 Windows native app tests passed. Frontend lint, type checking and production build passed. See [reproduction commands](../SETUP.md).
- Earlier macOS Preview table evidence was from an earlier build. Fresh Mac capture was blocked by Screen Recording; current Terminal, TextEdit and local-form acceptance are not verified there. Linux/Fedora live desktop acceptance was not demonstrated.
- OCR and classification are designed to run locally. No independent network trace proving zero egress during the demonstration is included. No command ran from SEAM during the demo, and no external form was submitted.

## Architecture

[Architecture guide](architecture/README.md) · [Static SVG](architecture/seam-architecture.svg) · [Interactive viewer (download and open locally)](architecture/seam-architecture.html) · [Editable JSON](architecture/seam-architecture.json)
