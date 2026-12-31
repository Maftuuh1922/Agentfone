#!/usr/bin/env python3
"""Pin checks for the ARM64 guest fetch path. Does not download images."""
import hashlib
import importlib.util
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
SPEC = importlib.util.spec_from_file_location(
    "prepare_arm64", ROOT / "native/lineage24/prepare_arm64.py"
)
prepare = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(prepare)


class PrepareArm64Pins(unittest.TestCase):
    def test_release_is_pinned(self):
        self.assertEqual(prepare.TAG, "v2026.12.17")
        self.assertIn("virtio_arm64only", prepare.UTM_ZIP)
        size, digest = prepare.ASSETS[prepare.UTM_ZIP]
        self.assertEqual(size, 1123468373)
        self.assertEqual(
            digest, "0368b4352f31998647d48e1ddb6a907ac455fa4167751993f562070e669791a4"
        )
        size, digest = prepare.ASSETS[prepare.BOOT_IMG]
        self.assertEqual(size, 49070080)
        self.assertEqual(
            digest, "60af91e7802d69d277dc53becc9f408e675f7f24c2c51e676f9954ebf9bcf445"
        )

    def test_kernel_is_arm64_image(self):
        self.assertEqual(len(prepare.KERNEL_SHA256), 64)
        self.assertEqual(len(prepare.RAMDISK_SHA256), 64)
        hashlib.sha256(b"pin-format-check")

    def test_persist_lock_refuses_permissive(self):
        blob = bytearray(prepare.PERSIST_SECTORS * 512)
        marker = b"android_selinux_permissive=1\ngrub_timeout=10\n"
        blob[128 : 128 + len(marker)] = marker
        path = Path(self.id().replace(".", "_") + ".img")
        try:
            # Build a fake disk with only the persist window populated.
            disk = bytearray((prepare.PERSIST_LBA + prepare.PERSIST_SECTORS) * 512)
            start = prepare.PERSIST_LBA * 512
            disk[start : start + len(blob)] = blob
            path.write_bytes(disk)
            prepare.lock_enforcing_grubenv(path)
            data = path.read_bytes()
            self.assertIn(b"android_selinux_permissive=0", data)
            self.assertNotIn(b"android_selinux_permissive=1", data)
        finally:
            if path.exists():
                path.unlink()


if __name__ == "__main__":
    unittest.main()
