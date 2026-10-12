"""Durian's files for the Fruit Basket site (projects.ethanaldrich.net/site/fruit-basket/durian/).

usage: python scripts/site-data.py [--out target/site/durian] [--no-build] [--compat-only]
       python scripts/site-data.py --self-test

Writes, like Fig's and Pear's:
- durian-win-x64-nightly.zip         the player built from HEAD with `--profile dist`, packaged
                                     as release.yml packages Windows (durian-<commit>-windows-x64/)
- durian-win-x64-nightly.zip.sha256  `sha256sum --text` format
- NIGHTLY                            build (commit), date (UTC), platform, asset
- compat.txt                         title<TAB>serial<TAB>status<TAB>notes for the launcher

It never touches the site repo or deploys: copy the files into site/fruit-basket/durian/ (or
hand the zip to the site's publish-build.sh), then build, sign and deploy there.

compat.txt. Each row in STATUS below is one cart, keyed by its set name. A Neo Geo cart has no
product code the launcher could read, so the **serial column holds the set name** ("mslug"):
the game's identity everywhere else (game_id in CORE-ABI v1.4, the save file's name). The title
is the launcher's display_title of the set database's title (its parentheses dropped, " - "
joined with ": "). The status words are the launcher's: playable, in-game, menus, boots, nothing.
Nothing here is playable: no game has been finished on Durian. Every note is a reviewed
checkpoint (tests/golden.toml), reached on both the MVS (from a coin) and the AES (from START).
"""
import argparse, datetime, hashlib, os, subprocess, sys, zipfile

root = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
RANK = {"nothing": 0, "boots": 1, "menus": 2, "in-game": 3, "playable": 4}
PACKAGE_FILES = ["README.md", "LICENSE", "QUICKSTART.md", "CHANGELOG.md"]
SETDB = os.path.join(root, "durian-core", "src", "cart", "setdb.txt")

# set name -> (status, note): the furthest reviewed checkpoint
STATUS = {
    "mslug": ("in-game", "Mission 1; the memory card loads at the start"),
    "kof96": ("in-game", "team and order select, then the first fight"),
    "blazstar": ("in-game", "stage 1; saves to the memory card at the game over and loads it on the next boot"),
    "samsho2": ("in-game", "the first fight"),
    "pbobblen": ("in-game", "round 1, then the continue screen"),
    "tophuntr": ("in-game", "the first stage"),
}


def display_title(name):
    """The launcher's display_title (fruitBasketLauncer/src/library.rs), on a title."""
    out, depth = [], 0
    for c in name:
        if c in "([":
            depth += 1
        elif c in ")]":
            depth = max(depth - 1, 0)
        elif depth == 0:
            out.append(c)
    parts = []
    for p in "".join(out).split(" - "):
        p = " ".join(p.split())
        head, sep, art = p.rpartition(", ")
        parts.append(f"{art} {head}" if sep and art in ("The", "A", "An") else p)
    return ": ".join(p for p in parts if p)


def set_titles(path=SETDB):
    """set name -> the database's title."""
    titles = {}
    with open(path, encoding="utf-8") as f:
        for line in f:
            if line.startswith("set "):
                fields = line.rstrip("\n").split(" ", 5)
                titles[fields[1]] = fields[5]
    return titles


def compat_rows(status=STATUS, titles=None):
    titles = set_titles() if titles is None else titles
    unknown = [s for s in status if s not in titles]
    if unknown:
        sys.exit(f"not in the set database: {', '.join(unknown)}")
    bad = [s for s, (st, _) in status.items() if st not in RANK]
    if bad:
        sys.exit(f"unknown status for {', '.join(bad)}")
    rows = [(display_title(titles[s]), s, st, note) for s, (st, note) in status.items()]
    return sorted(rows, key=lambda r: (-RANK[r[2]], r[0].lower()))


