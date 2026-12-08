"""Sort My Files: tidy a messy Downloads folder or Desktop, safely.

A small local helper. It serves one page on this computer only, shows where every
file would go, and moves files only after you press the button. It never deletes
and never overwrites, and the last tidy-up can be undone.

    python -m sortmyfiles                 # Downloads and Desktop
    python -m sortmyfiles --folder ~/x    # any other folder
    python -m sortmyfiles --inside        # keep everything inside the sorted folder
"""
import argparse
import hashlib
import hmac
import json
import os
import pkgutil
import re
import secrets
import shutil
import subprocess
import sys
import tempfile
import threading
import time
import webbrowser
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from urllib.parse import parse_qs, quote, urlparse
from urllib.request import urlopen

VERSION = "0.2.0"
APP_DIR = Path.home() / ".sortmyfiles"            # history and "already running" note
HISTORY = APP_DIR / "history.json"
RUNNING = APP_DIR / "running.json"

# ---------------------------------------------------------------- kinds of files
# (id, folder name, extensions). The order is the order on the page.
KINDS = [
    ("img", "Photos", "jpg jpeg png gif webp heic heif bmp tif tiff svg avif raw cr2 nef arw dng"),
    ("shot", "Screenshots", ""),
    ("vid", "Videos", "mp4 mov m4v mkv avi webm wmv flv mpg mpeg 3gp"),
    ("aud", "Music", "mp3 m4a wav aac flac ogg opus wma aiff aif mid midi"),
    ("doc", "Documents", "pdf doc docx pages txt rtf md odt epub mobi"),
    ("sheet", "Spreadsheets", "xls xlsx xlsm csv tsv numbers ods"),
    ("slide", "Slides", "ppt pptx key odp"),
    ("arch", "Archives", "zip rar 7z tar gz tgz bz2 xz zst"),
    ("inst", "Installers", "dmg pkg exe msi msix appx apk ipa iso deb rpm appimage"),
    ("code", "Code", "json xml html htm css js mjs ts tsx jsx py ipynb java c cpp h cs go rs rb php swift kt "
                     "sql yaml yml toml ini sh bat ps1 log"),
    ("dup", "Duplicates", ""),
    ("other", "Other", ""),
]
LABEL = {k: label for k, label, _ in KINDS}
KIND_OF_EXT = {e: k for k, _, exts in KINDS for e in exts.split()}
SCREEN_NAME = re.compile(r"^(screen ?shot|screen ?recording|screen ?capture|simulator screen ?shot|cleanshot|snip|capture)\b", re.I)
COPY_NAME = re.compile(r"( \(\d+\)| copy( \d+)?| - copy( \(\d+\))?|_copy\d*)$", re.I)
UNFINISHED = (".crdownload", ".part", ".partial", ".download", ".opdownload", ".tmp")
IGNORED = {"desktop.ini", "thumbs.db", ".ds_store", ".localized"}
WEB_IMAGES = {"jpg", "jpeg", "png", "gif", "webp", "bmp", "avif"}     # a browser can show these itself
MAC_IMAGES = {"heic", "heif", "tif", "tiff"}                          # macOS can convert these (sips)
OLD_INSTALLER_DAYS, OLD_SCREENSHOT_DAYS = 30, 90        # the space report calls these "old"
BIN_NAME = "Recycle Bin" if sys.platform.startswith("win") else "Trash"
MAC_LOOKS = {"pdf", "mov", "mp4", "m4v", "doc", "docx", "pages", "txt", "rtf", "md", "xls", "xlsx",
             "numbers", "csv", "ppt", "pptx", "key"}                  # macOS can draw these (Quick Look)


def ext_of(name):
    return name.rsplit(".", 1)[1].lower() if "." in name[1:] else ""


def kind_of(name):
    if SCREEN_NAME.match(name):
        return "shot"
    return KIND_OF_EXT.get(ext_of(name), "other")


# ---------------------------------------------------------------- where things live
def _windows_folder(key, fallback):
    """The real location of a Windows user folder (it can be moved, for example into OneDrive)."""
    try:
        import winreg
        with winreg.OpenKey(winreg.HKEY_CURRENT_USER, r"Software\Microsoft\Windows\CurrentVersion\Explorer\User Shell Folders") as k:
            value = winreg.QueryValueEx(k, key)[0]
        return Path(os.path.expandvars(value))
    except Exception:
        return Path.home() / fallback


