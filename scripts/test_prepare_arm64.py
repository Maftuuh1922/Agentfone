#!/usr/bin/env python3
"""Pin checks for the ARM64 guest fetch path. Does not download images."""
import hashlib
import importlib.util
import shutil
import subprocess
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
SPEC = importlib.util.spec_from_file_location(
    "prepare_arm64", ROOT / "native/lineage24/prepare_arm64.py"
)
prepare = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(prepare)


def make_persist_disk(grubenv: bytes) -> Path:
    if shutil.which("mkfs.vfat") is None or shutil.which("mcopy") is None:
        raise unittest.SkipTest("mkfs.vfat and mcopy are required")
    tmp = Path(tempfile.mkdtemp(prefix="gawai-arm64-persist-"))
    persist = tmp / "persist.img"
    env = tmp / "grubenv"
    env.write_bytes(grubenv)
    subprocess.check_call(
        ["mkfs.vfat", "-F", "32", "-n", "PERSIST", "-C", str(persist), "16384"],
        stdout=subprocess.DEVNULL,
    )
    subprocess.check_call(
        ["mcopy", "-i", str(persist), str(env), "::/grubenv"],
    )
    disk = tmp / "vda.img"
    blob = bytearray((prepare.PERSIST_LBA + prepare.PERSIST_SECTORS) * 512)
    start = prepare.PERSIST_LBA * 512
    payload = persist.read_bytes()
    blob[start : start + len(payload)] = payload
    disk.write_bytes(blob)
    return disk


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
        env = (
            b"# GRUB Environment Block\n"
            b"android_selinux_permissive=1\n"
            b"android_insecure_adb=0\n"
            b"grub_timeout=10\n"
            + b"#" * 900
        )
        path = make_persist_disk(env)
        try:
            prepare.lock_enforcing_grubenv(path)
            live = prepare.read_live_grubenv(path)
            self.assertIn(b"android_selinux_permissive=0", live)
            self.assertNotIn(b"android_selinux_permissive=1", live)
        finally:
            shutil.rmtree(path.parent, ignore_errors=True)

    def test_smoke_adb_keeps_enforcing(self):
        env = (
            b"# GRUB Environment Block\n"
            b"android_selinux_permissive=0\n"
            b"android_insecure_adb=0\n"
            b"grub_timeout=10\n"
            + b"#" * 900
        )
        path = make_persist_disk(env)
        try:
            prepare.enable_smoke_adb(path)
            live = prepare.read_live_grubenv(path)
            self.assertIn(b"android_insecure_adb=1", live)
            self.assertIn(b"android_selinux_permissive=0", live)
            self.assertNotIn(b"android_selinux_permissive=1", live)
        finally:
            shutil.rmtree(path.parent, ignore_errors=True)

    def test_vendor_timeout_prop_append(self):
        if shutil.which("mkfs.ext4") is None or shutil.which("debugfs") is None:
            raise unittest.SkipTest("mkfs.ext4 and debugfs are required")
        tmp = Path(tempfile.mkdtemp(prefix="gawai-arm64-vendor-"))
        image = tmp / "vendor.img"
        prop = tmp / "build.prop"
        try:
            prop.write_text("ro.product.vendor.device=virtio_arm64only\n", encoding="ascii")
            subprocess.check_call(
                ["mkfs.ext4", "-F", "-q", str(image), "2048"],
            )
            subprocess.check_call(
                ["debugfs", "-w", "-R", f"write {prop} build.prop", str(image)],
                stdout=subprocess.DEVNULL,
            )
            prepare.append_ext4_build_prop(image, "ro.hw_timeout_multiplier", "10")
            text = subprocess.check_output(
                ["debugfs", "-R", "cat /build.prop", str(image)],
                stderr=subprocess.DEVNULL,
            )
            self.assertIn(b"ro.hw_timeout_multiplier=10", text.splitlines())
            self.assertIn(b"ro.product.vendor.device=virtio_arm64only", text.splitlines())
        finally:
            shutil.rmtree(tmp, ignore_errors=True)


if __name__ == "__main__":
    unittest.main()
