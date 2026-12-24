#!/usr/bin/env python3
"""Vendor selected crates from an upstream Rust workspace checkout into a standalone
directory layout usable by an offline bridge crate.

For every selected crate (plus the transitive closure of its intra-workspace path
dependencies) this copies the crate directory and rewrites its Cargo.toml so that
`workspace = true` inheritance becomes concrete values:

  * [package] keys (version, edition, license, rust-version, repository) -> values
  * intra-workspace path dependencies -> relative `path = "../<dir>"` entries
  * crates.io workspace dependencies -> their version/features
  * [lints], [dev-dependencies] and target dev-dependencies -> dropped
  * git workspace dependencies -> rejected (this port only vendors crates.io deps)
"""
import argparse
import re
import shutil
import sys
import tomllib
from pathlib import Path

HEADER_RE = re.compile(r"^\s*\[([^\]]+)\]\s*(#.*)?$")
KEY_PATH_RE = re.compile(r"^([A-Za-z0-9_-]+)\.([A-Za-z0-9_-]+)\s*=\s*(.+?)\s*$")
DEP_SECTION_RE = re.compile(r"^(build-dependencies|dependencies|target\..+\.(?:build-dependencies|dependencies))$")


def toml_scalar(v):
    if isinstance(v, bool):
        return "true" if v else "false"
    if isinstance(v, (int, float)):
        return repr(v)
    if isinstance(v, str):
        return '"' + v.replace("\\", "\\\\").replace('"', '\\"') + '"'
    if isinstance(v, list):
        return "[" + ", ".join(toml_scalar(x) for x in v) + "]"
    raise TypeError(f"unsupported TOML value {v!r}")


def inline_table(d):
    return "{ " + ", ".join(f"{k} = {toml_scalar(v)}" for k, v in d.items()) + " }"


def parse_value(rhs):
    return tomllib.loads("v = " + rhs)["v"]


def read_toml(path):
    with open(path, "rb") as f:
        return tomllib.load(f)


def resolve_dep(dep_key, spec, ws_deps, vendor_dirs):
    """Resolve a dependency inherited from the workspace manifest."""
    if dep_key not in ws_deps:
        raise SystemExit(f"dependency {dep_key!r} is workspace=true but missing from [workspace.dependencies]")
    base = ws_deps[dep_key]
    if not isinstance(base, dict):
        base = {"version": base}
    base = dict(base)
    spec = dict(spec)
    spec.pop("workspace", None)
    if "features" in base and "features" in spec:
        merged = list(base["features"])
        for f in spec["features"]:
            if f not in merged:
                merged.append(f)
        base["features"] = merged
    base.update({k: v for k, v in spec.items() if k != "features"})
    if "path" in base:
        path = base.pop("path")
        pkg = base.get("package", dep_key)
        if pkg not in vendor_dirs:
            raise SystemExit(f"internal path dependency {pkg} ({path}) was not vendored")
        out = {"path": "../" + vendor_dirs[pkg]}
        out.update(base)
        return out
    if "git" in base:
        raise SystemExit(f"dependency {dep_key!r} is a git dependency ({base['git']}); refusing to vendor")
    if "version" not in base:
        raise SystemExit(f"dependency {dep_key!r} has neither path nor version")
    return base


