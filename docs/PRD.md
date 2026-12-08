# Sort My Files: product requirements

Version 0.2.0 · 9 December 2026 · Owner: Saksham Gupta ([@saksham.700x](https://www.instagram.com/saksham.700x/))

## 1. The one-line idea

Turn a messy Downloads folder or Desktop into tidy folders in seconds, on Windows, Mac and Linux, without ever deleting a file.

## 2. Why this exists

Everybody's Downloads folder is a mess: hundreds of photos, screenshots, videos, PDFs and old installers in one place. The tools that clean it are mostly paid, Mac-only or closed, and many people do not trust a "cleaner" app with their files.

Most of Saksham's audience uses Windows. They need a free tool that runs on their computer, shows what it will do before it does it, and can be checked by anyone because the code is open.

## 3. Who it is for

| Person | What they have | What they want |
|---|---|---|
| The student or office worker on Windows | 1,000+ files in Downloads, 400 screenshots on the Desktop | A clean folder without learning anything |
| The creator on a Mac | Raw videos, exports and installers mixed together | To find a file fast, and to choose what stays put |
| The careful person | Fear that a "cleaner" app deletes the wrong thing | Proof that nothing is deleted, and a way back |

None of them wants to read a manual. Most have never opened a terminal.

## 4. What good looks like

| Goal | How we measure it |
|---|---|
| A first-time user sorts a folder in under one minute | Time from opening the app to pressing Move, in five watched sessions |
| Nobody loses a file | Zero bug reports about a lost or overwritten file |
| It works on Windows without setup | The .exe starts on a clean Windows 10 and 11 machine |
| People trust it | GitHub stars, and comments that mention "safe" or "undo" |
| The reel brings users | Downloads of the .exe in the week after the reel (GitHub release count) |

Not goals for version 0.1: deleting files, cloud storage, phone apps, an account system, making money.

## 5. Product rules

These do not bend.

1. **Show first.** Nothing moves until the person presses Move.
2. **Never delete for good, never overwrite.** A name clash saves the new file as "name (2)". A clean-up only uses the Recycle Bin or Trash.
3. **Always a way back.** Every move is written down, and Undo reverses the last tidy-up.
4. **Stay on the computer.** No upload, no account, no tracking. It works offline.
5. **Plain words.** No setting needs an explanation.

## 6. What version 0.1 does

### 6.1 Reading the folder

- Reads the top level of Downloads and Desktop. It does not open folders inside them.
- Skips hidden files, unfinished downloads (`.crdownload`, `.part`) and system files.
- Puts every file in one of twelve kinds:

| Kind | Found by | Goes to |
|---|---|---|
| Photos | jpg, png, heic, raw… | Pictures |
| Screenshots | The file name ("Screenshot…", "Screen Recording…") | Pictures/Screenshots |
| Videos | mp4, mov, mkv… | Videos (Movies on a Mac) |
| Music | mp3, wav, m4a… | Music |
| Documents | pdf, docx, txt… | Documents |
| Spreadsheets | xlsx, csv, numbers… | Documents/Spreadsheets |
| Slides | pptx, key… | Documents/Slides |
| Code | json, py, html, sql… | Documents/Code |
| Archives | zip, rar, 7z… | Downloads/Archives |
| Installers | exe, msi, dmg, pkg… | Downloads/Installers |
| Duplicates | Same contents (see 6.2) | Downloads/Duplicates |
| Everything else | No known type | Downloads/Other (stays put on a Desktop) |

- On Windows it asks the system where Pictures, Videos, Music and Documents really are, because OneDrive often moves them.

### 6.2 Duplicates

- Two files are duplicates only when their contents match. The app reads the files; it does not trust names.
- Files of the same size are compared by a SHA-256 hash. Very large files are sampled at the start, middle and end to stay fast.
- The original stays where its kind sends it. The copy (a name like "report (1)", or the newer file) goes to Duplicates.
- Nothing is deleted. The person decides what to do with the Duplicates folder.

### 6.3 The preview

- Every file appears on screen and flies to the folder it would go to. Nothing has moved yet.
- Three views, one switch: **Globe** (files on a turning sphere), **Stacks** (one stack per kind; the height is the file count), **Heap** (a pile in the middle).
- A "Size by category" bar shows what takes the space.
- Each kind has a card: the file count, the size, where it goes, small previews, and a switch to leave that kind alone.
- A click on a card lists its files.
- Photos show their real preview on every system. On a Mac, videos and PDFs do too.

### 6.4 Moving and undoing

- Move asks once, then moves the chosen files in about a second.
- The helper works out each file's destination itself. The page can only say which files to move, never where to.
- Undo puts every file back and removes the folders the tidy-up made, if they are empty.
- The record of moves lives in `~/.sortmyfiles/history.json`, so Undo still works next week.

### 6.5 Running it

- **Windows:** one `.exe`, no install.
- **Mac:** a `.dmg` with a normal app, one for Apple silicon and one for Intel.
- **Linux:** a `.deb` for Ubuntu, Debian and Mint, and an AppImage for everything else.
- **Any system with Python 3.8+:** one file, `sortmyfiles.pyz`.
- Each one opens the page in the browser.
- `--folder PATH` sorts any other folder. `--inside` keeps everything inside that folder.
- The helper stops by itself five minutes after the page is closed.

### 6.6 The demo

- The same page, opened without the helper, plays with 1,000 made-up files and moves nothing.
- It runs on the website, so people can watch it before they download anything.

## 7. How a person moves through it

1. Open the app. The page shows the folder, its size and the twelve kinds.
2. Press **Sort**. The files fly to their cards.
3. Read the plan. Switch off any kind to leave it alone. Click a card to see its files.
4. Press **Move**, then confirm.
5. See "All sorted". Press **Undo** if it was a mistake.

## 8. How it is built

- **Helper:** one Python file, standard library only. It serves the page on `127.0.0.1`, reads the folder, moves files and keeps the history.
- **Page:** one HTML file with no outside code. It draws the animation on a canvas.
- **Between them:** five small addresses (`scan`, `preview`, `move`, `undo`, `alive`). Every call needs a secret that the helper makes fresh on each start.
- **Safety in the code:**
  - The helper answers only requests from this computer that name it by its local address.
  - File names with a path in them are refused.
  - A move fails instead of overwriting.
- **Tests:** 12 automatic tests cover the kinds, duplicates, moving, Undo, name clashes and the page's access rules. GitHub runs them on Windows, Mac and Linux on every change.
- **Releases:** GitHub builds the apps for Windows, Mac and Linux from the public code. It starts each one once and checks that it sorts two files and puts them back.

## 9. Risks

| Risk | What we do about it |
|---|---|
| Windows and macOS warn about the apps because they are not signed | The website and the README show the clicks. Signing costs money (an Apple developer account, a Windows certificate); revisit if downloads grow |
| Nobody has watched the apps run on a real Windows or Linux desktop yet | The tests and a start, move and undo check run on GitHub's Windows, Mac and Linux machines. A person must still try each one before the reel |
| A person moves files they need in Downloads (for example raw videos) | The switch on each card, the confirm step and Undo |
| A cloud-synced Desktop (iCloud, OneDrive) | Moved files leave the synced folder. Say so in the README; add a warning in the app later |
| The name is common | It says what the tool does. The repo is `sort-my-files` |

## 10. Version 0.2: more than sorting (built 9 December 2026)

Sorting makes a folder tidy. People also want space back, and less work next time. Version 0.2 added three things.

### 10.1 Space report

- A **Space** button in the toolbar opens the report.
- It answers one question: what is eating my disk?
  - The 20 biggest files in the folder, with size and age.
  - How much the duplicates take.
  - Installers older than 30 days ("you have probably installed this already").
  - Screenshots older than 90 days.
- Every number is a button that lists the files.
- It only reads. Nothing moves from this tab unless the person asks (10.2).

### 10.2 Clean-up with the Recycle Bin

- From the Space report, a person can send a group to the **Recycle Bin** (Windows) or **Trash** (Mac, Linux): duplicates, old installers, old screenshots.
- It is never a hard delete. The files stay in the bin until the person empties it.
- Only those three groups can go to the bin. The helper checks every file name against the groups itself.
- On a Mac it asks Finder first, so "Put Back" works. If Finder is not allowed, it moves the files into the Trash folder directly.
- It always shows the list and the total size first, and asks once.

### 10.3 Share card

- After a tidy-up or a clean-up, one button makes a picture: "I just sorted 936 files · 18.1 GB, and freed 4.6 GB", with a ring of where the files went.
- It shows numbers only. No file names and no folder names, so nothing private can leak.
- The picture is made on the computer and saved or copied; the app uploads nothing.
- Why: people post it, and every post is a free advert for the tool.

### 10.4 Later

| Version | Add | Why |
|---|---|---|
| 0.3 | **Auto mode:** sort every new download by itself | Tidy once, stay tidy |
| 0.3 | **Folders by date:** Photos/2026/December | Easier to find old photos |
| 0.3 | **Your own rules:** "Invoice*" → Documents/Invoices | Power users |
| Later | Video and PDF previews on Windows and Linux, signed apps, more languages (Hindi first) | Polish |

## 11. Open questions

- Should "Everything else" stay in Downloads by default, like it does on a Desktop?
- Should the app warn when Downloads holds files that are open in another app?
- Which view should be the default? It is Globe now.
