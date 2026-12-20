#!/usr/bin/env python3
"""Publish Marquee Player from a clean master checkout on Arch. See docs/releases.md."""

import argparse
import datetime
import fcntl
import hashlib
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
import time
from contextlib import contextmanager
from dataclasses import dataclass
from pathlib import Path

ROOT = Path(__file__).resolve().parent
LINUX = ROOT / "packaging/linux"
DIST = ROOT / "dist"
VERSION_FILE = Path("android/version.properties")
REPO = "OffbeatDX/MarqueePlayer"
PACKAGE = "marqueeplayer-bin"
AUR_URL = f"ssh://aur@aur.archlinux.org/{PACKAGE}.git"
FILES = {"PKGBUILD", ".SRCINFO", "LICENSE"}
TAG = re.compile(r"v(20[0-9]{2})\.([1-9]|1[0-2])\.([1-9]|[12][0-9]|3[01])\.([1-9][0-9]?)")
WORKFLOWS = (".github/workflows/release.yml", ".github/workflows/android.yml")
ASSETS = ("portable.zip", "setup.exe", "macos-arm64.dmg", "android.apk", "x86_64.AppImage")


class Stop(Exception):
    """A condition that needs attention before publishing."""


def require(condition, message):
    if not condition:
        raise Stop(message)


def notify(message):
    print(message, flush=True)
    if shutil.which("notify-send"):
        subprocess.run(["notify-send", "-t", "15000", "Marquee Player release", message], check=False)


def run(*args, cwd=ROOT, capture=False, env=None):
    result = subprocess.run(args, cwd=cwd, env=env, check=True, text=True,
                            stdout=subprocess.PIPE if capture else None)
    if capture:
        return result.stdout.strip()


def read(*args, **kwargs):
    return run(*args, capture=True, **kwargs)


def api(path, *args):
    return json.loads(read("gh", "api", f"repos/{REPO}{path}", *args))


def remote_refs():
    refs = read("git", "ls-remote", "origin", "refs/heads/master", "refs/tags/v*")
    return {ref: sha for sha, ref in (line.split() for line in refs.splitlines())}


def clean_master():
    require(read("git", "branch", "--show-current") == "master", "Switch to master first.")
    require(not read("git", "status", "--porcelain", "--untracked-files=normal"),
            "Commit or set aside outstanding changes first. Only the Android version is committed automatically.")


def version_numbers(tags):
    for tag in tags:
        match = TAG.fullmatch(tag.removeprefix("refs/tags/"))
        if match:
            yield tuple(map(int, match.groups()))


def next_tag(refs, today):
    prefix = f"v{today.year}.{today.month}.{today.day}."
    local = read("git", "tag", "--list", "v*").splitlines()
    versions = list(version_numbers([*refs, *local]))
    day = (today.year, today.month, today.day)
    require(not versions or max(versions)[:3] <= day, "A release tag is ahead of the UTC clock.")
    count = 1 + max((v[3] for v in versions if v[:3] == day), default=0)
    require(count <= 99, "Android supports at most 99 releases per UTC day.")
    return prefix + str(count)


def preflight(check_card):
    tools = ("git", "gh", "gpg", "gpg-connect-agent", "jq", "makepkg", "pacman", "vercmp",
             "bsdtar", "appstreamcli", "desktop-file-validate", "ssh")
    missing = [tool for tool in tools if not shutil.which(tool)]
    require(not missing, "Missing release tools: " + ", ".join(missing))
    for options in ((), ("--push",)):
        urls = read("git", "remote", "get-url", *options, "--all", "origin")
        require(urls.removesuffix(".git") in (f"https://github.com/{REPO}", f"git@github.com:{REPO}"),
                f"Expected origin to point to github.com/{REPO}.")
    require(api("")["permissions"]["push"], f"Sign in to GitHub with write access to {REPO}.")
    deps = (LINUX / "aur" / PACKAGE / ".SRCINFO").read_text()
    run("pacman", "-T", *re.findall(r"^\s*(?:make)?depends = (\S+)", deps, re.MULTILINE))
    if check_card:
        run("bash", LINUX / "sign-appimage.sh", "--check")


