<p align="center"><img src="docs/img/icon.png" width="96" alt=""></p>
<h1 align="center">Sort My Files</h1>
<p align="center"><b>Your Downloads folder, sorted in seconds.</b><br>Free and open source for Windows, Mac and Linux. It also shows what eats your disk and cleans it up through the Recycle Bin. One click undoes a tidy-up.</p>
<p align="center">
  <a href="https://github.com/Sakshammp4/sort-my-files/releases/latest/download/SortMyFiles.exe"><b>Download for Windows</b></a> ·
  <a href="https://github.com/Sakshammp4/sort-my-files/releases/latest/download/SortMyFiles-mac-apple-silicon.dmg"><b>Mac</b></a> ·
  <a href="https://github.com/Sakshammp4/sort-my-files/releases/latest/download/SortMyFiles-linux.deb"><b>Linux</b></a> ·
  <a href="https://sakshammp4.github.io/sort-my-files/">Website</a> ·
  <a href="https://sakshammp4.github.io/sort-my-files/demo/?view=globe">Live demo</a>
</p>
<p align="center">
  <a href="https://github.com/Sakshammp4/sort-my-files/actions/workflows/ci.yml"><img src="https://github.com/Sakshammp4/sort-my-files/actions/workflows/ci.yml/badge.svg" alt="tests"></a>
  <img src="https://img.shields.io/badge/licence-MIT-blue" alt="MIT licence">
  <img src="https://img.shields.io/badge/rust-1.80%2B-orange" alt="Rust 1.80+">
</p>

![Sort My Files sorting 1,000 files from a globe into twelve folders](docs/img/demo.gif)

---

## Fork Enhancements (Rust Port — Meet Bhingradiya × Antigravity)

