import unittest
from pathlib import Path
import importlib.util

SPEC = importlib.util.spec_from_file_location(
    "prepare_virtio_x86",
    Path(__file__).resolve().parents[1] / "native/lineage24/prepare_virtio_x86.py",
)
prep = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(prep)


class GrubenvTests(unittest.TestCase):
    def test_set_value_keeps_length(self):
        payload = b"android_selinux_permissive=0\nandroid_nobootanim=0\n"
        updated = prep.set_grubenv_value(payload, b"android_nobootanim", b"1")
        self.assertEqual(len(updated), len(payload))
        self.assertIn(b"android_nobootanim=1", updated)
        self.assertNotIn(b"permissive=1", updated)

    def test_rejects_longer_value(self):
        payload = b"android_insecure_adb=0\n"
        with self.assertRaises(ValueError):
            prep.set_grubenv_value(payload, b"android_insecure_adb", b"true")

    def test_missing_key(self):
        with self.assertRaises(ValueError):
            prep.set_grubenv_value(b"android_theme=0\n", b"android_nobootanim", b"1")


if __name__ == "__main__":
    unittest.main()
