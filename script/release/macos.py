#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""Build the Mac app of the repository in whose folder this runs, with its updater,
sign and notarise it, and pack a disk image.

--ad-hoc signs for this Mac only, to try an update before a release."""

import argparse
import base64
import contextlib
import hashlib
import json
import os
from pathlib import Path
import plistlib
import re
import secrets
import shlex
import shutil
import subprocess
import sys
import tempfile
import time

import release

TEAM = "5W2W8FP8D3"
G2 = release.SHARED / "script/release/DeveloperIDG2CA.pem"
TARGETS = {"arm64": "aarch64-apple-darwin", "x86_64": "x86_64-apple-darwin"}


def run(*command, **options):
    subprocess.run(command, check=True, **options)


def output(*command):
    return subprocess.check_output(command, text=True)


def helpers(app):
    """The commands inside the app, if it has any."""
    return sorted((app / "Contents/Helpers").glob("*"))


def bundle(arch, sparkle, scratch):
    """The app from script/bundle-macos, with Sparkle and its settings."""
    environment = dict(os.environ, CARGO_BUILD_TARGET=TARGETS[arch],
                       MACOSX_DEPLOYMENT_TARGET=release.MINIMUM_MACOS)
    run(release.SHARED / "script/bundle-macos", env=environment)
    name = f"{release.APP.full_name}.app"
    app = scratch / name
    run("ditto", release.ROOT / "target/bundle" / name, app)
    for program in (app / "Contents/MacOS" / release.APP.package, *helpers(app)):
        if output("lipo", "-archs", program).strip() != arch:
            raise ValueError(f"{program.name} is not built for {arch}")
    run("ditto", sparkle / "Sparkle.framework", app / "Contents/Frameworks/Sparkle.framework")
    shutil.copyfile(sparkle / "LICENSE", app / "Contents/Resources/Sparkle Licence.txt")
    path = app / "Contents/Info.plist"
    info = plistlib.loads(path.read_bytes())
    info.update({
        "SUFeedURL": release.APP.latest(release.feed_name(f"macos-{arch}")),
        "SUPublicEDKey": release.public_key(),
        # Check every hour without asking, download silently, install on quit.
        "SUEnableAutomaticChecks": True,
        "SUScheduledCheckInterval": 3600,
        "SUAllowsAutomaticUpdates": True,
        "SUAutomaticallyUpdate": True,
        "SUVerifyUpdateBeforeExtraction": True,
        "SURequireSignedFeed": True,
    })
    path.write_bytes(plistlib.dumps(info))
    return app


@contextlib.contextmanager
def developer_id(scratch):
    """codesign with Synergy's Developer ID, from a keychain that lives only here."""
    keychain = scratch / "signing.keychain-db"
    password = secrets.token_hex(24)
    certificate = scratch / "certificate.p12"
    certificate.write_bytes(base64.b64decode(os.environ["MACOS_DEVELOPER_ID_P12_BASE64"]))
    certificate.chmod(0o600)
    before = shlex.split(output("security", "list-keychains", "-d", "user"))
    run("security", "create-keychain", "-p", password, keychain)
    try:
        run("security", "unlock-keychain", "-p", password, keychain)
        run("security", "import", certificate, "-f", "pkcs12", "-k", keychain,
            "-P", os.environ["MACOS_DEVELOPER_ID_P12_PASSWORD"], "-T", "/usr/bin/codesign")
        g2 = subprocess.check_output(["openssl", "x509", "-in", G2, "-outform", "DER"])
        if hashlib.sha256(g2).hexdigest().upper() not in output(
                "security", "find-certificate", "-a", "-Z", keychain):
            run("security", "add-certificates", "-k", keychain, G2)
        run("security", "set-key-partition-list", "-S", "apple-tool:,apple:,codesign:", "-s",
            "-k", password, keychain, stdout=subprocess.DEVNULL)
        run("security", "list-keychains", "-d", "user", "-s", keychain, *before)
        identities = set(re.findall(
            rf'\b([A-F0-9]{{40}}) "Developer ID Application:[^"]*\({TEAM}\)"',
            output("security", "find-identity", "-v", "-p", "codesigning", keychain)))
        if len(identities) != 1:
            raise ValueError("expected one Developer ID Application identity")
        yield ("codesign", "--force", "--timestamp", "--options", "runtime",
               "--keychain", keychain, "--sign", identities.pop())
    finally:
        run("security", "list-keychains", "-d", "user", "-s", *before)
        run("security", "delete-keychain", keychain)