This fork extends [Sakshammp4/sort-my-files](https://github.com/Sakshammp4/sort-my-files) with a native **Rust** backend (`src/`) and an upgraded **Rules & AI** configuration UI (`sortmyfiles/ui/index.html`) built with **Antigravity**, while preserving the original Globe/Stacks/Heap UI, Space report, Recycle Bin cleanup, and one-click Undo.

### Summary of Changes Over Upstream
- **Native Rust Backend (~1.84 MB single binary, low memory, parallel I/O):**
  - `src/main.rs`, `src/server.rs`, `src/place.rs`: Local-only `tiny_http` server (`127.0.0.1` + `X-SMF-Token`), `rayon` parallel directory scanning & SHA-256 duplicate fingerprinting, `trash` crate for native Recycle Bin / Trash, and `--dry-run` CLI mode.
- **UI (`ui/index.html`):** Embedded single-file web UI with Globe/Stacks/Heap views, Space report, and a 4-tab **Rules & AI** modal (switches, custom selects, extension/pattern chips, dynamic subcategories, and Gemini Decisions API).
- **Deep Nested Rescan + Protected & Collection Folders (`src/config.rs`, `src/place.rs`):**
  - Walks inside category folders (`rescanCategoryFolders`) to detect and fix mis-sorted nested files and subcategories.
  - Supports **Collection Folders** (e.g. `Quick Share`, `Phone Link`) and **Protected Folders** (e.g. `Security Review`, `MYSY`, `Pinterest`) that are never scanned or modified.
- **Dynamic Subcategories & Custom Rules (`src/classifier.rs`, `src/config.rs`):**
  - Configurable `rules` (`Images`, `Documents`, `Spreadsheets`, `Slides`, `Video`, `Music`, `Compressed`, `Programs`, `CodeAndMarkup`, `NetworkAndDesign`, `Trading`, etc.).
  - Dynamic `subcategories` engine (`Documents/ERP/Assignments`, `Documents/Invoices`, `Images/WhatsApp`, `Programs/JAR/Minecraft`, etc.) with PNG/JPEG/GIF/BMP/WEBP header dimension probing (`Icons` vs `Camera`).
- **Script Quarantine & Windows Preview Unblocking (`src/classifier.rs`, `src/place.rs`):**
  - Routes risky script extensions and suspicious filenames to `Security Review/Scripts`.
  - Native Windows `:Zone.Identifier` ADS removal for Office/PDF documents (`unblockDocumentsOnMove` + **Unblock Docs** button).
- **Batched Gemini Decisions API + Ollama Fallback (`src/gemini.rs`):**
  - Opt-in batched classification for unknown/`General` files using Gemini's structured JSON `responseSchema` (or local Ollama).
- **Upgraded Rules & AI UI (`sortmyfiles/ui/index.html`):**
  - 4-tab modal (`Folders`, `Extensions`, `Subcategories`, `Security & AI`) with custom toggle switches, custom select dropdowns, interactive tag/chip inputs, and subcategory filter pills in the file preview sheet.

### Build & Run (Rust)

```sh
cargo build --release
./target/release/sortmyfiles        # launches local UI (http://127.0.0.1:8787)
./target/release/sortmyfiles --folder ~/Downloads --inside --dry-run
```

---

## What it does

Sort My Files reads your Downloads folder and Desktop, works out what every file is, and shows you where each one would go. Nothing moves until you press **Move**.

| Kind | Goes to |
|---|---|
| Photos | Pictures |
| Screenshots | Pictures/Screenshots |
| Videos | Videos (Movies on a Mac) |
| Music | Music |
| Documents | Documents |
| Spreadsheets, slides, code | Folders inside Documents |
| Archives, installers | Folders inside Downloads |
| Duplicates (same contents, checked by reading the files) | Downloads/Duplicates |
| Everything else | Downloads/Other (stays put on a Desktop) |

## Safe by design

- **You see the plan first.** Nothing moves until you press Move.
- **It never deletes for good and never overwrites.** A name clash saves the new file as `name (2)`. The clean-up only uses the Recycle Bin or Trash.
- **One click to undo.** Every move is written down on your computer, so Undo works today or next week.
- **Your files stay with you.** It runs only on your computer and works offline. Nothing is uploaded.

## More than sorting

| Space report and clean-up | Share card |
|---|---|
| ![Space report](docs/img/space.png) | ![Share card](docs/img/card.png) |

- **Space report.** The **Space** button shows the 20 biggest files, and how much room your duplicates, old installers (30+ days) and old screenshots (90+ days) take.
- **Clean-up through the bin.** One click sends a group to the Recycle Bin (Windows) or Trash (Mac, Linux). You see the list and the size first. Nothing is deleted for good.
- **Share card.** After a tidy-up or a clean-up, save a picture with your numbers. It shows no file names and is made on your computer.

## Install

| Your computer | Download |
|---|---|
| Windows 10 and 11 | **[SortMyFiles.exe](https://github.com/Sakshammp4/sort-my-files/releases/latest/download/SortMyFiles.exe)** |
| Mac with Apple silicon (M1 and newer) | **[SortMyFiles-mac-apple-silicon.dmg](https://github.com/Sakshammp4/sort-my-files/releases/latest/download/SortMyFiles-mac-apple-silicon.dmg)** |
| Mac with an Intel chip | **[SortMyFiles-mac-intel.dmg](https://github.com/Sakshammp4/sort-my-files/releases/latest/download/SortMyFiles-mac-intel.dmg)** |
| Ubuntu, Debian, Mint | **[SortMyFiles-linux.deb](https://github.com/Sakshammp4/sort-my-files/releases/latest/download/SortMyFiles-linux.deb)** |
| Any other Linux (64-bit) | **[SortMyFiles-linux-x86_64.AppImage](https://github.com/Sakshammp4/sort-my-files/releases/latest/download/SortMyFiles-linux-x86_64.AppImage)** |

The apps are new and not signed, so Windows and macOS warn you the first time.

- **Windows:** double-click the `.exe`. If you see "Windows protected your PC", click **More info**, then **Run anyway**.
- **Mac:** open the `.dmg` and drag **Sort My Files** into **Applications**. Open it. If macOS says it cannot check the app, open **System Settings › Privacy & Security** and click **Open Anyway**. Then allow access to Downloads and Desktop.
- **Linux:** double-click the `.deb` and press **Install**. For the AppImage, allow it to run as a program in its Properties, then double-click it.

The page opens in your browser. Press **Sort**.

### With Python instead (any system, no warning)

```sh
curl -L -o ~/sortmyfiles.pyz https://github.com/Sakshammp4/sort-my-files/releases/latest/download/sortmyfiles.pyz && python3 ~/sortmyfiles.pyz
```

Options:

```sh
python3 sortmyfiles.pyz --folder ~/some/folder   # tidy any other folder, or a pendrive
python3 sortmyfiles.pyz --inside                 # keep everything inside the folder, one subfolder per kind
```

The same options work after `SortMyFiles.exe` on Windows.

## Three views

| Globe | Stacks | Heap |
|---|---|---|
| ![Globe view](docs/img/globe-dark.png) | ![Stacks view](docs/img/stacks.png) | ![Heap view](docs/img/heap.png) |
| Files sit on a turning globe and fly to their folders. | One stack per kind. The taller the stack, the more files. | A pile in the middle, folders beside it. |

## Good to know

- **Previews.** Photos show their real preview on every system. On a Mac you also see video frames and the first page of PDFs. On Windows and Linux, other files show a file icon for now.
- **Cloud folders.** If iCloud or OneDrive syncs your Desktop, files that move out of it leave the synced folder.
- **Only the top level.** It sorts the files directly in the folder. It does not open the folders inside it.
- **Tested on.** The automatic tests run on Windows, Mac and Linux on every change. Each release starts the Windows, Mac and Linux apps once and checks that they sort two files, put them back and send a duplicate to the bin. If something breaks on your computer, please [open an issue](https://github.com/Sakshammp4/sort-my-files/issues).

## For developers

```sh
git clone https://github.com/MeetBhingradiya/ForkStore-sort-my-files && cd ForkStore-sort-my-files
cargo run                          # run from source
cargo test                         # run unit tests
cargo build --release              # build target/release/sortmyfiles
```

- `src/` is the native Rust backend (`main.rs`, `config.rs`, `classifier.rs`, `gemini.rs`, `place.rs`, `server.rs`).
- `ui/index.html` is the embedded single-file frontend.
- Opened on its own, the page runs as a demo with 1,000 made-up files.
- The plan for the next versions is in [docs/PRD.md](docs/PRD.md).

## Made by

[Saksham Gupta](https://www.instagram.com/saksham.700x/). MIT licence.