@contextmanager
def aur_session():
    # One short-lived SSH connection for both clone and push, including with a FIDO key.
    # Keep the socket in a private directory with a short path (Unix socket path limit).
    with tempfile.TemporaryDirectory(prefix="mp-aur-", dir="/tmp") as tmp:
        socket = Path(tmp) / "ssh"
        ssh = ("ssh -o StrictHostKeyChecking=yes -o PreferredAuthentications=publickey "
               f"-o ControlMaster=auto -o ControlPersist=120 -S {socket}")
        try:
            yield dict(os.environ, GIT_SSH_COMMAND=ssh)
        finally:
            if socket.exists():
                subprocess.run(["ssh", "-S", socket, "-O", "exit", "aur@aur.archlinux.org"], check=False)


def check_aur():
    notify("Checking AUR SSH access. Touch the SSH key when it flashes.")
    try:
        with aur_session() as env:
            read("git", "ls-remote", AUR_URL, "refs/heads/master", env=env)
    except subprocess.CalledProcessError:
        raise Stop("AUR SSH access failed. Check your AUR account, host key and SSH key (docs/releases.md).") from None


def start_release(tag, refs, resume):
    clean_master()
    head = read("git", "rev-parse", "HEAD")
    ref = f"refs/tags/{tag}"
    version = tag[1:]
    if resume:
        check_latest(tag, refs)
        require(read("git", "rev-parse", f"{ref}^{{commit}}") == head, "Resume from the original release commit.")
        require(f"version={version}" in VERSION_FILE.read_text().splitlines(), "Android version differs from the tag.")
    else:
        require(not (DIST / f"MarqueePlayer-{version}-x86_64.AppImage.asc").exists(),
                "A local signature already exists for this version. Review it before starting a new release.")
        require(not read("git", "tag", "--points-at", "HEAD", "--list", "v*"),
                "HEAD is already tagged. Use --resume TAG for an interrupted release.")
        old = VERSION_FILE.read_text()
        updated, count = re.subn(r"^version=.*$", f"version={version}", old, flags=re.MULTILINE)
        require(count == 1, "Expected one version in android/version.properties.")
        if updated != old:
            VERSION_FILE.write_text(updated)
            try:
                run("git", "commit", "--only", "-m", f"Android: version {version}", "--", VERSION_FILE)
            except (subprocess.CalledProcessError, KeyboardInterrupt):
                if read("git", "rev-parse", "HEAD") == head and VERSION_FILE.read_text() == updated:
                    VERSION_FILE.write_text(old)
                raise
            head = read("git", "rev-parse", "HEAD")
        run("git", "tag", "-s", tag, "-m", f"Marquee Player {version}", head)
    run("git", "verify-tag", tag)
    if ref not in refs:
        clean_master()
        run("git", "push", "--atomic", "--no-follow-tags", "origin", f"{head}:refs/heads/master", ref)
    verify_ref(tag, head)
    return head


def check_latest(tag, refs):
    version = tuple(map(int, TAG.fullmatch(tag).groups()))
    require(not any(other > version for other in version_numbers(refs)),
            "A newer release tag exists. Refusing to publish an older version.")


def verify_ref(tag, head):
    clean_master()
    refs = remote_refs()
    ref = f"refs/tags/{tag}"
    require(read("git", "rev-parse", "HEAD") == head == refs.get(ref + "^{}") and
            refs.get(ref) == read("git", "rev-parse", ref), "Release commit or signed tag changed.")
    check_latest(tag, refs)


def successful_build(tag, head):
    # Both workflows also accept manual runs. Only tag pushes for this exact commit count.
    deadline = time.monotonic() + 3 * 3600
    previous = None
    while True:
        runs = api(f"/actions/runs?event=push&head_sha={head}&per_page=100")["workflow_runs"]
        current = {}
        for path in WORKFLOWS:
            matches = [r for r in runs if r["path"] == path and r["event"] == "push"
                       and r["head_branch"] == tag and r["head_sha"] == head]
            if matches:
                current[path] = max(matches, key=lambda r: r["id"])
        status = {name: r["conclusion"] or r["status"] for name, r in current.items()}
        if previous != status:
            print("Waiting on GitHub:", status or "starting workflows…", flush=True)
            previous = status
        for r in current.values():
            if r["status"] == "completed" and r["conclusion"] != "success":
                raise Stop(f"Fix the failed workflow before resuming: {r['html_url']}")
        if len(current) == len(WORKFLOWS) and all(r["status"] == "completed" for r in current.values()):
            return current[WORKFLOWS[0]]["id"]
        require(time.monotonic() < deadline, "Timed out waiting for the release workflows.")
        time.sleep(20)


