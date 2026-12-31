# Contributing to Gawai Phone

Thank you for helping. This repository is the native Mac host and the optional
Android GPS test apps. It is not a full Android tree and it does not ship guest
images.

## Ground rules

- Keep SELinux enforcing. Do not add `androidboot.selinux=permissive`, disable
  verified boot checks, or weaken isolation to make a test pass.
- Keep the default guest offline: no virtual NIC, no shared folders, no ADB
  listener on a public interface.
- Do not commit kernels, ISOs, ramdisks, driver images, APKs, keystores,
  provisioning profiles, or personal paths.
- Do not grant mock-location, USB install, or location permission automatically.
- Prefer a failing test over an untested claim. Host unit tests do not prove
  Android behaviour.

## Development setup

Linux is enough for the portable tests. Building and booting the Mac app needs
an Intel Mac, macOS 15 or later for USB APK transfer, Xcode clang, and Rust.

```sh
./scripts/test.sh
```

On Windows:

```powershell
.\scripts\test.ps1
```

On a Mac with the Android media already prepared:

```sh
./scripts/doctor.sh
./native/lineage24/enforcing/devfix/preview.sh
```

See [README.md](README.md) for media hashes, environment variables, and the
clean-install checklist.

## Tests

`./scripts/test.sh` runs every check that can run on the current OS:

- Python host-policy and measurement tests
- Java unit tests for GPS route, plan, and fix gating
- Rust USB image writer tests, using generated fixture APKs
- On macOS, AppKit UI tests and media-hash tests when the toolchain is present

A green CI run is not a release sign-off. Items that need a booted Android
guest stay marked unverified until someone records same-session evidence.

## Pull requests

1. Branch from `main`.
2. Keep commits logical: docs, build portability, host behaviour, tests.
3. Describe what you verified on hardware and what still needs a Mac boot.
4. Do not mix a guest-image change with an unrelated host UI change.

## Security reports

If you find a way to escape the guest, open a host port, or bypass the media
hash checks, report it privately to the repository owner before publishing
details.
