# Windows Git recognition verification · 17 December 2026

Local review of draft PR #23 on `fix/windows-demo-readiness`. No push or merge.

## Changes and diagnosis

- `02e8008`: remove the obsolete `false` argument from the Linux Wayland callback to `begin`.
- `4883a5c`: assess OCR confidence over the matched command and the diagnostic rows actually consumed. Unrelated toolbar/footer OCR previously rejected a readable pair. Both the original global-confidence regression and the footer regression failed before their respective changes.
- `e73fefd`: accept OCR casing variants of the PowerShell `PS` marker. A capture of the bottom-docked VS Code terminal read `Ps D:\synthetic> git statsu`; row order and diagnostic text were correct, but the case-sensitive prompt parser rejected it. Its regression failed before the change.

Notepad is a plain-text control: a displayed PowerShell prompt does not establish that a shell session exists. The implementation continues to classify the visible text, never execute it. The safe command list, exact command/diagnostic pairing, recency rejection, and separate native clipboard confirmation remain in place. No raw capture or OCR logging was added to Seam. A separate disposable tracer inspected synthetic input in memory.

## Executable under test

- Source: `e73fefd`, including the preceding fixes.
- SHA-256: `ed2960d42c19489909188ad5f1c00fdf11d6494430fe4e334b9f67f2cb39f688`.
- Runtime: same 55 DLLs from the hash-verified Tesseract 5.5.3 distribution, staged beside this executable. The app visibly reported **Local reader**.
- Timings below are the app's shortcut-to-presentation proxy, not independently measured display scanout or a benchmark distribution.

## Successful live observations on that executable

The common diagnostic is `git: 'statsu' is not a git command. See 'git --help'.`.

| Surface | Synthetic visible input | Result | Displayed ms | Operator |
| --- | --- | --- | ---: | --- |
| Notepad | `PS D:\Synthetic> git statsu`, common diagnostic, fresh `PS D:\Synthetic>` | PASS: review-only `git status` | 542 | Automated hotkey; observed UI |
| Notepad, isolated clipboard check | Same matching PowerShell-format text | PASS: review-only `git status`; clipboard sequence unchanged | 785 | Automated hotkey; no Copy or approval |
| Notepad | `$ git statsu`, common diagnostic, fresh `$` | PASS: review-only `git status` | 481 | Automated hotkey; observed UI |
| VS Code integrated PowerShell | Matching typo/error and fresh prompt in bottom-docked terminal; OCR captured `Ps` marker | PASS: review-only `git status` | 576 | Owner triggered hotkey; agent read resulting UI |
| VS Code dollar-command variant | `$ git remote -v`, synthetic `origin https://example.invalid/synthetic.git (fetch)`, `$ git statsu`, common diagnostic, fresh prompt | PASS: review-only `git status` | 1107 | Owner confirmed updated fixture and triggered hotkey; agent read resulting UI |
| Standalone Windows Terminal / PowerShell | Matching synthetic typo/error, fresh prompt | PASS: review-only `git status` | 600 | Owner triggered hotkey after prior preview was cleared; agent read fresh result |

The unrelated check in the dollar-command variant is a reproducible synthetic control. Exact equivalence to the earlier screenshot's preceding check was not established. The desktop automation service could not bind VS Code's window and explicitly blocked Terminal automation, hence the manual triggers.

## Live negative controls on the same executable

All were displayed as plain text in Notepad and triggered with the real shortcut. All returned **No clear match**, with no Copy button. No Copy/confirmation action was invoked.

| Input | Displayed ms | Result |
| --- | ---: | --- |
| `git haed` followed by the common `statsu` diagnostic | 503 | PASS: mismatched pair abstained |
| `git statsu` followed only by a fresh prompt | 381 | PASS: missing diagnostic abstained |
| Matching `statsu` pair followed by `PS D:\Synthetic> git remote -v` | 476 | PASS: stale pair abstained |
| `git statsu` followed by `git: 'statsu' is not a git` | 447 | PASS: incomplete diagnostic abstained |

Negative hotkey variants in VS Code and standalone Terminal: **NOT RUN** in this session. Automated regressions cover missing, mismatched, stale, incomplete, unsafe, quoted, and competing evidence.

## Failures retained

The successful observations do not erase earlier failures or establish a perfect success rate. Before the PowerShell-marker fix, the operator-triggered VS Code attempt returned **No clear match at 474 ms**. Intermediate builds also produced Notepad failures at 834 ms and 497 ms. On the final executable, dollar-prompt attempts immediately following fixture edits returned **No clear match at 519 ms and 523 ms** before the later successful stable-input run. Their exact capture-time OCR was not obtained; these remain recorded misses, not latency passes. A separate PowerShell attempt occurred during concurrent editing and is inconclusive as a positive fixture test.

## Automated verification

- Rust core tests: **31 passed**, including regressions demonstrated failing before the relevant patches.
- Frontend Vitest: **10 passed**. Includes uncertain-result action suppression and explicit confirmation behavior.
- Rust formatting and `git diff --check`: passed.
- Windows release executable and NSIS packaging: passed.
- Linux `cargo check --locked --offline --target x86_64-unknown-linux-gnu --manifest-path src-tauri/Cargo.toml`: pending; WSL prerequisites were provisioned after the initial `cargo: command not found` failure. Update this entry with the completed result.

Full-session clipboard invariance was not established across the owner's concurrent manual work. In the separate isolated positive run at 785 ms, the clipboard sequence remained unchanged. No test invoked Seam's Copy action. No command execution or paste path was added.