def build_digests(run_id, tag):
    items = api(f"/actions/runs/{run_id}/artifacts?per_page=100")["artifacts"]
    expected = {}
    for suffix in ASSETS:
        name = f"MarqueePlayer-{tag[1:]}-{suffix}"
        found = [a for a in items if a["name"] == name]
        require(len(found) == 1 and re.fullmatch("sha256:[0-9a-f]{64}", found[0]["digest"] or ""),
                f"Expected one build artifact with a digest for {name}.")
        expected[name] = found[0]["digest"]
    return expected


def release_view(tag, expected, signature, release_id=None):
    data = json.loads(read("gh", "release", "view", tag, "--repo", REPO,
                           "--json", "databaseId,isDraft,isPrerelease,tagName,assets"))
    require(data["tagName"] == tag and not data["isPrerelease"], "Unexpected release tag or prerelease.")
    require(release_id is None or release_id == data["databaseId"], "GitHub release was replaced.")
    assets = {a["name"]: a["digest"] for a in data["assets"] if a["state"] == "uploaded"}
    require(len(assets) == len(data["assets"]), "Duplicate or incomplete uploads.")
    if signature in assets:
        require(re.fullmatch("sha256:[0-9a-f]{64}", assets[signature] or ""), "Missing signature digest.")
    sig_hash = assets.pop(signature, None)
    require(assets == expected, "The release assets differ from the successful build. Inspect the draft.")
    require(data["isDraft"] or sig_hash, "The published release is unsigned. Leaving it unchanged.")
    return data["databaseId"], data["isDraft"], sig_hash


def sha256(file):
    with file.open("rb") as stream:
        return "sha256:" + hashlib.file_digest(stream, "sha256").hexdigest()


def prepare_package(work, tag):
    run("bash", LINUX / "aur/prepare.sh", "--bin-only", work, tag)
    recipes = work / "recipes"
    recipe = recipes / PACKAGE
    build = work / "build"
    build.mkdir()
    env = dict(os.environ, SRCDEST=str(work), PKGDEST=str(work), BUILDDIR=str(build))
    run("makepkg", "--cleanbuild", "--check", "--nosign", "--noconfirm", cwd=recipe, env=env)
    run("bash", LINUX / "aur/check.sh", "--bin-only", recipes, env=env)
    return recipe


def stage_aur(work, recipe, version, env):
    checkout = work / "aur"
    notify("AUR SSH login. Touch the SSH key when it flashes to finish publishing.")
    run("git", "-c", "init.defaultBranch=master", "clone", "--quiet", AUR_URL, checkout, env=env)
    tracked = set(read("git", "ls-files", cwd=checkout).splitlines())
    require(not tracked or tracked == FILES, "Unexpected AUR files. Review the existing package.")
    if tracked:
        require(all((checkout / f).is_file() and not (checkout / f).is_symlink() for f in FILES),
                "Unexpected file type in the AUR checkout.")
        if all((checkout / f).read_bytes() == (recipe / f).read_bytes() for f in FILES):
            return None
        info = (checkout / ".SRCINFO").read_text()
        old = re.search(r"^\s*pkgver = (\S+)", info, re.MULTILINE)
        require(f"pkgbase = {PACKAGE}\n" in info and f"url = https://github.com/{REPO}\n" in info and old
                and int(read("vercmp", version, old[1])) > 0, "Review the existing AUR package before updating.")
    for name in FILES:
        shutil.copyfile(recipe / name, checkout / name)
    run("git", "add", "--", *sorted(FILES), cwd=checkout)
    run("git", "diff", "--cached", "--check", cwd=checkout)
    run("git", "commit", "-m", f"{PACKAGE}: update to {version}", cwd=checkout)
    return checkout


@dataclass(frozen=True)
class Release:
    tag: str
    head: str
    run_id: int
    assets: dict[str, str]
    release_id: int
    draft: bool
    signature_hash: str | None


