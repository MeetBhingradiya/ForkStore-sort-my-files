"""Builds what a release ships besides the Windows .exe:
   docs/demo/index.html  the live demo (the app page; without the helper it plays with made-up files)
   dist/sortmyfiles.pyz  one file that runs anywhere Python 3.8+ is installed:  python3 sortmyfiles.pyz
"""
import shutil
import zipfile
from pathlib import Path

root = Path(__file__).resolve().parent.parent
(root / "docs" / "demo").mkdir(parents=True, exist_ok=True)
shutil.copyfile(root / "sortmyfiles" / "ui" / "index.html", root / "docs" / "demo" / "index.html")

(root / "dist").mkdir(exist_ok=True)
out = root / "dist" / "sortmyfiles.pyz"
with open(out, "wb") as f:
    f.write(b"#!/usr/bin/env python3\n")
with zipfile.ZipFile(out, "a", zipfile.ZIP_DEFLATED) as z:
    z.writestr("__main__.py", "from sortmyfiles.app import main\n\nmain()\n")
    for name in ("__init__.py", "app.py", "ui/index.html"):
        z.write(root / "sortmyfiles" / name, "sortmyfiles/" + name)
out.chmod(0o755)
print("built", out.relative_to(root), "and docs/demo/index.html")
