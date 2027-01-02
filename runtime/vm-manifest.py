#!/usr/bin/env python3
"""Build a signed VM manifest. Does not publish a release.

The installer now expects format 2, with the same file names the VM opens.
Use scripts/build_vm_manifest for a prepared media directory.
This helper remains for a single concatenated image and is not the release path.
"""
import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys

LIMIT = 2 * 1024 * 1024 * 1024


def digest(path):
    h = hashlib.sha256()
    with path.open('rb') as src:
        for block in iter(lambda: src.read(1 << 20), b''):
            h.update(block)
    return h.hexdigest()


def split(path, out_dir, prefix):
    size = path.stat().st_size
    if size <= LIMIT:
        dest = out_dir / path.name
        if path.resolve() != dest.resolve():
            dest.write_bytes(path.read_bytes())
        return [(dest.name, size, digest(dest))]
    parts = []
    with path.open('rb') as src:
        index = 0
        while True:
            chunk = src.read(LIMIT)
            if not chunk:
                break
            name = f'{prefix}.part{index}'
            dest = out_dir / name
            dest.write_bytes(chunk)
            parts.append((name, len(chunk), digest(dest)))
            index += 1
    return parts


def arch_entry(path, out_dir, base, prefix):
    parts = split(path, out_dir, prefix)
    return {
        'size': path.stat().st_size,
        'sha256': digest(path),
        'parts': [
            {'url': f'{base.rstrip("/")}/{name}', 'size': size, 'sha256': sha}
            for name, size, sha in parts
        ],
    }


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('--version', required=True)
    parser.add_argument('--x86-64', type=Path)
    parser.add_argument('--arm64', type=Path)
    parser.add_argument('--base', required=True, help='Release download base URL')
    parser.add_argument('--key', type=Path, required=True, help='Ed25519 private key PEM')
    parser.add_argument('--out', type=Path, required=True)
    args = parser.parse_args()
    if not args.x86_64 and not args.arm64:
        sys.exit('need --x86-64 or --arm64')
    args.out.mkdir(parents=True, exist_ok=True)
    arches = {}
    if args.x86_64:
        arches['x86_64'] = arch_entry(args.x86_64, args.out, args.base, 'vm-x86_64')
    if args.arm64:
        arches['arm64'] = arch_entry(args.arm64, args.out, args.base, 'vm-arm64')
    manifest = {'format': 1, 'version': args.version, 'arches': arches}
    body = json.dumps(manifest, separators=(',', ':'), sort_keys=True).encode()
    manifest_path = args.out / 'vm-manifest.json'
    manifest_path.write_bytes(body)
    sig_path = args.out / 'vm-manifest.json.sig'
    subprocess.run(
        ['openssl', 'pkeyutl', '-sign', '-inkey', str(args.key), '-rawin',
         '-in', str(manifest_path), '-out', str(sig_path)],
        check=True,
    )
    os.chmod(manifest_path, 0o644)
    print(manifest_path)
    print(hashlib.sha256(body).hexdigest())


if __name__ == '__main__':
    main()