def publish(work, tag, head):
    image = work / f"MarqueePlayer-{tag[1:]}-x86_64.AppImage"
    signature = work / (image.name + ".asc")
    run_id = successful_build(tag, head)
    expected = build_digests(run_id, tag)
    release = Release(tag, head, run_id, expected, *release_view(tag, expected, signature.name))
    verify_ref(tag, head)
    for file, digest in ((image, expected[image.name]), (signature, release.signature_hash)):
        if digest:
            run("gh", "release", "download", tag, "--repo", REPO, "--pattern", file.name, "--dir", work)
            require(sha256(file) == digest, f"Download failed verification: {file.name}")
    if not release.signature_hash:
        saved = DIST / signature.name
        if not saved.exists():
            run("bash", LINUX / "sign-appimage.sh", tag, image)
        shutil.copyfile(saved, signature)

    # makepkg verifies the signature against the checked-in public key, including on resume.
    signature_hash = sha256(signature)
    recipe = prepare_package(work, tag)
    with aur_session() as env:
        checkout = stage_aur(work, recipe, tag[1:], env)
        publish_github(release, image, signature, signature_hash)
        if checkout:
            run("git", "push", "origin", "HEAD:refs/heads/master", cwd=checkout, env=env)
    print(f"Up to date: https://aur.archlinux.org/packages/{PACKAGE}")
    notify(f"Published {tag} on GitHub and updated {PACKAGE}.")


def publish_github(release, image, signature, digest):
    tag = release.tag
    verify_ref(tag, release.head)
    require(successful_build(tag, release.head) == release.run_id and
            build_digests(release.run_id, tag) == release.assets,
            "The workflow changed during signing.")
    require(sha256(image) == release.assets[image.name], "AppImage changed during packaging.")
    require(sha256(signature) == digest, "Signature changed during packaging.")

    def state():
        return release_view(tag, release.assets, signature.name, release.release_id)[1:]

    if not release.signature_hash:
        require(state() == (True, None), "Draft changed during signing.")
        run("gh", "release", "upload", tag, signature, "--repo", REPO)
    require(state() == (release.draft, digest), "GitHub signature or draft state changed.")
    if release.draft:
        # Keep the draft attached to its signed tag when updating it through the API.
        api(f"/releases/{release.release_id}", "--method", "PATCH", "-f", f"tag_name={tag}", "-F", "draft=false")
    require(state() == (False, digest), "Could not verify the public release. AUR push stopped.")
    print(f"Published https://github.com/{REPO}/releases/tag/{tag}", flush=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--check", action="store_true", help="check tools and access without publishing")
    mode.add_argument("--resume", metavar="TAG", help="finish this signed tag, including a failed AUR push")
    args = parser.parse_args()
    if args.resume and not TAG.fullmatch(args.resume):
        parser.error("expected a tag like v2026.12.20.1")
    os.chdir(ROOT)
    os.environ.update(GH_HOST="github.com", GH_PROMPT_DISABLED="1", GIT_TERMINAL_PROMPT="0")
    lock_path = Path(read("git", "rev-parse", "--git-common-dir")) / "marquee-release.lock"
    with lock_path.open("a") as lock:
        fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
        clean_master()
        preflight(not args.resume)
        refs = remote_refs()
        tag = args.resume or next_tag(refs, datetime.datetime.now(datetime.UTC).date())
        if f"refs/tags/{tag}" not in refs:
            run("git", "merge-base", "--is-ancestor", refs["refs/heads/master"], "HEAD")
        if args.check:
            check_aur()
            print(f"Release tools and access checked. Next tag: {tag}. Nothing published.")
            return
        print(f"Releasing {tag} from master to GitHub and {PACKAGE} to the AUR.", flush=True)
        DIST.mkdir(exist_ok=True)
        try:
            head = start_release(tag, refs, bool(args.resume))
            with tempfile.TemporaryDirectory(prefix=".release-", dir=DIST) as work:
                publish(Path(work), tag, head)
        except (Exception, KeyboardInterrupt):
            notify(f"Release {tag} stopped. Check the terminal for details.")
            if read("git", "tag", "-l", tag):
                print(f"To continue this release: python3 release.py --resume {tag}", file=sys.stderr)
            raise


if __name__ == "__main__":
    try:
        main()
    except (Stop, OSError, subprocess.CalledProcessError, ValueError, KeyError, KeyboardInterrupt) as error:
        sys.exit(f"Release stopped. {error or 'Interrupted.'}")
