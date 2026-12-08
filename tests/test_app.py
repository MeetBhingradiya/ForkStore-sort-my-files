import json
import os
import tempfile
import threading
import unittest
from pathlib import Path
from urllib.error import HTTPError
from urllib.request import Request, urlopen

from sortmyfiles import app


def fill(folder, files):
    for name, data in files.items():
        (Path(folder) / name).write_bytes(data)


class Base(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.root = Path(self.tmp.name).resolve() / "inbox"
        self.root.mkdir()
        self.old = (app.APP_DIR, app.HISTORY, app.RUNNING)
        app.APP_DIR = Path(self.tmp.name).resolve() / "state"
        app.HISTORY, app.RUNNING = app.APP_DIR / "history.json", app.APP_DIR / "running.json"
        self.place = app.Place("folder", self.root, inside=True)

    def tearDown(self):
        app.APP_DIR, app.HISTORY, app.RUNNING = self.old
        self.tmp.cleanup()

    def names(self):
        return sorted(p.relative_to(self.root).as_posix() for p in self.root.rglob("*") if p.is_file())


class Kinds(unittest.TestCase):
    def test_by_extension(self):
        for name, kind in {"a.JPG": "img", "clip.mp4": "vid", "song.flac": "aud", "cv.pdf": "doc", "q3.xlsx": "sheet",
                           "deck.key": "slide", "site.zip": "arch", "setup.exe": "inst", "app.dmg": "inst",
                           "main.py": "code", "thing.xyz": "other", "noext": "other", ".hidden": "other"}.items():
            self.assertEqual(app.kind_of(name), kind, name)

    def test_screenshots_by_name(self):
        for name in ["Screenshot 2026-12-01 at 10.00.00.png", "Screen Shot 2021-01-01.png", "Screenshot (12).png",
                     "Screen Recording 2026-11-18 at 14.02.mov"]:
            self.assertEqual(app.kind_of(name), "shot", name)
        self.assertEqual(app.kind_of("screenshots-notes.txt"), "doc")

    def test_names(self):
        self.assertTrue(app.plain_name("a b.txt"))
        for bad in ["", ".", "..", "a/b", "a\\b", "x\0y", 5, None]:
            self.assertFalse(app.plain_name(bad), repr(bad))


class Sorting(Base):
    def test_plan_skips_hidden_and_unfinished(self):
        fill(self.root, {"a.jpg": b"1", ".secret": b"2", "movie.mp4.crdownload": b"3", "desktop.ini": b"4"})
        (self.root / "A folder").mkdir()
        self.assertEqual([x["name"] for x in self.place.plan()], ["a.jpg"])

    def test_duplicates_are_found_by_content(self):
        fill(self.root, {"report.pdf": b"same bytes", "report (1).pdf": b"same bytes", "other.pdf": b"same size!", "report copy.pdf": b"same bytes"})
        plan = {x["name"]: x for x in self.place.plan()}
        self.assertEqual(plan["report.pdf"]["kind"], "doc")               # the one without a copy name is the original
        self.assertEqual(plan["other.pdf"]["kind"], "doc")                # same size, different contents
        for copy in ("report (1).pdf", "report copy.pdf"):
            self.assertEqual(plan[copy]["kind"], "dup")
            self.assertEqual(plan[copy]["copyOf"], "report.pdf")
            self.assertEqual(plan[copy]["was"], "doc")

    def test_move_then_undo(self):
        fill(self.root, {"a.jpg": b"1", "b.mp4": b"22", "c.pdf": b"333", "d.zip": b"4444", "e.xyz": b"55555", "Screenshot 1.png": b"6"})
        before = self.names()
        res = self.place.move([x["name"] for x in self.place.plan()])
        self.assertEqual(res, {"moved": 6, "skipped": []})
        self.assertEqual(self.names(), ["Archives/d.zip", "Documents/c.pdf", "Other/e.xyz", "Photos/a.jpg", "Screenshots/Screenshot 1.png", "Videos/b.mp4"])
        self.assertEqual(self.place.describe()["lastMove"]["count"], 6)
        res = self.place.undo()
        self.assertEqual(res, {"restored": 6, "skipped": []})
        self.assertEqual(self.names(), before)
        self.assertEqual([p.name for p in self.root.iterdir() if p.is_dir()], [])      # the folders it made are gone again
        self.assertEqual(self.place.undo()["restored"], 0)

    def test_nothing_is_overwritten(self):
        fill(self.root, {"a.jpg": b"new"})
        (self.root / "Photos").mkdir()
        (self.root / "Photos" / "a.jpg").write_bytes(b"old")
        self.place.move(["a.jpg"])
        self.assertEqual((self.root / "Photos" / "a.jpg").read_bytes(), b"old")
        self.assertEqual((self.root / "Photos" / "a (2).jpg").read_bytes(), b"new")
        self.place.undo()
        self.assertEqual((self.root / "a.jpg").read_bytes(), b"new")
        self.assertTrue((self.root / "Photos" / "a.jpg").exists())                     # a folder that was there stays

    def test_only_planned_files_move(self):
        fill(self.root, {"a.jpg": b"1"})
        res = self.place.move(["a.jpg", "ghost.jpg"])
        self.assertEqual(res["moved"], 1)
        self.assertEqual(res["skipped"][0]["name"], "ghost.jpg")

    def test_desktop_keeps_unknown_files(self):
        desk = app.Place("desktop", self.root, inside=True, keep_unknown=True)
        fill(self.root, {"a.jpg": b"1", "Docs.webloc": b"2", "what.xyz": b"3"})
        self.assertEqual([x["name"] for x in desk.plan()], ["a.jpg"])
        self.assertEqual(desk.describe()["staying"], 2)


class Space(Base):
    def age(self, name, days):
        t = __import__("time").time() - days * 86400
        os.utime(self.root / name, (t, t))

    def setUp(self):
        super().setUp()
        fill(self.root, {"big.mp4": b"v" * 5000, "report.pdf": b"same bytes", "report (1).pdf": b"same bytes",
                         "old-setup.exe": b"i" * 300, "new-setup.exe": b"j" * 200,
                         "Screenshot old.png": b"s" * 100, "Screenshot new.png": b"t" * 90})
        self.age("old-setup.exe", 45)
        self.age("Screenshot old.png", 120)
        self.gone = []
        self.real = app.send_to_bin
        app.send_to_bin = self.fake_bin

    def fake_bin(self, paths):
        for p in paths:
            self.gone.append(p.name)
            p.unlink()
        return {}

    def tearDown(self):
        app.send_to_bin = self.real
        super().tearDown()

    def test_report(self):
        rep = self.place.space()
        self.assertEqual(rep["count"], 7)
        self.assertEqual(rep["biggest"][0]["name"], "big.mp4")
        groups = {g["id"]: [f["name"] for f in g["files"]] for g in rep["groups"]}
        self.assertEqual(groups, {"dup": ["report (1).pdf"], "inst": ["old-setup.exe"], "shot": ["Screenshot old.png"]})
        self.assertEqual(rep["groups"][1]["size"], 300)

    def test_only_clutter_can_go_to_the_bin(self):
        res = self.place.bin("inst", ["old-setup.exe", "new-setup.exe", "big.mp4"])
        self.assertEqual((res["binned"], res["freed"]), (1, 300))
        self.assertEqual(self.gone, ["old-setup.exe"])
        self.assertEqual(sorted(s["name"] for s in res["skipped"]), ["big.mp4", "new-setup.exe"])
        self.assertTrue((self.root / "big.mp4").exists() and (self.root / "new-setup.exe").exists())
        self.assertEqual(self.place.bin("dup", ["report.pdf"])["binned"], 0)          # the original is never clutter
        self.assertEqual(self.place.bin("nonsense", ["big.mp4"])["binned"], 0)


@unittest.skipUnless(os.environ.get("CI"), "sends a real file to this computer's bin; runs on the build machines only")
class RealBin(unittest.TestCase):
    def test_a_file_really_goes_to_the_bin(self):
        app.FINDER_TIMEOUT = 8
        with tempfile.TemporaryDirectory(dir=str(Path.home())) as d:
            f = Path(d) / "sortmyfiles-bin-test.txt"
            f.write_bytes(b"bye")
            self.assertEqual(app.send_to_bin([f]), {})
            self.assertFalse(f.exists())


class Server(Base):
    def setUp(self):
        super().setUp()
        fill(self.root, {"a.jpg": b"1", "b.pdf": b"22"})
        self.httpd = app.make_server({"folder": self.place}, 0)
        self.url = "http://127.0.0.1:%d" % self.httpd.server_address[1]
        threading.Thread(target=self.httpd.serve_forever, daemon=True).start()

    def tearDown(self):
        self.httpd.shutdown()
        self.httpd.server_close()
        super().tearDown()

    def call(self, path, body=None, token=True):
        req = Request(self.url + path, data=json.dumps(body).encode() if body is not None else None,
                      headers={"X-SMF-Token": app.Handler.token if token else "wrong", "Content-Type": "application/json"})
        with urlopen(req, timeout=5) as r:
            return json.loads(r.read())

    def test_page_and_token(self):
        with urlopen(self.url + "/", timeout=5) as r:
            html = r.read().decode()
        self.assertIn(app.Handler.token, html)
        with self.assertRaises(HTTPError) as e:
            self.call("/api/scan?place=folder", token=False)
        self.assertEqual(e.exception.code, 403)

    def test_scan_move_undo_over_http(self):
        scan = self.call("/api/scan?place=folder")
        self.assertEqual([x["name"] for x in scan["files"]], ["a.jpg", "b.pdf"])
        self.assertEqual(self.call("/api/move", {"place": "folder", "names": ["a.jpg", "b.pdf"]})["moved"], 2)
        self.assertEqual(self.names(), ["Documents/b.pdf", "Photos/a.jpg"])
        self.assertEqual(self.call("/api/undo", {"place": "folder"})["restored"], 2)
        self.assertEqual(self.names(), ["a.jpg", "b.pdf"])

    def test_bad_names_are_refused(self):
        with self.assertRaises(HTTPError) as e:
            self.call("/api/move", {"place": "folder", "names": ["../a.jpg"]})
        self.assertEqual(e.exception.code, 400)
        with self.assertRaises(HTTPError) as e:
            self.call("/api/preview?place=folder&name=..%2Fx")
        self.assertEqual(e.exception.code, 404)


if __name__ == "__main__":
    unittest.main()