def user_folders():
    home = Path.home()
    if sys.platform.startswith("win"):
        return {
            "downloads": _windows_folder("{374DE290-123F-4565-9164-39C4925E467B}", "Downloads"),
            "desktop": _windows_folder("Desktop", "Desktop"),
            "pictures": _windows_folder("My Pictures", "Pictures"),
            "videos": _windows_folder("My Video", "Videos"),
            "music": _windows_folder("My Music", "Music"),
            "documents": _windows_folder("Personal", "Documents"),
        }
    videos = "Movies" if sys.platform == "darwin" else "Videos"
    return {"downloads": home / "Downloads", "desktop": home / "Desktop", "pictures": home / "Pictures",
            "videos": home / videos, "music": home / "Music", "documents": home / "Documents"}


def tidy_path(path):
    """A path as people write it: ~/Pictures instead of /Users/me/Pictures."""
    try:
        return "~/" + Path(path).relative_to(Path.home()).as_posix()
    except ValueError:
        return str(path)


class Place:
    """One folder that can be tidied, and where each kind of file goes from there."""

    def __init__(self, key, root, inside=False, keep_unknown=False, spill=None):
        self.key, self.root = key, Path(root).expanduser().resolve()
        f = user_folders()
        spill = Path(spill) if spill else self.root           # archives, installers, duplicates and the rest
        if inside:
            self.dests = {k: self.root / LABEL[k] for k in LABEL}
        else:
            self.dests = {
                "img": f["pictures"], "shot": f["pictures"] / "Screenshots", "vid": f["videos"], "aud": f["music"],
                "doc": f["documents"], "sheet": f["documents"] / "Spreadsheets", "slide": f["documents"] / "Slides",
                "code": f["documents"] / "Code", "arch": spill / "Archives", "inst": spill / "Installers",
                "dup": spill / "Duplicates", "other": spill / "Other",
            }
        if keep_unknown:                                      # on a Desktop, shortcuts and unknown files stay
            self.dests["other"] = None

    # ---- reading the folder
    def _entries(self):
        own = {Path(sys.argv[0]).resolve(), Path(sys.executable).resolve()}
        with os.scandir(self.root) as it:
            for e in it:
                low = e.name.lower()
                if e.name.startswith((".", "~$")) or low in IGNORED or low.endswith(UNFINISHED):
                    continue
                if not e.is_file(follow_symlinks=False) or Path(e.path).resolve() in own:
                    continue
                yield e

    def scan(self):
        files = []
        for e in self._entries():
            st = e.stat(follow_symlinks=False)
            files.append({"name": e.name, "size": st.st_size, "time": int(st.st_mtime), "ext": ext_of(e.name), "kind": kind_of(e.name)})
        self._mark_duplicates(files)
        files.sort(key=lambda x: x["name"].lower())
        return files

    def _mark_duplicates(self, files):
        """Two files are duplicates when their contents match. The copy (a name like "x (1)", or the newer one) moves."""
        by_size = {}
        for x in files:
            if x["size"] > 0:
                by_size.setdefault(x["size"], []).append(x)
        for group in by_size.values():
            if len(group) < 2:
                continue
            by_print = {}
            for x in group:
                try:
                    by_print.setdefault(fingerprint(self.root / x["name"], x["size"]), []).append(x)
                except OSError:
                    pass
            for same in by_print.values():
                if len(same) < 2:
                    continue
                same.sort(key=lambda x: (bool(COPY_NAME.search(Path(x["name"]).stem)), x["time"], len(x["name"])))
                for x in same[1:]:
                    x["was"], x["kind"], x["copyOf"] = x["kind"], "dup", same[0]["name"]

    def plan(self):
        """What would move: every file that has a destination other than where it already is."""
        out = []
        for x in self.scan():
            dest = self.dests.get(x["kind"])
            if dest is None or dest == self.root:
                continue
            out.append(x)
        return out

    def describe(self):
        files, total = self.plan(), sum(1 for _ in self._entries())
        return {
            "place": self.key, "path": tidy_path(self.root), "files": files, "staying": total - len(files),
            "kinds": [{"id": k, "name": LABEL[k], "to": tidy_path(self.dests[k]) if self.dests.get(k) else None} for k in LABEL],
            "previews": sorted(previewable()), "lastMove": last_move(self.key, self.root),
        }

    # ---- space: what takes the room, and what could go to the bin
    def clutter(self, files=None):
        """Three groups a person can usually let go of. Nothing else can be sent to the bin."""
        files, now = self.scan() if files is None else files, time.time()
        old = lambda x, days: now - x["time"] > days * 86400
        return {
            "dup": [x for x in files if x["kind"] == "dup"],
            "inst": [x for x in files if x["kind"] == "inst" and old(x, OLD_INSTALLER_DAYS)],
            "shot": [x for x in files if x["kind"] == "shot" and old(x, OLD_SCREENSHOT_DAYS)],
        }

    def space(self):
        files = self.scan()
        by_size = lambda xs: sorted(xs, key=lambda x: -x["size"])
        slim = lambda x: {"name": x["name"], "size": x["size"], "time": x["time"], "kind": x.get("was") or x["kind"]}
        return {
            "place": self.key, "path": tidy_path(self.root), "bin": BIN_NAME,
            "count": len(files), "size": sum(x["size"] for x in files),
            "biggest": [slim(x) for x in by_size(files)[:20]],
            "groups": [{"id": k, "count": len(xs), "size": sum(x["size"] for x in xs), "files": [slim(x) for x in by_size(xs)[:500]]}
                       for k, xs in self.clutter(files).items()],
        }

    def bin(self, group, names):
        """Send files of one clutter group to the Recycle Bin / Trash. Never a hard delete."""
        members = {x["name"]: x for x in self.clutter().get(group, [])}
        binned, freed, skipped = 0, 0, []
        wanted = [n for n in names if n in members]
        skipped += [{"name": str(n)[:200], "why": "not in this group any more"} for n in names if n not in members]
        failed = send_to_bin([self.root / n for n in wanted])
        for n in wanted:
            if n in failed:
                skipped.append({"name": n, "why": failed[n]})
            else:
                binned, freed = binned + 1, freed + members[n]["size"]
        return {"binned": binned, "freed": freed, "bin": BIN_NAME, "skipped": skipped}

    # ---- moving
    def move(self, names):
        plan = {x["name"]: x for x in self.plan()}
        moves, made, skipped = [], [], []
        for name in names:
            x = plan.get(name)
            if not x:
                skipped.append({"name": str(name)[:200], "why": "not in the folder any more"})
                continue
            dest = self.dests[x["kind"]]
            try:
                if not dest.is_dir():
                    dest.mkdir(parents=True)
                    made.append(str(dest))
                target = free_name(dest, name)
                safe_move(self.root / name, dest / target)
                moves.append({"name": name, "to": str(dest), "as": target})
            except OSError as e:
                skipped.append({"name": name, "why": e.strerror or str(e)})
        if moves:
            runs = read_history()
            runs.append({"place": self.key, "root": str(self.root), "when": time.strftime("%Y-%m-%d %H:%M"), "moves": moves, "made": made})
            write_history(runs[-50:])
        return {"moved": len(moves), "skipped": skipped}

    def undo(self):
        runs = read_history()
        idx = next((i for i in range(len(runs) - 1, -1, -1) if runs[i].get("place") == self.key and runs[i].get("root") == str(self.root)), None)
        if idx is None:
            return {"restored": 0, "skipped": [{"name": "", "why": "there is no tidy-up to undo"}]}
        run, allowed, restored, left, skipped = runs[idx], {str(d) for d in self.dests.values() if d}, 0, [], []
        for m in reversed(run["moves"]):
            src = Path(m["to"]) / m["as"]
            try:
                if m["to"] not in allowed or not plain_name(m["as"]) or not plain_name(m["name"]):
                    raise OSError("this entry does not look right")
                if not src.is_file():
                    raise OSError("the file is no longer there")
                safe_move(src, self.root / free_name(self.root, m["name"]))
                restored += 1
            except OSError as e:
                left.append(m)
                skipped.append({"name": m["name"], "why": e.strerror or str(e)})
        for d in run.get("made", []):                         # folders this tidy-up made, if they are empty again
            if d in allowed:
                try:
                    junk = Path(d) / ".DS_Store"
                    if junk.exists() and len(os.listdir(d)) == 1:
                        junk.unlink()
                    os.rmdir(d)
                except OSError:
                    pass
        if left:
            run["moves"] = list(reversed(left))
        else:
            runs.pop(idx)
        write_history(runs)
        return {"restored": restored, "skipped": skipped}


