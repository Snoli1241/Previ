<p align="center">
  <img src="assets/logo.svg" width="96" alt="">
</p>

<h1 align="center">Previ</h1>

<p align="center">A fast, lightweight PDF viewer and editor for Windows, written in Rust.</p>

<p align="center">
  <a href="../../releases/latest/download/Previ-win-Setup.exe"><b>⬇ Download for Windows</b></a>
  &nbsp;·&nbsp;
  <a href="../../releases">All releases</a>
</p>

---

- **Opens huge PDFs instantly.** Pages render in tiles on a background thread, so a 1,500-page file scrolls smoothly.
- **View first, edit when you want.** Press **E** (or *Edit*) to add text, draw, highlight or redact.
- **Real redaction.** Redacted pages are flattened when you export, so the hidden content is gone for good.
- **Organise pages.** Reorder by dragging thumbnails, rotate, duplicate, delete, insert blank pages or other PDFs.
- **Flexible export.** All pages, a selection or custom ranges, as one PDF, one file per range, every N pages, per chapter or per page, or as PNG/JPG images.
- **Fast search** across the whole document, with every match highlighted.
- **Updates itself.** Installed copies download new releases in the background.

## Install

Download **Previ-win-Setup.exe** from the [latest release](../../releases/latest) and run it. It installs for your user only (no admin rights) and adds Previ to the Start menu and to *Open with* for PDFs.

Windows SmartScreen may warn about an unrecognised app because the installer isn't code-signed. Click **More info → Run anyway**.

## Shortcuts

| | |
|---|---|
| Open | Ctrl+O |
| Edit mode | E |
| Text · Draw · Highlight · Redact | T · D · H · R |
| Export | Ctrl+E |
| Save a copy | Ctrl+S |
| Find | Ctrl+F |
| Zoom | Ctrl+scroll, Ctrl +/−, Ctrl+0 to fit |
| Pages sidebar | Ctrl+B |
| Undo / redo | Ctrl+Z / Ctrl+Y |
| Rotate pages | [ and ] |

## Build from source

You need [Rust](https://rustup.rs) (accept the Visual Studio C++ Build Tools prompt during setup). Then in PowerShell:

```powershell
.\build.ps1
```

This downloads the PDF engine (`pdfium.dll`), builds an optimised `previ.exe` and starts it. Local builds never update themselves.

## Releasing a new version

```powershell
.\scripts\release.ps1 0.2.0
```

That bumps the version in `Cargo.toml` and pushes. Whenever that version changes on `main`, GitHub Actions builds the installer and publishes the release, and every installed copy picks up the update on its next start. No signing keys or secrets are needed: the workflow only uses GitHub's built-in token.

## How it's built

- [egui](https://github.com/emilk/egui) for the interface (GPU-drawn, no web view)
- [PDFium](https://pdfium.googlesource.com/pdfium/) via [pdfium-render](https://github.com/ajrcarey/pdfium-render) for rendering, text and export
- [Velopack](https://velopack.io) for the installer and automatic updates

## License

MIT. PDFium is under its own BSD-style license.