def sign(app, signer):
    """Inside out: each signature covers the ones within."""
    sparkle = app / "Contents/Frameworks/Sparkle.framework"
    for inner in ("Autoupdate", "Updater.app", "XPCServices/Downloader.xpc", "XPCServices/Installer.xpc"):
        run(*signer, sparkle / "Versions/Current" / inner)
    for path in (sparkle, app / "Contents/Frameworks/libLocalAI.dylib", *helpers(app)):
        run(*signer, path)
    # The hardened runtime keeps the microphone from an app that does not name it.
    run(*signer, "--entitlements", release.SHARED / "script/release/entitlements.plist", app)
    run("codesign", "--verify", "--deep", "--strict", app)


def notarise(path, scratch):
    key = scratch / "notary.p8"
    key.write_bytes(base64.b64decode(os.environ["ASC_KEY_P8_BASE64"]))
    key.chmod(0o600)
    login = ("--key", key, "--key-id", os.environ["ASC_KEY_ID"], "--issuer", os.environ["ASC_ISSUER_ID"])
    submitted = path
    if path.suffix == ".app":
        submitted = scratch / "app.zip"
        run("ditto", "-c", "-k", "--keepParent", path, submitted)
    result = json.loads(output("xcrun", "notarytool", "submit", submitted, *login,
                               "--wait", "--output-format", "json"))
    if result["status"] != "Accepted":
        run("xcrun", "notarytool", "log", result["id"], *login)
        raise ValueError(f"Apple did not accept {path.name}")
    # Apple can accept a file before its ticket is served.
    for wait in (30, 30, 30, 30, 30, None):
        if subprocess.run(["xcrun", "stapler", "staple", path]).returncode == 0:
            return
        if wait is None:
            raise ValueError(f"no notarisation ticket for {path.name}")
        time.sleep(wait)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("arch", choices=TARGETS)
    parser.add_argument("sparkle", type=Path)
    parser.add_argument("destination", type=Path)
    parser.add_argument("--ad-hoc", action="store_true")
    arguments = parser.parse_args()
    arguments.destination.mkdir(parents=True, exist_ok=True)
    image = arguments.destination / release.installers()[f"macos-{arguments.arch}"]
    with tempfile.TemporaryDirectory(prefix="app-release-") as temporary:
        scratch = Path(temporary).resolve()
        contents = scratch / "image"
        contents.mkdir()
        app = bundle(arguments.arch, arguments.sparkle.resolve(strict=True), contents)
        (contents / "Applications").symlink_to("/Applications")
        pack = ("hdiutil", "create", "-ov", "-quiet", "-volname", release.APP.full_name,
                "-format", "UDZO",
                "-srcfolder", contents, image)
        if arguments.ad_hoc:
            sign(app, ("codesign", "--force", "--sign", "-"))
            run(*pack)
        else:
            with developer_id(scratch) as signer:
                sign(app, signer)
                notarise(app, scratch)
                run("spctl", "--assess", "--type", "execute", app)
                run(*pack)
                run(*signer, image)
                notarise(image, scratch)
                run("spctl", "--assess", "--type", "open", "--context", "context:primary-signature", image)
    print(image)


if __name__ == "__main__":
    try:
        main()
    except subprocess.CalledProcessError as error:
        # The command itself may hold a password.
        sys.exit(f"{error.cmd[0]} failed with status {error.returncode}")
