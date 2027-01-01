#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""What the app of the repository in whose folder this runs is, from its app.json,
its version, its download addresses and its update feeds."""

import argparse
import base64
from dataclasses import dataclass
import json
import os
from pathlib import Path
import subprocess
import sys
import tomllib
from xml.etree import ElementTree as XML

# The shared code that these scripts are of, and the app.
SHARED = Path(__file__).resolve().parents[2]
ROOT = Path.cwd()
SPARKLE = "http://www.andymatuschak.org/xml-namespaces/sparkle"
MINIMUM_MACOS = "12.0"


@dataclass(frozen=True)
class App:
    package: str
    # What it calls itself, and its full name, which the installed app has.
    name: str
    full_name: str
    # Where its releases are.
    site: str
    # What its installers start with.
    file: str

    @classmethod
    def described(cls, file):
        app = json.loads(file.read_text(encoding="utf-8"))
        return cls(app["package"], app["name"], app["full-name"], app["site"], app["installer"])

    def download(self, tag, name):
        return f"{self.site}/releases/download/{tag}/{name}"

    def latest(self, name):
        return f"{self.site}/releases/latest/download/{name}"


[APP] = [App.described(file) for file in ROOT.glob("apps/*/app.json")]


def version():
    return tomllib.loads((ROOT / "Cargo.toml").read_text())["workspace"]["package"]["version"]


def installers():
    """The installer for each platform."""
    file = APP.file
    return {
        "macos-arm64": f"{file}-{version()}-apple-silicon.dmg",
        "macos-x86_64": f"{file}-{version()}-intel-mac.dmg",
        "windows-x64": f"{file}-{version()}-windows-setup.exe",
    }


def feed_name(platform):
    return f"appcast-{platform}.xml"


def public_key():
    key = os.environ["APP_UPDATE_PUBLIC_KEY"]
    if len(base64.b64decode(key, validate=True)) != 32:
        raise ValueError("APP_UPDATE_PUBLIC_KEY is not an Ed25519 public key")
    return key


def write_feeds(directory, sparkle):
    """Sign every installer in `directory` and write its feed beside it."""
    private_key = os.environ["APP_UPDATE_PRIVATE_KEY"]

    def sign(*arguments):
        return subprocess.check_output(
            [sparkle / "bin/sign_update", "--ed-key-file", "-", *arguments],
            input=private_key, text=True).strip()

    XML.register_namespace("sparkle", SPARKLE)
    for platform, name in installers().items():
        installer = directory / name
        root = XML.Element("rss", version="2.0")
        channel = XML.SubElement(root, "channel")
        XML.SubElement(channel, "title").text = APP.name
        item = XML.SubElement(channel, "item")
        XML.SubElement(item, "title").text = f"{APP.name} {version()}"
        enclosure = {
            "url": APP.download(f"v{version()}", name),
            "length": str(installer.stat().st_size),
            "type": "application/octet-stream",
            f"{{{SPARKLE}}}edSignature": sign("-p", installer),
        }
        if platform == "windows-x64":
            enclosure |= {f"{{{SPARKLE}}}version": version(), f"{{{SPARKLE}}}os": platform}
        else:
            XML.SubElement(item, f"{{{SPARKLE}}}version").text = version()
            XML.SubElement(item, f"{{{SPARKLE}}}shortVersionString").text = version()
            XML.SubElement(item, f"{{{SPARKLE}}}minimumSystemVersion").text = MINIMUM_MACOS
        XML.SubElement(item, "enclosure", enclosure)
        XML.indent(root)
        feed = directory / feed_name(platform)
        XML.ElementTree(root).write(feed, encoding="utf-8", xml_declaration=True)
        if platform != "windows-x64":
            sign(feed)
            sign("--verify", feed)
        print(feed)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="command", required=True)
    commands.add_parser("check", help="the tag names the version").add_argument("tag")
    feeds = commands.add_parser("feeds")
    feeds.add_argument("directory", type=Path)
    feeds.add_argument("sparkle", type=Path)
    arguments = parser.parse_args()
    if arguments.command == "check":
        if arguments.tag != f"v{version()}":
            sys.exit(f"The tag is {arguments.tag}, and the app says {version()}")
        public_key()
        print(version())
    else:
        write_feeds(arguments.directory, arguments.sparkle.resolve(strict=True))


if __name__ == "__main__":
    main()
