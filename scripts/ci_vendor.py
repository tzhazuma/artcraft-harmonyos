#!/usr/bin/env python3
"""CI-time vendoring for the ArtCraft OpenHarmony batch-3a apps.

Runs ON THE GITHUB ACTIONS RUNNER: downloads the pinned upstream release tarball (and any
craft-libs git workspace the upstream Cargo.toml pulls crates from), extracts it under the
runner temp dir and calls scripts/vendor_crates.py to copy the selected pure-Rust core crates
(plus their path-dependency closure) into rust/<app>/vendor/ with rewritten manifests.
"""
import argparse
import os
import subprocess
import sys
import tarfile
import urllib.request
from pathlib import Path

CRAFT_LIBS = "https://github.com/storytold/craft-libs"

APPS = {
    "solidcraft": {
        "owner": "tangency-labs",
        "repo": "solidcraft",
        "tag": "v0.71.0",
        "crates": "color,display-units",
        "extra": [],
    },
    "filmcraft": {
        "owner": "storytold",
        "repo": "filmcraft",
        "tag": "v0.21.1",
        "crates": "color,geom",
        "extra": [],
    },
    "effectcraft": {
        "owner": "storytold",
        "repo": "effectcraft",
        "tag": "v0.27.0",
        "crates": "color,geom",
        "extra": [(CRAFT_LIBS, "a754ce614e68eaa6f767c8ede383085666f89264")],
    },
    "designcraft": {
        "owner": "storytold",
        "repo": "designcraft",
        "tag": "v0.23.0",
        "crates": "color,geom",
        "extra": [(CRAFT_LIBS, "4b2db88329881496f2c1311ec43f22f86d582008")],
    },
    "anicraft": {
        "owner": "storytold",
        "repo": "anicraft",
        "tag": "v0.3.0",
        "commit": "e2e8a68d6791d088553fb295d6820f2eb72015b7",
        "crates": "gpu,geom,doc,actions,audio",
        "extra": [
            (CRAFT_LIBS, "de97c35f2b2af01c62371647e57a6affeab456fd"),
            (CRAFT_LIBS, "f0f4758c01581d79577b9bf5046c06f4e77b1f18"),
            (CRAFT_LIBS, "e2bf53f2bdba4828e21097774a568ed9c74b0004"),
            (CRAFT_LIBS, "83cb1133dd2bdd0d655ba2300f88863f0f53db0b"),
            (CRAFT_LIBS, "d20a82481b1f7b1d32c818b19c620338af9755d3"),
        ],
    },
    "texturecraft": {
        "owner": "storytold",
        "repo": "texturecraft",
        "tag": "v0.7.4",
        "commit": "a9bcffc905db6ae3d9c421474ac21b5c3d692227",
        "crates": "texel,core",
        "extra": [],
    },
    "materialcraft": {
        "owner": "storytold",
        "repo": "materialcraft",
        "tag": "v0.5.0",
        "commit": "c913d46dd0d04061be13b885212dc366e6a89123",
        "crates": "core,nodes",
        "extra": [
            (CRAFT_LIBS, "b8c299587211efa43d6dc7891924670b997d75ed"),
        ],
    },
}


def fetch_tarball(url, dest_tar, dest_dir):
    if dest_dir.exists() and any(dest_dir.iterdir()):
        print(f"[ci_vendor] using existing checkout {dest_dir}", flush=True)
        return
    dest_dir.mkdir(parents=True, exist_ok=True)
    if not dest_tar.exists():
        print(f"[ci_vendor] downloading {url}", flush=True)
        last = None
        for attempt in range(4):
            try:
                req = urllib.request.Request(url, headers={"User-Agent": "artcraft-ci-vendor"})
                with urllib.request.urlopen(req, timeout=300) as r, open(dest_tar, "wb") as f:
                    while True:
                        chunk = r.read(1 << 20)
                        if not chunk:
                            break
                        f.write(chunk)
                last = None
                break
            except Exception as e:  # noqa: BLE001
                last = e
                print(f"[ci_vendor] attempt {attempt + 1} failed: {e}", flush=True)
        if last is not None:
            raise SystemExit(f"download failed: {url}: {last}")
    print(f"[ci_vendor] extracting {dest_tar.name} ({dest_tar.stat().st_size} bytes)", flush=True)
    with tarfile.open(dest_tar, "r:gz") as tf:
        members = tf.getmembers()
        root = members[0].name.split("/")[0]
        for m in members:
            parts = m.name.split("/", 1)
            if len(parts) < 2 or not parts[1]:
                continue
            m.name = parts[1]
            tf.extract(m, dest_dir, filter="data")
        print(f"[ci_vendor] tarball root {root} -> {dest_dir}", flush=True)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--app", required=True, choices=sorted(APPS))
    ap.add_argument("--out", required=True, help="vendor output dir (e.g. rust/<app>/vendor)")
    ap.add_argument("--work", default=os.environ.get("RUNNER_TEMP", "/tmp") + "/ac3a-upstream")
    ap.add_argument("--skip-build-probe", action="store_true")
    a = ap.parse_args()

    cfg = APPS[a.app]
    work = Path(a.work)
    work.mkdir(parents=True, exist_ok=True)
    up = work / a.app
    if cfg.get("commit"):
        tarball_url = f"https://codeload.github.com/{cfg['owner']}/{cfg['repo']}/tar.gz/{cfg['commit']}"
        tar_name = f"{a.app}-{cfg['commit'][:12]}.tar.gz"
    else:
        tarball_url = f"https://codeload.github.com/{cfg['owner']}/{cfg['repo']}/tar.gz/refs/tags/{cfg['tag']}"
        tar_name = f"{a.app}-{cfg['tag']}.tar.gz"
    fetch_tarball(tarball_url, work / tar_name, up)

    cmd = [
        sys.executable,
        str(Path(__file__).resolve().parent / "vendor_crates.py"),
        "--upstream", str(up),
        "--crates", cfg["crates"],
        "--out", a.out,
    ]
    for url, rev in cfg["extra"]:
        name = url.rstrip("/").split("/")[-1]
        co = work / f"{name}@{rev[:10]}"
        fetch_tarball(f"https://codeload.github.com/{url.split('github.com/')[-1]}/tar.gz/{rev}", work / f"{name}-{rev[:10]}.tar.gz", co)
        cmd += ["--extra-workspace", f"{url}@{rev}={co}"]

    print("[ci_vendor] running:", " ".join(cmd), flush=True)
    rc = subprocess.call(cmd)
    if rc != 0:
        raise SystemExit(f"vendor_crates.py failed with rc={rc}")

    # Write a small provenance stamp next to the vendor dir
    stamp = Path(a.out).parent / "vendor-source.txt"
    stamp.write_text(
        f"app={a.app}\nupstream=https://github.com/{cfg['owner']}/{cfg['repo']}\ntag={cfg['tag']}\ncommit={cfg.get('commit', '')}\ncrates={cfg['crates']}\n"
        + "".join(f"extra={u}@{r}\n" for u, r in cfg["extra"])
    )
    print(f"[ci_vendor] {a.app}: vendored into {a.out}", flush=True)


if __name__ == "__main__":
    main()
