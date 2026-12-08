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
  <img src="https://img.shields.io/badge/python-3.8%2B-blue" alt="Python 3.8+">
</p>

![Sort My Files sorting 1,000 files from a globe into twelve folders](docs/img/demo.gif)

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
git clone https://github.com/Sakshammp4/sort-my-files && cd sort-my-files
python3 -m sortmyfiles                      # run from source
python3 -m unittest discover -s tests -v    # run the tests
python3 tools/build.py                      # build dist/sortmyfiles.pyz and the demo page
```

- `sortmyfiles/app.py` is the whole helper: one file, standard library only.
- `sortmyfiles/ui/index.html` is the whole page: one file, no outside code.
- Opened on its own, the page runs as a demo with 1,000 made-up files.
- The plan for the next versions is in [docs/PRD.md](docs/PRD.md).

## Made by

[Saksham Gupta](https://www.instagram.com/saksham.700x/). MIT licence.
