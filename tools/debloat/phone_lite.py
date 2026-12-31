"""Opt-in LineageOS 24 Phone profile. Read-only; no build, boot or image edits.

Use a separate phone-only source tree. The patch affects every product inheriting
vendor/lineage/config/common.mk (android_vendor_lineage revision
b160d7818d890f7737cfa8f5e64bbc8b47cd6da4). It drops ExactCalculator, rsync,
OpenSSH and its directory-init rule. Keep stock if you need these tools.

  python3 -B phone_lite.py plan vendor/lineage/config/common.mk
  python3 -B phone_lite.py plan vendor/lineage/config/common.mk --emit-patch
  python3 -B phone_lite.py verify stock-target-files.zip lite-target-files.zip

Review the diff from stdout in a disposable vendor/lineage checkout. Check the
result against after_sha256. Do not replace Gawai's pinned media. Use trusted,
clean target-files ZIPs from the same manifest, product, architecture and variant.
Verify checks selected paths (APK, APEX/CAPEX, rc, bin, sshd_config) and reports
IMAGES/*.img separately. ZIP metadata only: not device savings, file integrity
or a boot test. Deltas are candidate minus stock; never add images to inventory.
"""

import argparse
import difflib
import hashlib
import json
import stat
import sys
from pathlib import Path
from zipfile import BadZipFile, ZipFile

COMMON_SHA256 = "7d5011a91a6048e8ab61c1d840b4e3d20db576279afd5cbf87e595ee829e0bd4"
SSH = ("scp", "sftp", "ssh", "sshd", "sshd_config", "ssh-keygen", "start-ssh")
SSH_INIT = ("vendor/lineage/prebuilt/common/etc/init/init.openssh.rc:"
            "$(TARGET_COPY_OUT_PRODUCT)/etc/init/init.openssh.rc")


def trim(text):
    continuation = " \\\n    "
    blocks = (
        "    ExactCalculator \\\n",
        "# Openssh\nPRODUCT_PACKAGES +=" + continuation + continuation.join(SSH)
        + "\n\nPRODUCT_COPY_FILES +=" + continuation + SSH_INIT + "\n\n",
        "# rsync\nPRODUCT_PACKAGES +=" + continuation + "rsync\n\n",
    )
    for block in blocks:
        if text.count(block) != 1:
            raise ValueError("missing or ambiguous product selection")
        text = text.replace(block, "")
    return text


def packages(text):
    # Only literal PRODUCT_PACKAGES additions in the pinned file, not Make evaluation.
    lines = text.replace("\\\n", " ").splitlines()
    return sorted(name for line in lines if line.startswith("PRODUCT_PACKAGES += ")
                  for name in line.split()[2:])


def plan(path, emit_patch):
    with path.open("rb") as source:
        raw = source.read(65536)
    if hashlib.sha256(raw).hexdigest() != COMMON_SHA256:
        raise ValueError("unexpected config/common.mk SHA-256")
    base = raw.decode("utf-8")
    lite = trim(base)
    if emit_patch:
        return "".join(difflib.unified_diff(base.splitlines(True), lite.splitlines(True),
                                            "a/config/common.mk", "b/config/common.mk"))
    before, after = packages(base), packages(lite)
    return {"scope": "literal PRODUCT_PACKAGES in config/common.mk",
            "before_sha256": COMMON_SHA256, "after_sha256": hashlib.sha256(lite.encode()).hexdigest(),
            "before": before, "after": after,
            "removed": sorted(set(before) - set(after)), "removed_copy": SSH_INIT}


def inventory(path):
    selected, images = {}, {}
    with ZipFile(path) as archive:
        for member in archive.infolist():
            name = member.orig_filename
            if (not name.isprintable() or "\\" in name or
                    any(part in ("", ".", "..") for part in name.rstrip("/").split("/"))):
                raise ValueError(f"invalid ZIP path: {name!r}")
            if member.is_dir():
                continue
            if name.startswith("IMAGES/") and name.endswith(".img") and name.count("/") == 1:
                table = images
            elif name.endswith((".apk", ".apex", ".capex", ".rc", "/sshd_config")) or "/bin/" in name:
                table = selected
            else:
                continue
            # Ordinary /bin applet links are common; image and package links are not evidence.
            if table is images or name.endswith((".apk", ".apex", ".capex", "/bin/apexd")):
                if stat.S_IFMT(member.external_attr >> 16) not in (0, stat.S_IFREG):
                    raise ValueError("expected regular ZIP member: " + name)
            if name in table:
                raise ValueError("duplicate ZIP member: " + name)
            if not member.file_size:
                raise ValueError("empty ZIP member: " + name)
            table[name] = member.file_size
    return selected, images