def fingerprint(path, size, chunk=4 * 1024 * 1024):
    """A hash of the contents. Big files are sampled at the start, middle and end to stay quick."""
    h = hashlib.sha256()
    with open(path, "rb") as f:
        if size <= 16 * chunk:
            for block in iter(lambda: f.read(1024 * 1024), b""):
                h.update(block)
        else:
            for at in (0, size // 2, size - chunk):
                f.seek(at)
                h.update(f.read(chunk))
    return h.hexdigest()


def plain_name(name):
    return (isinstance(name, str) and 0 < len(name) <= 255 and name == os.path.basename(name)
            and name not in (".", "..") and "\0" not in name and "/" not in name and "\\" not in name)


def free_name(folder, name):
    """A name that is not taken in folder: "a.pdf" becomes "a (2).pdf". Nothing is ever overwritten."""
    if not os.path.lexists(os.path.join(folder, name)):
        return name
    stem, dot, ext = name.rpartition(".") if "." in name[1:] else (name, "", "")
    for i in range(2, 10000):
        candidate = "%s (%d)%s%s" % (stem, i, dot, ext)
        if not os.path.lexists(os.path.join(folder, candidate)):
            return candidate
    raise OSError("no free name for " + name)


def safe_move(src, dst):
    if os.path.lexists(dst):
        raise OSError("a file with this name is already there")
    try:
        os.rename(src, dst)
    except OSError:
        if os.path.lexists(dst):
            raise
        shutil.move(str(src), str(dst))                       # another disk: copy, then remove the original


# ---------------------------------------------------------------- the Recycle Bin / Trash
FINDER_TIMEOUT = 45


def send_to_bin(paths):
    """Moves files to the system's bin. Returns {file name: reason} for the ones that could not go."""
    paths, failed = [Path(p) for p in paths], {}
    if not paths:
        return failed
    if sys.platform == "darwin":
        _bin_mac_finder(paths)                                # one request for all: Finder keeps "Put Back" working
    for p in paths:
        if not p.exists():
            continue
        try:
            if sys.platform.startswith("win"):
                _bin_windows(p)
            elif sys.platform == "darwin":
                _bin_mac_folder(p)
            else:
                _bin_linux(p)
            if p.exists():
                raise OSError("it is still there")
        except Exception as e:
            failed[p.name] = getattr(e, "strerror", None) or str(e) or "could not move it to the " + BIN_NAME
    return failed


def _bin_windows(path):
    import ctypes
    from ctypes import wintypes

    class SHFILEOPSTRUCTW(ctypes.Structure):
        _fields_ = [("hwnd", wintypes.HWND), ("wFunc", wintypes.UINT), ("pFrom", wintypes.LPCWSTR), ("pTo", wintypes.LPCWSTR),
                    ("fFlags", ctypes.c_ushort), ("fAnyOperationsAborted", wintypes.BOOL), ("hNameMappings", wintypes.LPVOID),
                    ("lpszProgressTitle", wintypes.LPCWSTR)]

    # FO_DELETE with "allow undo" recycles. The last flag makes Windows ask before it would destroy a file
    # for good (a file too big for the bin, a drive without one) instead of doing it silently.
    FO_DELETE, ALLOW_UNDO, NO_CONFIRM, SILENT, NO_ERROR_UI, WARN_BEFORE_DESTROY = 3, 0x40, 0x10, 0x4, 0x400, 0x4000
    names = ctypes.create_unicode_buffer(str(path) + "\0")   # the list of names ends with two zeros
    op = SHFILEOPSTRUCTW(None, FO_DELETE, ctypes.cast(names, wintypes.LPCWSTR), None,
                         ALLOW_UNDO | NO_CONFIRM | SILENT | NO_ERROR_UI | WARN_BEFORE_DESTROY, False, None, None)
    code = ctypes.windll.shell32.SHFileOperationW(ctypes.byref(op))
    if code or op.fAnyOperationsAborted:
        raise OSError("Windows did not move it to the Recycle Bin (code %d)" % code)


def _bin_mac_finder(paths):
    if os.environ.get("SMF_NO_FINDER"):                       # for tests: use the folder way only
        return
    items = ", ".join("POSIX file %s as alias" % json.dumps(str(p)) for p in paths)
    try:
        subprocess.run(["osascript", "-e", 'tell application "Finder" to delete {%s}' % items],
                       stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, timeout=FINDER_TIMEOUT)
    except (OSError, subprocess.SubprocessError):
        pass                                                  # not allowed to ask Finder: the folder way below still works


def _bin_mac_folder(path):
    trash = Path.home() / ".Trash"
    stem, dot, ext = path.name.rpartition(".") if "." in path.name[1:] else (path.name, "", "")
    for i in range(1000):                                     # a name with the time in it cannot clash with what is in the Trash
        name = "%s %s%s%s%s" % (stem, time.strftime("%H.%M.%S"), " %d" % i if i else "", dot, ext)
        try:
            os.link(path, trash / name)                       # fails if the name exists; never overwrites
        except FileExistsError:
            continue
        except OSError:                                       # no hard links here: a plain move, the name is already unique
            os.rename(path, trash / name)
            return
        os.unlink(path)
        return
    raise OSError("no free name in the Trash")


def _bin_linux(path):
    gio = shutil.which("gio")
    if gio and not os.environ.get("SMF_NO_GIO"):
        try:
            if subprocess.run([gio, "trash", str(path)], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, timeout=30).returncode == 0 and not path.exists():
                return
        except (OSError, subprocess.SubprocessError):
            pass
    base = Path(os.environ.get("XDG_DATA_HOME") or Path.home() / ".local" / "share") / "Trash"
    (base / "files").mkdir(parents=True, exist_ok=True)
    (base / "info").mkdir(parents=True, exist_ok=True)
    name = free_name(base / "files", path.name)
    info = base / "info" / (name + ".trashinfo")              # the freedesktop.org trash format, so file managers can restore it
    info.write_text("[Trash Info]\nPath=%s\nDeletionDate=%s\n" % (quote(str(path)), time.strftime("%Y-%m-%dT%H:%M:%S")), encoding="utf-8")
    try:
        os.rename(path, base / "files" / name)                # same disk only: a file on another disk is left alone
    except OSError:
        info.unlink()
        raise OSError("its disk has no Trash that Sort My Files can reach")


def read_history():
    try:
        data = json.loads(HISTORY.read_text(encoding="utf-8"))
        return data if isinstance(data, list) else []
    except (OSError, ValueError):
        return []


def write_history(runs):
    APP_DIR.mkdir(exist_ok=True)
    tmp = HISTORY.with_suffix(".tmp")
    tmp.write_text(json.dumps(runs, ensure_ascii=False, indent=1), encoding="utf-8")
    os.replace(tmp, HISTORY)


def last_move(key, root):
    for run in reversed(read_history()):
        if run.get("place") == key and run.get("root") == str(root):
            return {"count": len(run["moves"]), "when": run["when"]}
    return None


# ---------------------------------------------------------------- previews
SIPS, QLMANAGE = shutil.which("sips"), shutil.which("qlmanage")
CACHE = None


def previewable():
    exts = set(WEB_IMAGES)
    if SIPS:
        exts |= MAC_IMAGES
    if QLMANAGE:
        exts |= MAC_LOOKS
    return exts


def preview(path):
    """(bytes, content type) of a small picture of the file, or None."""
    global CACHE
    ext, st = ext_of(path.name), path.stat()
    if CACHE is None:
        CACHE = tempfile.mkdtemp(prefix="sortmyfiles-")
    key = hashlib.sha1(("%s|%d|%d" % (path, st.st_mtime_ns, st.st_size)).encode()).hexdigest()
    try:
        if SIPS and ext in (WEB_IMAGES | MAC_IMAGES) - {"gif"}:
            out = os.path.join(CACHE, key + ".jpg")
            if not os.path.isfile(out):
                subprocess.run([SIPS, "-Z", "320", "-s", "format", "jpeg", str(path), "--out", out],
                               stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, timeout=20)
            if os.path.isfile(out):
                return Path(out).read_bytes(), "image/jpeg"
        if QLMANAGE and ext in MAC_LOOKS:
            out = os.path.join(CACHE, key + ".png")
            if not os.path.isfile(out):
                tmp = tempfile.mkdtemp(dir=CACHE)
                subprocess.run([QLMANAGE, "-t", "-s", "320", "-o", tmp, str(path)],
                               stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, timeout=20)
                made = [n for n in os.listdir(tmp) if n.lower().endswith(".png")]
                if made:
                    os.replace(os.path.join(tmp, made[0]), out)
                shutil.rmtree(tmp, ignore_errors=True)
            if os.path.isfile(out):
                return Path(out).read_bytes(), "image/png"
    except (OSError, subprocess.SubprocessError):
        pass
    if ext in WEB_IMAGES and st.st_size <= 30 * 1024 * 1024:
        return path.read_bytes(), "image/" + {"jpg": "jpeg"}.get(ext, ext)
    return None


# ---------------------------------------------------------------- the local page
def page_html():
    here = Path(__file__).resolve().parent / "ui" / "index.html"
    if here.is_file():
        return here.read_text(encoding="utf-8")
    return pkgutil.get_data("sortmyfiles", "ui/index.html").decode("utf-8")       # inside a .pyz


class Handler(BaseHTTPRequestHandler):
    places, token, seen = {}, "", [time.time()]
    server_version = "SortMyFiles/" + VERSION

    def log_message(self, *args):
        pass

    def reply(self, code, body, kind="application/json; charset=utf-8"):
        if not isinstance(body, bytes):
            body = json.dumps(body, ensure_ascii=False).encode()
        self.send_response(code)
        self.send_header("Content-Type", kind)
        self.send_header("Content-Length", str(len(body)))
        self.send_header("Cache-Control", "no-store")
        self.send_header("X-Content-Type-Options", "nosniff")
        self.end_headers()
        self.wfile.write(body)

    def local(self):
        """Only this computer, and only by its local name: a website cannot point its own name at us."""
        host = (self.headers.get("Host") or "").rsplit(":", 1)[0].lower()
        return self.client_address[0] in ("127.0.0.1", "::1") and host in ("127.0.0.1", "localhost", "[::1]")

    def allowed(self):
        ok = self.local() and hmac.compare_digest(self.headers.get("X-SMF-Token", ""), self.token)
        if ok:
            self.seen[0] = time.time()
        return ok

    def handle_one(self, work):
        try:
            work()
        except (BrokenPipeError, ConnectionResetError):
            pass
        except PermissionError as e:
            self.reply(403, {"error": "no access", "path": tidy_path(e.filename or "")})
        except Exception as e:                               # the page gets an answer, whatever went wrong
            self.reply(500, {"error": "%s: %s" % (type(e).__name__, e)})

    def do_GET(self):
        self.handle_one(self.get)

    def do_POST(self):
        self.handle_one(self.post)

    def get(self):
        url = urlparse(self.path)
        q = parse_qs(url.query)
        if url.path == "/":
            if not self.local():
                return self.reply(403, b"Sort My Files only answers on this computer.", "text/plain; charset=utf-8")
            boot = json.dumps({"token": self.token, "places": list(self.places), "version": VERSION}).replace("</", "<\\/")
            return self.reply(200, page_html().replace("<!--SMF-->", "<script>window.SMF=%s</script>" % boot, 1).encode(), "text/html; charset=utf-8")
        if url.path == "/api/alive":
            return self.reply(200, {"ok": True, "app": "sortmyfiles"}) if self.local() else self.reply(403, {"error": "local only"})
        if not self.allowed():
            return self.reply(403, {"error": "not allowed"})
        place = self.places.get(q.get("place", [""])[0])
        if not place:
            return self.reply(404, {"error": "unknown place"})
        if url.path == "/api/scan":
            return self.reply(200, place.describe())
        if url.path == "/api/space":
            return self.reply(200, place.space())
        if url.path == "/api/preview":
            name = q.get("name", [""])[0]
            path = place.root / name
            found = preview(path) if plain_name(name) and path.is_file() and not path.is_symlink() else None
            return self.reply(200, found[0], found[1]) if found else self.reply(404, {"error": "no preview"})
        self.reply(404, {"error": "not found"})

    def post(self):
        if not self.allowed():
            return self.reply(403, {"error": "not allowed"})
        try:
            size = int(self.headers.get("Content-Length") or 0)
            body = json.loads(self.rfile.read(size)) if 0 < size < 30_000_000 else {}
        except ValueError:
            return self.reply(400, {"error": "bad request"})
        place = self.places.get(body.get("place")) if isinstance(body, dict) else None
        if not place:
            return self.reply(404, {"error": "unknown place"})
        path = urlparse(self.path).path
        if path == "/api/move":
            names = body.get("names")
            if not isinstance(names, list) or not all(plain_name(n) for n in names):
                return self.reply(400, {"error": "bad list of files"})
            return self.reply(200, place.move(names))
        if path == "/api/undo":
            return self.reply(200, place.undo())
        if path == "/api/bin":
            names = body.get("names")
            if not isinstance(names, list) or not all(plain_name(n) for n in names) or body.get("group") not in ("dup", "inst", "shot"):
                return self.reply(400, {"error": "bad list of files"})
            return self.reply(200, place.bin(body["group"], names))
        self.reply(404, {"error": "not found"})


def already_running():
    """If a helper is already up, return its address so a second start just opens the page."""
    try:
        info = json.loads(RUNNING.read_text(encoding="utf-8"))
        with urlopen("http://127.0.0.1:%d/api/alive" % info["port"], timeout=1.5) as r:
            if json.loads(r.read()).get("app") == "sortmyfiles":
                return "http://127.0.0.1:%d/" % info["port"]
    except Exception:
        pass
    return None


def make_server(places, port=0):
    Handler.places, Handler.token, Handler.seen = places, secrets.token_urlsafe(18), [time.time()]
    for candidate in ([port] if port else list(range(8787, 8797)) + [0]):
        try:
            return ThreadingHTTPServer(("127.0.0.1", candidate), Handler)
        except OSError:
            continue
    raise SystemExit("Sort My Files could not find a free port.")


def main(argv=None):
    if sys.stdout is None:                                    # a windowed .exe has no console to print to
        sys.stdout = sys.stderr = open(os.devnull, "w")
    ap = argparse.ArgumentParser(prog="sortmyfiles", description="Tidy a messy Downloads folder or Desktop, safely.")
    ap.add_argument("--folder", help="tidy this folder instead of Downloads and Desktop")
    ap.add_argument("--inside", action="store_true", help="keep everything inside the folder, in one subfolder per kind")
    ap.add_argument("--port", type=int, default=0)
    ap.add_argument("--no-open", action="store_true", help="do not open the browser")
    ap.add_argument("--stay", action="store_true", help="keep running after the page is closed")
    ap.add_argument("--version", action="version", version="Sort My Files " + VERSION)
    a = ap.parse_args(argv)

    if not a.folder and not a.port:
        url = already_running()
        if url:
            print("Sort My Files is already running: " + url)
            if not a.no_open:
                webbrowser.open(url)
            return
    if a.folder:
        root = Path(a.folder).expanduser()
        if not root.is_dir():
            raise SystemExit("Folder not found: %s" % root)
        places = {"folder": Place("folder", root, inside=a.inside)}
    else:
        f = user_folders()
        places = {"downloads": Place("downloads", f["downloads"], inside=a.inside)}
        if f["desktop"].is_dir() and f["desktop"].resolve() != f["downloads"].resolve():
            places["desktop"] = Place("desktop", f["desktop"], inside=a.inside, keep_unknown=True, spill=f["downloads"])
        if not f["downloads"].is_dir():
            raise SystemExit("Downloads folder not found: %s" % f["downloads"])

    httpd = make_server(places, a.port)
    port = httpd.server_address[1]
    url = "http://127.0.0.1:%d/" % port
    try:
        APP_DIR.mkdir(exist_ok=True)
        RUNNING.write_text(json.dumps({"port": port, "pid": os.getpid()}), encoding="utf-8")
    except OSError:
        pass
    if not a.stay:                                            # the page says hello every 20 s; leave when it is gone
        def watch():
            while time.time() - Handler.seen[0] < 300:
                time.sleep(2)
            httpd.shutdown()
        threading.Thread(target=watch, daemon=True).start()
    print("Sort My Files %s\n  page:    %s\n  folders: %s\n  stop:    Ctrl+C (or close the page; it stops by itself after 5 minutes)"
          % (VERSION, url, ", ".join(str(p.root) for p in places.values())))
    if not a.no_open:
        threading.Timer(0.4, webbrowser.open, [url]).start()
    try:
        httpd.serve_forever()
    except KeyboardInterrupt:
        pass
    finally:
        if CACHE:
            shutil.rmtree(CACHE, ignore_errors=True)
        try:
            RUNNING.unlink()
        except OSError:
            pass


if __name__ == "__main__":
    main()
