#!/usr/bin/env python3
"""Build one signed FFCrate update index for static HTTPS hosting."""

import argparse
import hashlib
from pathlib import Path
import re
import subprocess
import time
from urllib.parse import urlsplit


TARGETS = {"macos-aarch64", "macos-x86_64", "windows-aarch64", "windows-x86_64"}


def run_openssl(*args, data=None):
    return subprocess.run(["openssl", *args], input=data, check=True, stdout=subprocess.PIPE).stdout


def package_line(target, path, url):
    address = urlsplit(url)
    if target not in TARGETS or address.scheme != "https" or not address.hostname:
        raise ValueError("expected a supported target and an absolute HTTPS package URL")
    if address.username or address.password or address.fragment or "\\" in url or any(not 33 <= ord(c) <= 126 for c in url):
        raise ValueError("package URL must be ASCII and contain no credentials or fragment")
    package = Path(path)
    with package.open("rb") as source:
        length = package.stat().st_size
        hash_state = hashlib.sha256()
        for block in iter(lambda: source.read(65536), b""):
            hash_state.update(block)
        digest = hash_state.hexdigest()
    if not 0 < length <= 2 * 1024**3:
        raise ValueError("package size is outside the OTA limits")
    return f"package={target} {length} {digest} {url}"


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--key", required=True, help="RSA private key in PEM format")
    parser.add_argument("--print-public-key", action="store_true")
    parser.add_argument("--app")
    parser.add_argument("--channel", default="stable")
    parser.add_argument("--version")
    parser.add_argument("--days", type=int, default=30, help="index validity from now")
    parser.add_argument("--package", action="append", nargs=3, metavar=("TARGET", "FILE", "URL"))
    parser.add_argument("--output", type=Path)
    args = parser.parse_args()

    if args.print_public_key:
        modulus = run_openssl("rsa", "-in", args.key, "-noout", "-modulus").decode().strip()
        print(modulus.removeprefix("Modulus=").lower())
        return
    if not all([args.app, args.version, args.package, args.output]):
        parser.error("provide --app, --version, --package and --output to sign an index")
    if not all(re.fullmatch(r"[A-Za-z0-9_.-]{1,160}", name) for name in [args.app, args.channel]):
        parser.error("invalid application or channel name")
    if not re.fullmatch(r"[0-9]+(?:\.[0-9]+){2,3}", args.version) or any(int(i) > 65535 for i in args.version.split(".")):
        parser.error("expected three or four version components from 0 to 65535")
    if args.days <= 0 or len({entry[0] for entry in args.package}) != len(args.package):
        parser.error("validity must be positive and targets must be unique")
    rows = [f"app={args.app}", f"channel={args.channel}", f"version={args.version}",
            f"expires={int(time.time()) + 86400 * args.days}"]
    rows.extend(package_line(*entry) for entry in sorted(args.package))
    body = ("\n".join(rows) + "\n").encode("ascii")
    signature = run_openssl("dgst", "-sha256", "-sign", args.key, data=body)
    if len(signature) not in (256, 384, 512):
        parser.error("expected an RSA signing key of 2048, 3072 or 4096 bits with exponent 65537")
    args.output.write_bytes(b"FFCRATE-OTA-1\n" + signature.hex().encode("ascii") + b"\n" + body)


if __name__ == "__main__":
    main()
