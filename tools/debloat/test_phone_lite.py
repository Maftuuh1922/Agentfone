import hashlib
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch
from zipfile import ZipFile, ZipInfo

import phone_lite


class Profile(unittest.TestCase):
    # Short product fragment, including a required next block at each cut.
    base = """PRODUCT_PACKAGES += \\
    ExactCalculator \\
    Jelly
endif

# Openssh
PRODUCT_PACKAGES += \\
    scp \\
    sftp \\
    ssh \\
    sshd \\
    sshd_config \\
    ssh-keygen \\
    start-ssh

PRODUCT_COPY_FILES += \\
    vendor/lineage/prebuilt/common/etc/init/init.openssh.rc:$(TARGET_COPY_OUT_PRODUCT)/etc/init/init.openssh.rc

# OverlayFS
PRODUCT_PACKAGES_DEBUG += disable-overlays

# rsync
PRODUCT_PACKAGES += \\
    rsync

# Storage manager
PRODUCT_PACKAGES += com.android.art com.android.runtime Updater
"""

    def test_omit_only_optional_selections(self):
        self.assertEqual(phone_lite.trim(self.base), """PRODUCT_PACKAGES += \\
    Jelly
endif

# OverlayFS
PRODUCT_PACKAGES_DEBUG += disable-overlays

# Storage manager
PRODUCT_PACKAGES += com.android.art com.android.runtime Updater
""")

    def test_no_partial_or_duplicate_trimming(self):
        for text in (self.base.replace("    sshd", "    unexpected"), self.base * 2):
            with self.assertRaisesRegex(ValueError, "selection"):
                phone_lite.trim(text)

    def test_plan_identifies_both_sources_without_writing(self):
        raw = self.base.encode()
        digest = hashlib.sha256(raw).hexdigest()
        with tempfile.TemporaryDirectory() as tmp:
            source = Path(tmp) / "common.mk"
            source.write_bytes(raw)
            # Substitute the short fixture pin only here. The CLI has no pin override.
            with patch.object(phone_lite, "COMMON_SHA256", digest):
                plan = phone_lite.plan(source, False)
                diff = phone_lite.plan(source, True)
            self.assertEqual(plan.get("before_sha256"), digest)
            self.assertEqual(plan["after_sha256"],
                             hashlib.sha256(phone_lite.trim(self.base).encode()).hexdigest())
            self.assertEqual(plan["after"], ["Jelly", "Updater", "com.android.art", "com.android.runtime"])
            self.assertEqual(plan["removed"], sorted(["ExactCalculator", "rsync", *phone_lite.SSH]))
            self.assertTrue(diff.startswith("--- a/config/common.mk\n+++ b/config/common.mk\n"))
            self.assertEqual(source.read_bytes(), raw)

    def test_help_documents_the_opt_in_boundary(self):
        help_text = subprocess.check_output([sys.executable, "-B", phone_lite.__file__, "--help"],
                                            text=True)
        for phrase in ("vendor/lineage", "--emit-patch", "target-files", "not device savings"):
            self.assertIn(phrase, help_text)

    def test_no_patch_for_unreviewed_source(self):
        with tempfile.TemporaryDirectory() as tmp:
            source = Path(tmp) / "common.mk"
            source.write_text(self.base)
            run = subprocess.run([sys.executable, "-B", phone_lite.__file__,
                                  "plan", str(source), "--emit-patch"],
                                 capture_output=True, text=True)
            self.assertNotEqual(run.returncode, 0)
            self.assertIn("SHA-256", run.stderr)
            self.assertEqual(run.stdout, "")
            self.assertEqual(source.read_text(), self.base)


