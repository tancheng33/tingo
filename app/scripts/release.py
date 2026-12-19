#!/usr/bin/env python3
"""Prepare a version PR, then build a draft from green main. Never publish."""

import argparse
import hashlib
import json
import os
import re
import subprocess
import sys
import tempfile
from pathlib import Path

REPO = "tancheng33/tingo"
ROOT = Path(__file__).resolve().parents[2]
SEMVER = r"(?:0|[1-9][0-9]*)\.(?:0|[1-9][0-9]*)\.(?:0|[1-9][0-9]*)"
JSON_VERSION = r'^  "version": "([^"]+)",$'
PACKAGE = r'^name = "tingo"\nversion = "([^"]+)"$'
ENGINE = r'^name = "tingo-engine"\nversion = "([^"]+)"$'
FIELDS = {
    "app/src-tauri/tauri.conf.json": [JSON_VERSION],
    "app/package.json": [JSON_VERSION],
    "app/engine/Cargo.toml": [ENGINE],
    "app/engine/Cargo.lock": [ENGINE],
    "app/src-tauri/Cargo.toml": [PACKAGE, r'^tingo-engine = \{ version = "([^"]+)"'],
    "app/src-tauri/Cargo.lock": [PACKAGE, ENGINE],
    "pyproject.toml": [PACKAGE],
    "uv.lock": [PACKAGE],
    "src/tingo/__init__.py": [r'^__version__ = "([^"]+)"$'],
}


def version_key(version):
    if not re.fullmatch(SEMVER, version):
        raise SystemExit(f"Expected a stable version such as 0.7.0, got {version!r}")
    return tuple(map(int, version.split(".")))


def sync_version(root, new=None):
    """Check every field before writing. Never replace matching dependency versions globally."""
    current = json.loads((root / "app/package.json").read_text(encoding="utf-8"))["version"]
    if new is not None and version_key(new) <= version_key(current):
        raise SystemExit(f"Version must increase from {current}")
    version_key(current)
    changes = {}
    for filename, patterns in FIELDS.items():
        path = root / filename
        text = path.read_text(encoding="utf-8")
        for pattern in patterns:
            matches = list(re.finditer(pattern, text, re.MULTILINE))
            if len(matches) != 1 or matches[0][1] != current:
                raise SystemExit(f"Expected exactly one matching {current} field in {filename}: {pattern}")
            a, b = matches[0].span(1)
            text = text[:a] + (new or current) + text[b:]
        changes[path] = text
    if new is not None:
        for path, text in changes.items():
            path.write_text(text, encoding="utf-8")
    return current


def run(*args, cwd=None, env=None, capture=False):
    return subprocess.run(
        args, cwd=cwd, env=env, check=True, text=True, stdout=subprocess.PIPE if capture else None
    ).stdout


def output(*args, cwd=None, env=None):
    return run(*args, cwd=cwd, env=env, capture=True).strip()


def api(path, *args):
    return json.loads(output("gh", "api", f"repos/{REPO}/{path}", *args))


def ensure_available(root, version):
    tag = f"v{version}"
    if output("git", "ls-remote", "--tags", "origin", f"refs/tags/{tag}", cwd=root):
        raise SystemExit(f"Tag {tag} already exists")
    if (
        tag
        in output("gh", "api", "--paginate", f"repos/{REPO}/releases?per_page=100", "--jq", ".[].tag_name").splitlines()
    ):
        raise SystemExit(f"Release {tag} already exists. Inspect existing drafts before retrying.")
    latest = api("releases/latest")["tag_name"]
    if version_key(version) <= version_key(latest.removeprefix("v")):
        raise SystemExit(f"Version must be newer than {latest}")


def prepare(root, version):
    previous = sync_version(root, version)
    tag = f"v{version}"
    ensure_available(root, version)
    branch = f"codex/release-{tag}"
    run("git", "switch", "-c", branch, cwd=root)
    run("git", "add", "--", *FIELDS, cwd=root)
    run("git", "diff", "--cached", "--check", cwd=root)
    run("git", "commit", "-m", f"release: {tag}", cwd=root)
    milestones = output("gh", "api", "--paginate", f"repos/{REPO}/milestones?per_page=100", "--jq", ".[].title")
    if tag not in milestones.splitlines():
        api("milestones", "-f", f"title={tag}")
    run("git", "push", "origin", branch, cwd=root)
    run(
        "gh",
        "pr",
        "create",
        "--repo",
        REPO,
        "--head",
        branch,
        "--base",
        "main",
        "--title",
        f"release: {tag}",
        "--label",
        "release",
        "--milestone",
        tag,
        "--body",
        f"Sync all nine version files from {previous} to {version}. After merge and green main CI, "
        "run `python3 app/scripts/release.py draft` on the signing Mac. Publication is manual.",
        cwd=root,
    )


