# Guest media

Gawai Phone does not redistribute Android images. A boot needs files that you
prepare on the Mac and keep under Application Support.

## Allowed source

The pinned upstream live image is the unofficial LineageOS 24.0 Generic x86_64
build:

- Project: `https://github.com/IzumiSenaSora/Generic_X86_64`
- Tag: `lineage-24.0-20261122-UNOFFICIAL-0xCAFEBABE-Generic_x86_64-live`
- Combined ISO SHA-256: `7480ef70a3f424082538abe5fc9ef5fd63d9a0e5659c7788e5bf7750f6adb75d`
- Kernel SHA-256: `4a34545b753ed120acbcbedf3004aa8939512856cc3c1f1f0cf52de01f1aea1b`

Review that project's license and your right to download the assets before
running `python3 native/lineage24/prepare.py --download`.

## ARM64 source

The pinned ARM64 guest is LineageOS 24 `virtio_arm64only`:

- Project: `https://github.com/jqssun/android-lineage-qemu`
- Tag: `v2026.12.17`
- UTM zip SHA-256: `0368b4352f31998647d48e1ddb6a907ac455fa4167751993f562070e669791a4`
- Boot image SHA-256: `60af91e7802d69d277dc53becc9f408e675f7f24c2c51e676f9954ebf9bcf445`

Fetch with `python3 native/lineage24/prepare_arm64.py --download`. Details:
[ARM64.md](ARM64.md).

## Local layout

Default root, overridable with `GW_MEDIA_ROOT`:

```
~/Library/Application Support/Gawai/native/lineage24/
  live.iso
  kernel
  preview5/phone-vz-v2.iso  (intermediate / QEMU)
  preview5/phone-vz-v4.iso  (Intel Mac VZ)
  preview5/phone-init-v1.img
  preview5/driver.img
  preview5/seed.img
  preview5/phone-v1/data.img
```

For Intel VZ, `preview.sh` builds `finger.c` with Android NDK 28.2.13676358
(`ANDROID_NDK_HOME`, default `~/Library/Android/sdk/ndk/28.2.13676358`)
and macOS libcompression. The local v3 derivative changes one pinned EROFS
cluster in a private clone of v2. The original service, credentials, IDC and
SELinux policy are unchanged. Only the exact Apple USB digitizer is grabbed;
contact is a single direct finger with no pen or hover axes. Replacement
requires the expected executable, cluster and final ISO hashes. Do not
regenerate pins on failure. Existing v2 and QEMU media are untouched.

From `native/lineage24/enforcing/devfix`, test the event sequence with:

```sh
inc="$ANDROID_NDK_HOME/toolchains/llvm/prebuilt/darwin-x86_64/sysroot/usr/include/linux"
clang -Wall -Werror -idirafter "$inc" test_finger.c -o "$TMPDIR/test-finger" && "$TMPDIR/test-finger"
```

`preview.sh` refuses to boot-check unless the Phone ISO, ramdisk, driver, and
kernel match the compiled pins.

## Integrity

| File | Check |
| --- | --- |
| Upstream ISO | SHA-256 of the concatenated download parts |
| Phone ISO | 192 MiB part hashes in `vz_pins.h` |
| Kernel / ramdisk / driver | Whole-file SHA-256 in `preview.m` |
| GPS helper APKs | Build-time hashes in generated `gps_pins.h` |

Missing files must fail closed with the doctor script. Do not skip a hash
mismatch.

## Space

Expect about 3 GiB for the upstream ISO, about 3 GiB for the Phone ISO, 2 GiB
for the persistent data disk, plus scratch space for clones. Keep at least
12 GiB free before a first prepare.