class Verify(unittest.TestCase):
    keep = {
        "SYSTEM/apex/com.android.runtime.apex", "SYSTEM/apex/com.android.art.capex",
        "VENDOR/apex/com.android.hardware.graphics.composer.drm_hwcomposer_upstream.apex",
        "SYSTEM_EXT/priv-app/SystemUI/SystemUI.apk", "SYSTEM/bin/apexd",
        "PRODUCT/priv-app/Launcher3QuickStep/Launcher3QuickStep.apk",
        "SYSTEM_EXT/priv-app/Settings/Settings.apk", "SYSTEM/etc/init/zygote.rc",
    }
    optional = {
        "PRODUCT/app/ExactCalculator/ExactCalculator.apk", "SYSTEM_EXT/bin/rsync",
        "PRODUCT/bin/scp", "PRODUCT/bin/sftp", "PRODUCT/bin/ssh", "PRODUCT/bin/sshd",
        "PRODUCT/bin/ssh-keygen", "PRODUCT/bin/start-ssh", "PRODUCT/etc/ssh/sshd_config",
        "PRODUCT/etc/init/init.openssh.rc",
    }

    images = {"IMAGES/system.img", "IMAGES/product.img", "IMAGES/system_ext.img"}

    def pair(self, before, after, images=images):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        paths = [Path(tmp.name) / name for name in ("stock.zip", "lite.zip")]
        for path, names in zip(paths, (before, after)):
            files = dict.fromkeys(images, b"test")
            files.update(names if isinstance(names, dict) else dict.fromkeys(names, b"test"))
            with ZipFile(path, "w") as archive:
                for name, payload in sorted(files.items()):
                    archive.writestr(name, payload)
        return paths

    def test_compare_target_files(self):
        paths = self.pair(self.keep | self.optional, self.keep)
        run = subprocess.run([sys.executable, "-B", phone_lite.__file__,
                              "verify", *paths], capture_output=True, text=True)
        self.assertEqual(run.returncode, 0, run.stderr)
        report = json.loads(run.stdout)
        self.assertIn("not device savings", report["scope"])
        self.assertIn("candidate minus stock", report["scope"])
        self.assertEqual(set(report["before"]), self.keep | self.optional)
        self.assertEqual(set(report["after"]), self.keep)
        self.assertEqual(report["removed"], sorted(self.optional))
        self.assertEqual(report["removed_bytes"], len(b"test") * len(self.optional))

    def test_requires_exact_profile_delta(self):
        stock = self.keep | self.optional
        for before, after, problem in (
            (stock, stock, "PRODUCT/bin/ssh"),
            (stock, self.keep | {"PRODUCT/etc/init/init.openssh.rc"}, "init.openssh.rc"),
            (stock - {"SYSTEM_EXT/bin/rsync"}, self.keep, "rsync"),
            (stock, self.keep - {"SYSTEM/apex/com.android.art.capex"}, "art.capex"),
            (stock, self.keep - {"SYSTEM/bin/apexd"}, "apexd"),
            (stock, self.keep | {"PRODUCT/app/Calculator/Calculator.apk"}, "Calculator.apk"),
            (stock, self.keep | {"VENDOR/bin/ssh"}, "VENDOR/bin/ssh"),
        ):
            with self.subTest(problem=problem):
                with self.assertRaisesRegex(ValueError, problem):
                    phone_lite.verify(*self.pair(before, after))

    def test_requires_core_in_both_archives(self):
        for missing in sorted(self.keep - {
            "VENDOR/apex/com.android.hardware.graphics.composer.drm_hwcomposer_upstream.apex",
            "SYSTEM/etc/init/zygote.rc",
        }):
            with self.subTest(missing=missing):
                partial = self.keep - {missing}
                with self.assertRaisesRegex(ValueError, "core"):
                    phone_lite.verify(*self.pair(partial | self.optional, partial))

    def test_phone_partition_and_apex_variants(self):
        keep = {path.replace("PRODUCT/priv-app/", "SYSTEM_EXT/priv-app/")
                    .replace(".art.capex", ".art.apex").replace(".runtime.apex", ".runtime.capex")
                for path in self.keep}
        report = phone_lite.verify(*self.pair(keep | self.optional, keep))
        self.assertEqual(report["removed"], sorted(self.optional))

    def test_nested_partitions_use_original_paths(self):
        def nested(paths):
            return {path.replace("PRODUCT/", "SYSTEM/product/")
                        .replace("SYSTEM_EXT/", "SYSTEM/system_ext/") for path in paths}

        keep, optional = nested(self.keep), nested(self.optional)
        report = phone_lite.verify(*self.pair(keep | optional, keep, {"IMAGES/system.img"}))
        self.assertEqual(report["removed"], sorted(optional))

    def test_rejects_mixed_layout(self):
        nested = {path.replace("PRODUCT/", "SYSTEM/product/") for path in self.optional}
        with self.assertRaisesRegex(ValueError, "ambiguous"):
            phone_lite.verify(*self.pair(self.keep | nested, self.keep))

    def test_measures_image_members_separately_from_inventory(self):
        stock = dict.fromkeys(self.keep | self.optional, b"test")
        lite = dict.fromkeys(self.keep, b"test")
        # Unrelated growth can outweigh removed files. Never add images to their contents.
        lite["SYSTEM/bin/apexd"] += b"x" * 42
        lite["IMAGES/system.img"] = b"larger"
        lite["IMAGES/product.img"] = b"xs"
        report = phone_lite.verify(*self.pair(stock, lite))
        self.assertEqual(report.get("image_bytes"), {
            "IMAGES/system.img": {"before": 4, "after": 6, "delta": 2},
            "IMAGES/product.img": {"before": 4, "after": 2, "delta": -2},
            "IMAGES/system_ext.img": {"before": 4, "after": 4, "delta": 0},
        })
        self.assertEqual(report["inventory_delta_bytes"], 2)
        self.assertEqual(report["removed_bytes"], 40)

    def test_requires_comparable_image_sets(self):
        stock = self.keep | self.optional
        for missing in self.images:
            with self.subTest(missing=missing), self.assertRaisesRegex(ValueError, missing):
                phone_lite.verify(*self.pair(stock, self.keep, self.images - {missing}))
        extra = {"IMAGES/vendor.img"}
        for before, after in ((stock | extra, self.keep), (stock, self.keep | extra)):
            with self.assertRaisesRegex(ValueError, "vendor.img"):
                phone_lite.verify(*self.pair(before, after))

    def test_empty_payloads_are_not_evidence(self):
        for name in ("SYSTEM/bin/apexd", "IMAGES/product.img", "PRODUCT/bin/ssh"):
            stock = dict.fromkeys(self.keep | self.optional, b"test")
            lite = dict.fromkeys(self.keep, b"test")
            (stock if name in self.optional else lite)[name] = b""
            with self.subTest(name=name), self.assertRaisesRegex(ValueError, name):
                phone_lite.verify(*self.pair(stock, lite))

    def test_duplicate_zip_member_is_not_overwritten(self):
        for name in ("SYSTEM/bin/apexd", "IMAGES/system.img"):
            paths = self.pair(self.keep | self.optional, self.keep)
            with ZipFile(paths[1], "a") as archive, self.assertWarns(UserWarning):
                archive.writestr(name, b"other")
            with self.subTest(name=name), self.assertRaisesRegex(ValueError, "duplicate"):
                phone_lite.verify(*paths)

    def test_rejects_ambiguous_zip_paths(self):
        for name in ("SYSTEM/bin/../bin/sh", "PRODUCT//bin/sh", "./SYSTEM/bin/sh",
                     "SYSTEM\\bin\\sh", "/IMAGES/system.img", "SYSTEM/bin/odd\nname"):
            common = self.keep | {name}
            with self.subTest(name=name), self.assertRaisesRegex(ValueError, "path"):
                phone_lite.verify(*self.pair(common | self.optional, common))

    def test_links_cannot_stand_in_for_images_or_packages(self):
        for name in ("IMAGES/product.img", "SYSTEM/apex/com.android.runtime.apex",
                     "SYSTEM_EXT/priv-app/Settings/Settings.apk", "SYSTEM/bin/apexd"):
            paths = self.pair(self.keep | self.optional | self.images,
                              (self.keep | self.images) - {name}, set())
            link = ZipInfo(name)
            link.create_system = 3
            link.external_attr = 0o120777 << 16
            with ZipFile(paths[1], "a") as archive:
                archive.writestr(link, b"target")
            with self.subTest(name=name), self.assertRaisesRegex(ValueError, "regular"):
                phone_lite.verify(*paths)

    def test_another_partition_cannot_retain_the_tools(self):
        common = self.keep | {"SYSTEM/bin/ssh", "SYSTEM/bin/rsync"}
        with self.assertRaisesRegex(ValueError, "SYSTEM/bin/ssh"):
            phone_lite.verify(*self.pair(common | self.optional, common))
