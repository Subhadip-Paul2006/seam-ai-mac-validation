# Experimental Windows VS Code terminal OCR

**Failed live validation. Not a release or a demo pass.** This source-only branch preserves the v2 and v3 QA attempts for review. It does not change the published main branch.

The experiment adds a reread for the selected Windows VS Code terminal. It compares the original and reread command tokens, requires a matching Git diagnostic and a fresh prompt, and rejects conflicting evidence. The v3 trial also accounts for a tab strip split across OCR rows and verifies a candidate solid cursor from its pixels rather than dropping apparent typed input.

- Windows automated checks: 53 core and 5 OCR unit tests passed. These include unrecognized ownership, quoted or stale prompts, competing task evidence, split tabs, and cursor shape rejection.
- A local replay of the synthetic terminal screenshot returned the expected Git correction. That replay was not a live window capture.
- The actual v3 Windows VS Code hotkey test still returned **Detected text**, not a Git correction. The QA binary was not optimized for timing and is not included here.

No local screenshots, OCR logs, captured data, compiled binaries, models, or runtime DLLs are included in this change. The Windows owner gate categorizes only the selected process by executable basename; that is not a signature or process-authentication check.