def rewrite_manifest(src_text, ws_pkg, ws_deps, vendor_dirs, crate_name):
    out = []
    section = None
    drop = False
    for raw in src_text.splitlines():
        line = raw
        m = HEADER_RE.match(line)
        if m:
            section = m.group(1).strip()
            drop = section == "lints" or section.endswith("dev-dependencies") or section == "dev-dependencies"
            if drop:
                continue
            if section.startswith("dependencies.") or section.startswith("build-dependencies.") or re.match(
                r"^target\..+\.(build-)?dependencies\.", section
            ):
                raise SystemExit(f"{crate_name}: dependency sub-tables ({section}) not supported")
            out.append(line)
            continue
        if drop:
            continue
        if section == "package":
            km = KEY_PATH_RE.match(line)
            if km and km.group(2) == "workspace" and km.group(3).strip() == "true":
                key = km.group(1)
                if key not in ws_pkg:
                    raise SystemExit(f"{crate_name}: workspace.package has no {key}")
                out.append(f"{key} = {toml_scalar(ws_pkg[key])}")
                continue
            if "workspace = true" in line or "workspace=true" in line:
                raise SystemExit(f"{crate_name}: unsupported package inheritance line: {line!r}")
            out.append(line)
            continue
        if section and DEP_SECTION_RE.match(section):
            km = KEY_PATH_RE.match(line)
            if km and km.group(2) == "workspace" and km.group(3).strip() == "true":
                key = km.group(1)
                resolved = resolve_dep(key, {}, ws_deps, vendor_dirs)
                out.append(f"{key} = {inline_table(resolved)}")
                continue
            dm = re.match(r"^([A-Za-z0-9_.-]+)\s*=\s*(.+?)\s*$", line)
            if dm:
                key, rhs = dm.group(1), dm.group(2)
                try:
                    val = parse_value(rhs)
                except Exception:
                    out.append(line)
                    continue
                if isinstance(val, dict) and val.get("workspace") is True:
                    resolved = resolve_dep(key, val, ws_deps, vendor_dirs)
                    out.append(f"{key} = {inline_table(resolved)}")
                    continue
                if isinstance(val, dict) and "workspace" in val:
                    raise SystemExit(f"{crate_name}: unsupported workspace dep line: {line!r}")
                out.append(line)
                continue
            out.append(line)
            continue
        out.append(line)
    return "\n".join(out) + "\n"


def crate_dir_for_workspace_path(root, rel):
    p = (root / rel).resolve()
    if not (p / "Cargo.toml").exists():
        raise SystemExit(f"workspace path {rel} has no Cargo.toml")
    return p


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--upstream", required=True, help="upstream repo checkout root")
    ap.add_argument("--crates", required=True, help="comma separated crate directory names under crates/")
    ap.add_argument("--out", required=True, help="vendor output directory")
    ap.add_argument("--exclude", default="", help="comma separated crate dirs to refuse (safety)")
    a = ap.parse_args()

    root = Path(a.upstream).resolve()
    ws = read_toml(root / "Cargo.toml")
    ws_pkg = ws.get("workspace", {}).get("package", {})
    ws_deps = ws.get("workspace", {}).get("dependencies", {})
    excluded = {x for x in a.exclude.split(",") if x}

    # map cargo package name -> crate source dir for every workspace path dependency
    pkg_to_src = {}
    pkg_to_dirname = {}
    for key, spec in ws_deps.items():
        if isinstance(spec, dict) and "path" in spec:
            src = crate_dir_for_workspace_path(root, spec["path"])
            pkg = spec.get("package", key)
            pkg_to_src[pkg] = src
            pkg_to_dirname[pkg] = Path(spec["path"]).name

    wanted = [c.strip() for c in a.crates.split(",") if c.strip()]
    selected = {}
    queue = list(wanted)
    while queue:
        dirname = queue.pop(0)
        if dirname in excluded:
            raise SystemExit(f"refusing excluded crate {dirname}")
        if dirname in selected:
            continue
        src = root / "crates" / dirname
        if not (src / "Cargo.toml").exists():
            raise SystemExit(f"upstream crate dir not found: {src}")
        selected[dirname] = src
        manifest = read_toml(src / "Cargo.toml")
        for dep_key, spec in manifest.get("dependencies", {}).items():
            if isinstance(spec, dict) and spec.get("workspace") is True:
                base = ws_deps[dep_key]
                if isinstance(base, dict) and "path" in base:
                    pkg = base.get("package", dep_key)
                    queue.append(pkg_to_dirname[pkg])

    vendor_dirs = {pkg: dirname for pkg, dirname in pkg_to_dirname.items()}

    out = Path(a.out)
    if out.exists():
        shutil.rmtree(out)
    out.mkdir(parents=True)
    for dirname, src in sorted(selected.items()):
        dst = out / dirname
        shutil.copytree(src, dst, ignore=shutil.ignore_patterns("target", ".git"))
        manifest_path = dst / "Cargo.toml"
        text = rewrite_manifest(manifest_path.read_text(), ws_pkg, ws_deps, vendor_dirs, dirname)
        manifest_path.write_text(text)
        print(f"vendored {dirname} <- {src.relative_to(root)}")
    for pat in ("LICENSE*", "NOTICE*", "ATTRIBUTION*"):
        for f in root.glob(pat):
            if f.is_file():
                shutil.copy2(f, out / f.name)
    print(f"vendored {len(selected)} crate(s) into {out}: {', '.join(sorted(selected))}")


if __name__ == "__main__":
    sys.exit(main())
