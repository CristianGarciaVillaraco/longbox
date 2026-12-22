# Longbox

A personal desktop reader for comics and manga you already own, scanned to
PDF/CBR/CBZ. Built with Tauri 2 (Rust) and Angular 20.

Longbox exists because browser-based "open this PDF" reading doesn't keep
track of where you left off per title, and organizing a messy, inconsistently
structured scan folder by hand gets old fast. It scans a folder, proposes a
grouping into series/volumes, lets you confirm or correct that grouping
before anything is saved, and then remembers your exact page per title —
independent of whatever app or browser you open it with next time.

## Features

- **Library scan with confirmation, never silent.** Point it at a folder;
  it detects file type by magic bytes (not extension — a renamed `.cbr` can
  actually be a `.zip`), proposes a series/volume grouping, and only
  persists what you confirm.
- **Per-title reading progress**, stored locally, independent of any single
  reader window or browser tab.
- **PDF, CBR and CBZ support**, with reading direction (left-to-right or
  right-to-left) configurable per series.
- **A reader built for actually reading**: zoom, pan, a compact side rail
  with page jump, "next/previous volume" (crosses the volume boundary when
  you turn the last/first page, instead of kicking you back to the
  library), and an optional page screenshot/capture to a folder of your
  choice.
- **Create PDFs from a folder of loose scanned images**, grouping them into
  volumes, at full original resolution (no recompression) — useful if your
  scans came out as individual image files instead of pre-packaged
  CBZ/CBR/PDF.
- **Autosave everywhere it matters.** Renaming a volume, reordering a
  series, changing its cover or reading direction — every edit saves
  immediately, no "Save" button to remember to click.

## Tech stack

- **Frontend:** Angular 20, standalone components, signals (no RxJS for
  state), [@lucide/angular](https://lucide.dev/) icons, self-hosted fonts
  via `@fontsource`.
- **Backend:** Rust, hexagonal architecture (domain / ports / adapters),
  SQLite via `rusqlite`, image-to-PDF generation via `printpdf` + `image`.
- **Shell:** [Tauri 2](https://tauri.app/).
- **Tests:** Rust unit tests per adapter, Angular unit tests, and
  Playwright e2e driven over the Chrome DevTools Protocol (WebView2 exposes
  CDP in debug builds).

## Running it yourself

Prerequisites: Node.js, Rust (stable, 1.92+), and the platform dependencies
Tauri needs (on Windows: the WebView2 runtime, which ships with Windows
10/11, and the Visual Studio Build Tools C++ workload).

```sh
npm install
npm run tauri dev     # live-reload dev mode
npm run tauri build   # release build — installers + a portable .exe
```

This has been built and tested on Windows. It should run on Linux/macOS
through Tauri with no code changes needed for the core reader, but the CBR
support (`unrar-rs`) and the dev-mode CDP debug flag are the two things
worth checking on another platform first.

## Status

Personal project, actively used and iterated on. No issue tracker or
contribution process set up — it's built around one person's library and
workflow, not as a general product.

## License

MIT — see [LICENSE](./LICENSE).