def partition(paths, name):
    nested = "SYSTEM/" + name.lower()
    if any(path.startswith(nested + "/") for path in paths):
        if any(path.startswith(name + "/") for path in paths):
            raise ValueError("ambiguous partition layout: " + name)
        return nested
    return name


def verify(stock, candidate):
    before, old_images = inventory(stock)
    after, new_images = inventory(candidate)
    product = partition(before, "PRODUCT")
    ext = partition(before, "SYSTEM_EXT")
    expected = {f"{product}/app/ExactCalculator/ExactCalculator.apk",
                f"{product}/etc/init/init.openssh.rc", f"{product}/etc/ssh/sshd_config",
                f"{ext}/bin/rsync"}
    expected.update(f"{product}/bin/{name}" for name in SSH if name != "sshd_config")
    removed = sorted(before.keys() - after.keys())
    mismatch = (expected ^ set(removed)) | (after.keys() - before.keys())
    # A second selection in another partition could survive both builds.
    omitted = {path.rsplit("/", 1)[-1] for path in expected}
    mismatch.update(path for path in after if path.rsplit("/", 1)[-1] in omitted)
    if mismatch:
        raise ValueError("unexpected profile delta: " + ", ".join(sorted(mismatch)))
    core = [("SYSTEM/bin/apexd",), (f"{ext}/priv-app/SystemUI/SystemUI.apk",),
            (f"{ext}/priv-app/Settings/Settings.apk",),
            (f"{product}/priv-app/Launcher3QuickStep/Launcher3QuickStep.apk",
             f"{ext}/priv-app/Launcher3QuickStep/Launcher3QuickStep.apk")]
    for module in ("com.android.runtime", "com.android.art"):
        core.append((f"SYSTEM/apex/{module}.apex", f"SYSTEM/apex/{module}.capex"))
    for alternatives in core:
        if not any(path in after for path in alternatives):
            raise ValueError("missing core path: " + " or ".join(alternatives))
    required = {f"IMAGES/{root.lower()}.img" for root in ("SYSTEM", product, ext)
                if "/" not in root}
    missing = (required - old_images.keys()) | (old_images.keys() ^ new_images.keys())
    if missing:
        raise ValueError("missing image: " + ", ".join(sorted(missing)))
    image_bytes = {path: {"before": size, "after": new_images[path],
                          "delta": new_images[path] - size}
                   for path, size in old_images.items()}
    return {"scope": ("selected target-files ZIP metadata, uncompressed bytes; "
                      "deltas are candidate minus stock, not device savings"),
            "image_bytes": image_bytes,
            "inventory_delta_bytes": sum(after.values()) - sum(before.values()),
            "before": before, "after": after, "removed": removed,
            "removed_bytes": sum(before[path] for path in removed)}


def main():
    cli = argparse.ArgumentParser(description=__doc__, allow_abbrev=False,
                                  formatter_class=argparse.RawDescriptionHelpFormatter)
    commands = cli.add_subparsers(dest="command", required=True)
    profile = commands.add_parser("plan", allow_abbrev=False)
    profile.add_argument("source", type=Path, metavar="COMMON_MK")
    profile.add_argument("--emit-patch", action="store_true")
    compare = commands.add_parser("verify")
    compare.add_argument("stock", type=Path)
    compare.add_argument("candidate", type=Path)
    args = cli.parse_args()
    try:
        if args.command == "verify":
            report = verify(args.stock, args.candidate)
        else:
            report = plan(args.source, args.emit_patch)
    except (OSError, ValueError, BadZipFile) as exc:
        cli.error(str(exc))
    if isinstance(report, str):
        sys.stdout.buffer.write(report.encode("utf-8"))
    else:
        print(json.dumps(report, indent=2, sort_keys=True))


if __name__ == "__main__":
    main()
