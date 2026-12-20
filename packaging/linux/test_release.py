"""Offline tests for the maintainer command. Run from the repository root with unittest."""

import datetime
import hashlib
import json
import subprocess
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

import release

TAG = "v2026.12.20.1"
HEAD = "abc123"
IMAGE = f"MarqueePlayer-{TAG[1:]}-x86_64.AppImage"
SIG = IMAGE + ".asc"


class ReleaseChecks(unittest.TestCase):
    def test_number_uses_both_local_and_remote_tags(self):
        today = datetime.date(2026, 12, 20)
        with patch.object(release, "read", return_value="v2026.12.19.99\nv2026.12.20.2"):
            self.assertEqual(release.next_tag({}, today), "v2026.12.20.3")
            refs = {"refs/tags/v2026.12.20.4": "tag", "refs/tags/v2026.12.20.4^{}": HEAD}
            self.assertEqual(release.next_tag(refs, today), "v2026.12.20.5")
            with self.assertRaisesRegex(release.Stop, "newer release"):
                release.check_latest(TAG, refs)
            for tag in ("v2026.12.21.1", "v2026.12.20.99"):
                with self.assertRaises(release.Stop):
                    release.next_tag([tag], today)

    def test_waits_for_both_tag_workflows_and_rejects_failed_android(self):
        desktop = {"path": release.WORKFLOWS[0], "event": "push", "head_branch": TAG, "head_sha": HEAD,
                   "id": 1, "status": "completed", "conclusion": "success"}
        android = dict(desktop, path=release.WORKFLOWS[1], id=2)
        runs = [desktop, dict(android, event="workflow_dispatch"), dict(android, head_sha="old"),
                dict(android, head_branch="master")]
        failed = dict(android, id=3, conclusion="failure", html_url="android-run")
        responses = [{"workflow_runs": runs}, {"workflow_runs": [desktop, android, failed]}]
        with patch.object(release, "api", side_effect=responses), patch("time.sleep") as wait:
            with self.assertRaisesRegex(release.Stop, "android-run"):
                release.successful_build(TAG, HEAD)
            wait.assert_called_once()

    def test_all_build_digests_are_required(self):
        assets = [{"name": f"MarqueePlayer-{TAG[1:]}-{suffix}", "digest": "sha256:" + "a" * 64}
                  for suffix in release.ASSETS]
        for invalid in (assets[:-1], assets + assets[:1], [*assets[:-1], dict(assets[-1], digest=None)]):
            with (patch.object(release, "api", return_value={"artifacts": invalid}),
                  self.assertRaises(release.Stop)):
                release.build_digests(1, TAG)

    def test_refuses_changed_draft_and_unsigned_public_release(self):
        asset = {"name": IMAGE, "state": "uploaded", "digest": "sha256:" + "a" * 64}
        data = {"tagName": TAG, "databaseId": 1, "isDraft": True, "isPrerelease": False, "assets": [asset]}
        with (patch.object(release, "read", return_value=json.dumps(data)),
              self.assertRaisesRegex(release.Stop, "assets differ")):
            release.release_view(TAG, {IMAGE: "different"}, SIG)
        data["isDraft"] = False
        with (patch.object(release, "read", return_value=json.dumps(data)),
              self.assertRaisesRegex(release.Stop, "unsigned")):
            release.release_view(TAG, {IMAGE: asset["digest"]}, SIG)


class Publication(unittest.TestCase):
    """Keep local files and publication logic real, replace network and hardware calls."""

    def setUp(self):
        self.root = Path(self.enterContext(tempfile.TemporaryDirectory()))
        self.events = []
        self.draft = True
        self.signature = None
        results = {IMAGE: "sha256:" + hashlib.sha256(b"image").hexdigest()}
        self.enterContext(patch.object(release, "DIST", self.root))
        for name, result in (("notify", None), ("verify_ref", None),
                             ("successful_build", 1), ("build_digests", results),
                             ("stage_aur", self.root / "aur")):
            self.enterContext(patch.object(release, name, return_value=result))
        self.enterContext(patch.object(release, "release_view", side_effect=self.view))
        self.enterContext(patch.object(release, "api", side_effect=self.api))
        self.enterContext(patch.object(release, "run", side_effect=self.run_command))
        self.prepare = self.enterContext(patch.object(release, "prepare_package"))

    def view(self, *args):
        return 42, self.draft, self.signature

    def api(self, *args):
        self.assertEqual(args, ("/releases/42", "--method", "PATCH", "-f", f"tag_name={TAG}", "-F", "draft=false"))
        self.assertTrue(self.draft and self.signature)
        self.draft = False
        self.events.append("publish")

    def run_command(self, *args, **kwargs):
        if args[:3] == ("gh", "release", "download"):
            name = args[args.index("--pattern") + 1]
            (args[-1] / name).write_bytes(b"image" if name == IMAGE else b"signature")
        elif args[:2] == ("bash", release.LINUX / "sign-appimage.sh"):
            self.events.append("sign")
            (self.root / SIG).write_bytes(b"signature")
        elif args[:3] == ("gh", "release", "upload"):
            self.events.append("upload")
            self.signature = release.sha256(args[4])
        elif args[:2] == ("git", "push"):
            self.assertFalse(self.draft)
            self.events.append("push")
            if self.events.count("push") == 1:
                raise subprocess.CalledProcessError(1, "git push")
        else:
            self.fail(f"Unexpected command {args}")

    def publish(self):
        with tempfile.TemporaryDirectory(dir=self.root) as work:
            release.publish(Path(work), TAG, HEAD)

    def test_aur_failure_retries_without_signing_or_publishing_twice(self):
        with self.assertRaises(subprocess.CalledProcessError):
            self.publish()
        (self.root / SIG).unlink()  # Resuming only needs the public copy.
        self.publish()
        self.assertEqual(self.events, ["sign", "upload", "publish", "push", "push"])
        self.assertEqual(self.prepare.call_count, 2)

    def test_packaging_failure_keeps_draft_and_local_signature(self):
        self.prepare.side_effect = release.Stop("build failed")
        with self.assertRaisesRegex(release.Stop, "build failed"):
            self.publish()
        self.assertEqual(self.events, ["sign"])
        self.assertTrue((self.root / SIG).exists())

    def test_changed_signature_stops_before_upload(self):
        self.prepare.side_effect = lambda work, tag: (work / SIG).write_bytes(b"changed")
        with self.assertRaisesRegex(release.Stop, "Signature changed"):
            self.publish()
        self.assertEqual(self.events, ["sign"])