def green_run(sha):
    data = api(f"actions/workflows/ci.yml/runs?head_sha={sha}&event=push&branch=main&per_page=1")
    runs = data["workflow_runs"]
    if not runs:
        raise SystemExit(f"No main push CI for {sha}")
    ci = runs[0]
    if ci["head_sha"] != sha or ci["conclusion"] != "success" or ci["status"] != "completed":
        raise SystemExit(f"Wait for successful main CI: {ci['html_url']}")
    jobs = api(f"actions/runs/{ci['id']}/jobs?per_page=100")["jobs"]
    passed = {job["name"] for job in jobs if job["conclusion"] == "success"}
    if missing := {"test", "app", "windows"} - passed:
        raise SystemExit(f"Missing successful checks: {sorted(missing)}")
    return ci["id"]


def build_assets(root, version, run_id, notes):
    app = root / "app"
    tauri = app / "src-tauri"
    bundle = tauri / "target/release/bundle"
    dmg = bundle / f"dmg/Tingo_{version}_aarch64.dmg"
    archive = bundle / "macos/Tingo.app.tar.gz"
    manifest = bundle / "macos/latest.json"
    win = root.parent / "windows"
    installer = win / f"Tingo_{version}_x64-setup.exe"
    run("gh", "run", "download", str(run_id), "-R", REPO, "-n", "tingo-windows-installer", "-D", win)
    if not installer.is_file():
        raise SystemExit(f"Missing Windows CI artifact {installer.name}")
    run("pnpm", "install", "--frozen-lockfile", cwd=app)
    run("npm", "run", "release:mac", "--", "--ci", cwd=app)
    run("git", "diff", "--exit-code", "HEAD", cwd=root)
    run("bash", "scripts/notarize-macos.sh", dmg, cwd=app)
    run(sys.executable, "scripts/prepare-update.py", "--windows-installer", installer, "--notes", notes, cwd=app)
    env = {
        **os.environ,
        "TINGO_UPDATE_TEST_MANIFEST": str(manifest),
        "TINGO_UPDATE_TEST_INSTALLER": str(installer),
        "TINGO_UPDATE_TEST_ARCHIVE": str(archive),
    }
    for name in [
        "signed_archive_install_and_tamper_rejection",
        "signed_windows_installer_verifies_and_rejects_tampering",
    ]:
        result = output("cargo", "test", "--lib", name, "--", "--ignored", cwd=tauri, env=env)
        if "1 passed;" not in result:
            raise SystemExit(f"Expected one successful updater test: {name}")
    return [
        dmg,
        archive,
        Path(f"{archive}.sig"),
        installer,
        Path(f"{installer}.sig"),
        manifest,
        dmg.parent / "checksums.txt",
    ]


def draft(root, notes):
    version = sync_version(root)
    tag = f"v{version}"
    sha = output("git", "rev-parse", "HEAD", cwd=root)
    ensure_available(root, version)
    run_id = green_run(sha)
    if notes is None:
        body = api("releases/generate-notes", "-f", f"tag_name={tag}", "-f", f"target_commitish={sha}")["body"]
        notes = root.parent / "notes.md"
        notes.write_text(body, encoding="utf-8")
    if not notes.read_text(encoding="utf-8").strip():
        raise SystemExit("Empty release notes")
    assets = build_assets(root, version, run_id, notes)
    digests = {p.name: "sha256:" + hashlib.sha256(p.read_bytes()).hexdigest() for p in assets}
    if api("commits/main")["sha"] != sha or green_run(sha) != run_id:
        raise SystemExit("main or its CI changed during the build. Review and retry.")
    ensure_available(root, version)
    run(
        "gh",
        "release",
        "create",
        tag,
        *assets,
        "-R",
        REPO,
        "--draft",
        "--target",
        sha,
        "--title",
        f"Tingo {tag}",
        "--notes-file",
        notes,
    )
    release = next((r for r in api("releases?per_page=100") if r["tag_name"] == tag), None)
    if not release or not release["draft"] or release["target_commitish"] != sha:
        raise SystemExit("Could not verify the draft target. Inspect the release before publishing.")
    if {a["name"]: a["digest"] for a in release["assets"]} != digests:
        raise SystemExit("Draft asset verification failed. Do not publish.")
    print(f"Verified {len(assets)} files for {sha}. Review the draft and test installation before publishing.")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="command", required=True)
    commands.add_parser("check", help="Check the current checkout without network access")
    prepare_cmd = commands.add_parser("prepare", help="Open a version-only pull request from main")
    prepare_cmd.add_argument("version")
    prepare_cmd.add_argument(
        "--dry-run", action="store_true", help="Validate the changes in a local temporary copy only"
    )
    commands.add_parser("draft", help="Build and upload a draft on the signing Mac").add_argument("--notes", type=Path)
    args = parser.parse_args()
    if args.command == "check":
        print(sync_version(ROOT))
        return
    with tempfile.TemporaryDirectory(prefix="tingo-release-") as tmp:
        root = Path(tmp) / "tingo"
        if args.command == "prepare" and args.dry_run:
            for filename in FIELDS:
                path = root / filename
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_bytes((ROOT / filename).read_bytes())
            old = sync_version(root, args.version)
            print(f"{old} -> {sync_version(root)} ({len(FIELDS)} files, dry run)")
            return
        run("gh", "repo", "clone", REPO, root, "--", "--depth=1", "--branch=main", "--no-tags")
        if args.command == "prepare":
            prepare(root, args.version)
        else:
            draft(root, args.notes.resolve() if args.notes else None)


if __name__ == "__main__":
    main()
