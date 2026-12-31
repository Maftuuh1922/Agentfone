# Phone Lite: compare two private builds

Use a disposable, phone-only source checkout. Keep the original product and
pinned Gawai media untouched. The shared makefile affects all inheriting products.
Keep stock if you need OpenSSH, rsync or ExactCalculator. No running guest is modified.

```sh
python3 -B tools/debloat/phone_lite.py plan "$VENDOR/config/common.mk"
python3 -B tools/debloat/phone_lite.py plan "$VENDOR/config/common.mk" --emit-patch > lite.patch
git -C "$VENDOR" apply --check "$PWD/lite.patch"
```

Review the patch before applying in the disposable tree only. Compare the
resulting file hash with `after_sha256` from plan. Use clean separate outputs
for stock and candidate, same manifest, product, architecture and variant.

```sh
python3 -B tools/debloat/phone_lite.py verify stock-target-files.zip lite-target-files.zip
python3 -B -m unittest discover -s tools/debloat
```

Use trusted build outputs. This compares selected ZIP member names and
uncompressed sizes, not content integrity. Report image bytes separately;
never add them to the file totals. Negative deltas do not establish lower
RAM or CPU. On a separate test disk verify enforcing boot, launcher, Settings,
Files, input, and package installation before considering a profile change.
