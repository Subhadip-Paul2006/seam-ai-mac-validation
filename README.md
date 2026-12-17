# Seam

**Read the active window and suggest the next step without sending it to an AI service.** Seam uses local OCR to suggest a Git correction, extract tables, or draft a reply. It does not execute commands or send email.

Built for **PS4: A private AI helper that sees your screen**. [Start with the setup and judge walkthrough](SETUP.md).

| Try it | What to verify |
| --- | --- |
| Git correction | Show a typo alongside its matching diagnostic in Notepad or Terminal. Verify the suggestion; don't execute it. |
| PDF to spreadsheet | Use the synthetic [3-row roster](fixtures/demo/roster-3.pdf) and [10-row roster](fixtures/demo/roster-10.pdf) PDFs. In the scratch workbook verify names, leading zeros, blanks and negative amounts. |
| Fill a local contact form | Capture [synthetic contact data](fixtures/contact-form-demo.html), then approve filling Seam's scratch form. The draft preview stays unsent. |
| Draft a reply | Open the synthetic [email fixture](fixtures/ocr/email.eml). Check the reply before copying. Nothing is sent. |

## What was verified

- On a **Windows x64** review build, the roster fixtures produced the correct 4 x 3 and 11 x 3 previews (including headers), and the 10-row table pasted into desktop Excel with names, leading zeros, blanks, negative values and grouped amounts intact. Preview times were about 2.07 s and 2.01 s, above the 1.5 s target. This was a prior build, not acceptance of the exact integrated revision or every terminal.
- Earlier **macOS arm64** live PDF preview succeeded. Recent rebuilt apps encountered screen permission denial; full Mac demo acceptance and Intel Mac remain unverified.
- **Linux X11/Wayland** source support is not proof of a physical desktop pass.

Seam reads one chosen window per trigger, not a continuous recording. Copying or saving a new TSV requires confirmation. Clipboard managers and synced folders may retain approved content. The 1.5 s threshold is a target, not a guarantee; preview timings don't include approval or paste. Local design does not replace an independent runtime network audit. See [acceptance](docs/acceptance-matrix.md) and [evidence](docs/verification.md).

Use normal system security and permission flows. If a build is blocked, use a trusted signed package or an approved source-build environment. Do not disable system protections.
