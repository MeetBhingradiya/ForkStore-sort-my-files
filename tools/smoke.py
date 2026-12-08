"""Checks a running Sort My Files helper from the outside, the way the page uses it:
it must answer, serve its page, list the folder, move two files and put them back.

    python tools/smoke.py PORT FOLDER      (the helper runs with --folder FOLDER --inside --port PORT)
"""
import json
import re
import sys
import time
from pathlib import Path
from urllib.request import Request, urlopen

port, inbox = int(sys.argv[1]), Path(sys.argv[2])
base = "http://127.0.0.1:%d" % port

for _ in range(40):                                  # the app may need a moment to start
    try:
        with urlopen(base + "/api/alive", timeout=2) as r:
            if json.loads(r.read()).get("app") == "sortmyfiles":
                break
    except Exception:
        time.sleep(1)
else:
    sys.exit("The app did not answer on port %d." % port)

page = urlopen(base + "/", timeout=5).read().decode()
found = re.search(r'"token": "([^"]+)"', page)
if not found:
    sys.exit("The page is not inside the app.")


def call(path, body=None):
    req = Request(base + path, data=json.dumps(body).encode() if body is not None else None,
                  headers={"X-SMF-Token": found.group(1), "Content-Type": "application/json"})
    with urlopen(req, timeout=10) as r:
        return json.loads(r.read())


names = sorted(x["name"] for x in call("/api/scan?place=folder")["files"])
assert names == ["notes.pdf", "photo.jpg"], names
assert call("/api/move", {"place": "folder", "names": names})["moved"] == 2
assert (inbox / "Photos" / "photo.jpg").is_file() and (inbox / "Documents" / "notes.pdf").is_file()
assert call("/api/undo", {"place": "folder"})["restored"] == 2
assert (inbox / "photo.jpg").is_file() and (inbox / "notes.pdf").is_file()
print("The app started, served its page, moved 2 files and put them back.")
