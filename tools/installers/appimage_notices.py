#!/usr/bin/env python3
"""Collects the licences of the system libraries inside an AppImage.

    appimage_notices.py APPDIR OUT LIST

An AppImage carries libraries of the Ubuntu it was built on. Their licences ask
for the notice, the licence text and a way to the source (ADR 0036). This looks
up which package every file comes from and fails if one has no package. It
writes a folder OUT for `/usr/share/doc` in the AppImage, and the file LIST.
"""

import collections
import os
import shutil
import subprocess
import sys
from pathlib import Path

LISTS = Path("/var/lib/dpkg/info")
DOC = Path("/usr/share/doc")
TEXTS = Path("/usr/share/common-licenses")
# Ours, or written while packing. Anything else without a package is an error.
OWN = {"dronesail-gcs", "loaders.cache", "immodules.cache", "giomodule.cache", "gschemas.compiled"}
OWN_FOLDERS = ("share/doc/", "share/icons/", "share/applications/")

HEAD = """\
System libraries in the AppImage of DroneSail GCS

The AppImage carries unchanged files of the Ubuntu {release} packages below; only
the path where a library looks for others was adapted. Each package has its own
licence. The notices and the licence texts are in the AppImage, in
usr/share/doc. To unpack it:

    ./DroneSail-GCS_*.AppImage --appimage-extract

The source of each package, in exactly this version, is at the address beside it.

The AppImage starts through a small program of the AppImage project (MIT), which
contains squashfuse (BSD-2-Clause) and libfuse (LGPL-2.1):
https://github.com/AppImage/type2-runtime
The start script comes from linuxdeploy (MIT):
https://github.com/linuxdeploy

"""


def owners():
    """File name -> the packages that have such a file, with its path."""
    found = collections.defaultdict(list)
    for listing in LISTS.glob("*.list"):
        package = listing.stem
        for line in listing.read_text(encoding="utf-8").splitlines():
            found[os.path.basename(line)].append((package, line))
    return found


def shared_end(a, b):
    """How many folders two paths have in common, counted from the end."""
    count = 0
    for x, y in zip(reversed(Path(a).parts), reversed(Path(b).parts)):
        if x != y:
            break
        count += 1
    return count


def best(path, places):
    """The packages whose file fits best: the usual library folder, then the longest common end."""

    def fit(place):
        usual = place.startswith(("/usr/lib/x86_64-linux-gnu/", "/lib/x86_64-linux-gnu/", "/usr/share/"))
        return usual, shared_end(path, place)

    top = max(fit(place) for _, place in places)
    return {package for package, place in places if fit(place) == top}


def main():
    if len(sys.argv) != 4:
        sys.exit(__doc__)
    usr, out, listing = Path(sys.argv[1], "usr"), Path(sys.argv[2]), Path(sys.argv[3])
    known, packages, lost = owners(), set(), []
    for file in sorted(usr.rglob("*")):
        path = file.relative_to(usr).as_posix()
        if file.is_dir() or file.name in OWN or path.startswith(OWN_FOLDERS):
            continue
        if places := known.get(file.name):
            packages |= best(path, places)
        else:
            lost.append(path)
    if lost:
        sys.exit("FAILED: no package has " + ", ".join(lost))
    if not packages:
        sys.exit(f"FAILED: nothing found in {usr}")

    info = subprocess.run(
        ["dpkg-query", "-W", "-f", "${Package}\t${source:Package}\t${source:Version}\n", *sorted(packages)],
        check=True, capture_output=True, text=True,
    ).stdout.split("\n")
    out.mkdir(parents=True)
    sources = collections.defaultdict(set)
    for line in filter(None, info):
        package, source, version = line.split("\t")
        notice = DOC / package / "copyright"
        if not notice.is_file():
            sys.exit(f"FAILED: {package} has no copyright file")
        (out / package).mkdir(exist_ok=True)
        shutil.copyfile(notice, out / package / "copyright")
        sources[source, version].add(package)
    shutil.copytree(TEXTS, out / "common-licenses")

    release = next(
        line.split("=")[1].strip().strip('"')
        for line in Path("/etc/os-release").read_text().splitlines()
        if line.startswith("VERSION_ID=")
    )
    lines = [
        f"{source} {version}\n    {', '.join(sorted(names))}\n    https://launchpad.net/ubuntu/+source/{source}/{version}\n"
        for (source, version), names in sorted(sources.items())
    ]
    text = HEAD.format(release=release) + "\n".join(lines)
    listing.write_text(text, encoding="utf-8")
    (out / "dronesail-gcs").mkdir()
    (out / "dronesail-gcs" / "LIBRARIES.txt").write_text(text, encoding="utf-8")
    print(f"{len(packages)} packages from {len(sources)} sources")


if __name__ == "__main__":
    main()
