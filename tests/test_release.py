"""Release guards run offline. Neither signing nor repository writes are needed."""

import hashlib
import importlib.util
import shutil
from pathlib import Path

import pytest

ROOT = Path(__file__).resolve().parents[1]
spec = importlib.util.spec_from_file_location("release", ROOT / "app/scripts/release.py")
release = importlib.util.module_from_spec(spec)
spec.loader.exec_module(release)


@pytest.fixture
def checkout(tmp_path):
    root = tmp_path / "tingo"
    for name in release.FIELDS:
        (root / name).parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(ROOT / name, root / name)
    return root


def test_bump_only_tingo_versions(checkout):
    old = release.sync_version(checkout)
    new = f"{int(old.split('.')[0]) + 1}.0.0"
    lock = checkout / "app/engine/Cargo.lock"
    unrelated = f'\n[[package]]\nname = "unrelated"\nversion = "{old}"\n'
    lock.write_text(lock.read_text() + unrelated)
    assert release.sync_version(checkout, new) == old
    assert release.sync_version(checkout) == new
    assert lock.read_text().endswith(unrelated)
    assert len(release.FIELDS) == 9
    for name in release.FIELDS:
        assert (checkout / name).read_bytes() != (ROOT / name).read_bytes()
    for invalid in (new, old, "01.2.3", "0.7.0-rc1", "v1.2.3", "1.2.3\n"):
        with pytest.raises(SystemExit):
            release.sync_version(checkout, invalid)


def test_version_drift_stops_before_writing(checkout):
    (checkout / "uv.lock").write_text('name = "tingo"\nversion = "0.0.0"\n')
    with pytest.raises(SystemExit, match="uv.lock"):
        release.sync_version(checkout, "999.0.0")
    assert (checkout / "app/package.json").read_bytes() == (ROOT / "app/package.json").read_bytes()


def test_ci_requires_exact_green_main_commit(monkeypatch):
    ci = {"id": 42, "head_sha": "abc", "conclusion": "success", "status": "completed", "html_url": "test"}
    jobs = [{"name": name, "conclusion": "success"} for name in ["app", "test", "windows"]]

    def api(path):
        if path.startswith("actions/workflows/ci.yml/runs?"):
            assert "head_sha=abc&event=push&branch=main" in path
            return {"workflow_runs": [ci]}
        assert path.startswith("actions/runs/42/jobs")
        return {"jobs": jobs}

    monkeypatch.setattr(release, "api", api)
    assert release.green_run("abc") == 42
    for key, wrong in [("status", "in_progress"), ("conclusion", "failure"), ("head_sha", "other")]:
        with monkeypatch.context() as m:
            m.setitem(ci, key, wrong)
            with pytest.raises(SystemExit):
                release.green_run("abc")
    jobs[-1]["conclusion"] = "skipped"
    with pytest.raises(SystemExit, match="windows"):
        release.green_run("abc")


def test_missing_installer_stops_before_signing(checkout, monkeypatch):
    calls = []
    monkeypatch.setattr(release, "run", lambda *args, **kwargs: calls.append(args))
    with pytest.raises(SystemExit, match="Missing Windows"):
        release.build_assets(checkout, "1.2.3", 42, None)
    assert len(calls) == 1 and calls[0][:4] == ("gh", "run", "download", "42")


def test_draft_only_on_unchanged_main_and_verify_assets(checkout, monkeypatch):
    notes = checkout.parent / "notes.md"
    notes.write_text("Release notes")
    tag = "v" + release.sync_version(checkout)
    uploaded = {"name": "file", "digest": "sha256:" + hashlib.sha256(b"data").hexdigest()}
    remote = {"sha": "other"}
    calls = []

    def api(path):
        if path == "commits/main":
            return remote
        assert path.startswith("releases?")
        return [{"tag_name": tag, "target_commitish": "abc", "draft": True, "assets": [uploaded]}]

    def build(root, version, run_id, notes):
        asset = root / "file"
        asset.write_bytes(b"data")
        return [asset]

    monkeypatch.setattr(release, "api", api)
    monkeypatch.setattr(release, "ensure_available", lambda *args: None)
    monkeypatch.setattr(release, "output", lambda *args, **kwargs: "abc")
    monkeypatch.setattr(release, "green_run", lambda sha: 42)
    monkeypatch.setattr(release, "build_assets", build)
    monkeypatch.setattr(release, "run", lambda *args, **kwargs: calls.append(args))
    with pytest.raises(SystemExit, match="changed"):
        release.draft(checkout, notes)
    assert not calls
    remote["sha"] = "abc"
    release.draft(checkout, notes)
    (cmd,) = calls
    assert cmd[:4] == ("gh", "release", "create", tag)
    assert "--draft" in cmd and cmd[cmd.index("--target") + 1] == "abc"
    uploaded["digest"] = "corrupt"
    with pytest.raises(SystemExit, match="verification failed"):
        release.draft(checkout, notes)