def self_test():
    """The title rules, the ordering, and that an unknown set or status is an error."""
    assert display_title("Metal Slug - Super Vehicle-001") == "Metal Slug: Super Vehicle-001"
    assert display_title("The King of Fighters '96 (NGM-214)") == "The King of Fighters '96"
    assert display_title("Puzzle Bobble / Bust-A-Move (Neo-Geo, NGM-083)") == "Puzzle Bobble / Bust-A-Move"
    titles = {"a": "Zed (NGM-1)", "b": "Alpha - Beta"}
    got = compat_rows({"a": ("in-game", "x"), "b": ("menus", "y")}, titles)
    assert got == [("Zed", "a", "in-game", "x"), ("Alpha: Beta", "b", "menus", "y")], got
    for status in ({"zz": ("in-game", "x")}, {"a": ("great", "x")}):
        try:
            compat_rows(status, titles)
        except SystemExit:
            pass
        else:
            raise AssertionError(f"{status} must be an error")
    rows = compat_rows()  # every real row resolves
    assert {r[1] for r in rows} == set(STATUS)
    print("site-data self-test: ok")


def git(*args):
    return subprocess.run(["git", *args], cwd=root, check=True, capture_output=True, text=True).stdout.strip()


def build_zip(out, commit, build):
    if build:
        subprocess.run(["cargo", "build", "--profile", "dist", "-p", "durian-frontend"], cwd=root, check=True)
    exe = os.path.join(root, "target", "dist", "durian.exe")
    if not os.path.exists(exe):
        sys.exit(f"no {exe}: run without --no-build")
    pkg = f"durian-{commit}-windows-x64"
    asset = os.path.join(out, "durian-win-x64-nightly.zip")
    with zipfile.ZipFile(asset, "w", zipfile.ZIP_DEFLATED) as z:
        for f in PACKAGE_FILES:
            z.write(os.path.join(root, f), f"{pkg}/{f}")
        z.write(exe, f"{pkg}/durian.exe")
    digest = hashlib.sha256(open(asset, "rb").read()).hexdigest()
    name = os.path.basename(asset)
    with open(asset + ".sha256", "w", newline="\n") as f:
        f.write(f"{digest}  {name}\n")
    date = datetime.datetime.now(datetime.timezone.utc).strftime("%Y-%m-%d")
    with open(os.path.join(out, "NIGHTLY"), "w", newline="\n") as f:
        f.write(f"build\t{commit}\ndate\t{date}\nplatform\twindows-x64\nasset\t{name}\n")
    return name, digest


def main():
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("--out", default=os.path.join(root, "target", "site", "durian"))
    ap.add_argument("--no-build", action="store_true", help="package the existing target/dist/durian.exe")
    ap.add_argument("--compat-only", action="store_true", help="write compat.txt only")
    ap.add_argument("--self-test", action="store_true", help="check the compat.txt rules, write nothing")
    a = ap.parse_args()
    if a.self_test:
        return self_test()
    os.makedirs(a.out, exist_ok=True)
    rows = compat_rows()
    with open(os.path.join(a.out, "compat.txt"), "w", encoding="utf-8", newline="\n") as f:
        f.write("title\tserial\tstatus\tnotes\n")
        for title, code, status, note in rows:
            f.write(f"{title}\t{code}\t{status}\t{note}\n")
    counts = {s: sum(r[2] == s for r in rows) for s in RANK}
    print(f"compat.txt: {len(rows)} titles " + ", ".join(f"{s} {n}" for s, n in counts.items() if n))
    if a.compat_only:
        return
    if git("status", "--porcelain", "--untracked-files=no"):
        print("warning: the working tree has changes; the nightly is not exactly HEAD", file=sys.stderr)
    commit = git("rev-parse", "--short=7", "HEAD")
    name, digest = build_zip(a.out, commit, not a.no_build)
    print(f"{name}: build {commit}, sha256 {digest}")
    print(f"written to {a.out}")


if __name__ == "__main__":
    main()
