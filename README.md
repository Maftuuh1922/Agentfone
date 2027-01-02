<p align="center">
  <img src="assets/logo.jpg" alt="Agentfone logo" width="220">
</p>

<h1 align="center">Agentfone</h1>

A lightweight Android 17 phone for AI agents and Android developers, built with Rust.

Website: [agentfone-chi.vercel.app](https://agentfone-chi.vercel.app)

Formerly Gawai. Source, binaries, and paths in this tree still use the Gawai names.

[![License](https://img.shields.io/badge/license-Apache--2.0-blue)](LICENSE)
[![Platforms](https://img.shields.io/badge/platforms-Intel%20Mac-blue)](#supported-platforms)
[![Stars](https://img.shields.io/github/stars/Maftuuh1922/Agentfone?style=flat)](https://github.com/Maftuuh1922/Agentfone/stargazers)

**Status: preview / v0.1 not released yet.**

The lite runtime on this branch includes an MCP server. See [runtime](runtime/README.md).

If Agentfone looks useful, a star on GitHub helps other developers find it.

## Why Agentfone

Agentfone is a small host for LineageOS 24 (Android 17, x86_64), aimed at Android developers and at AI agents. The lite runtime MCP server is documented in [runtime](runtime/README.md).

On this `main` tree the working host is the Intel Mac app. It uses AppKit and Apple Virtualization.framework. A Rust module builds the read-only USB image used to send an APK into the guest. Mac, Windows, and Linux hosts for x86_64 and ARM64 are the project direction. They are not all present on `main`.

The guest stays offline by default: no network, no ADB, and no shared folder. A Git clone is not a complete installer. Guest images, keys, and built APKs are not stored in git.

## Two engines

Agentfone is being built as one phone with two engines:

- **VM engine** (on `main`): boots the full Android 17 system in a virtual machine. This is the Intel Mac app described below.
- **Lite runtime** (in progress, [PR #8](https://github.com/Maftuuh1922/Agentfone/pull/8), not on `main` yet): a Rust runtime that runs app code directly against the real Android 17 framework, without booting Android. In early prototype tests it runs a simple open-source APK at about 35 MiB RSS (Intel Mac, headless). It does not support Binder, JNI, GPU rendering, or general apps yet. On the `lite/runtime` branch, the runtime notes are in [runtime](runtime/README.md).

## Supported platforms

This table describes `main`. Other host ports are not in this tree.

| Host | Backend | What works on `main` |
| --- | --- | --- |
| Intel Mac | Virtualization.framework Phone app | The Phone app can be built and booted when the local media and toolchain are already prepared. A clone alone cannot boot. |
| Apple Silicon Mac | None in this tree | The current guest image is x86_64. This tree has no Apple Silicon boot path. |
| Linux x86_64 or aarch64 | None in this tree | Python unit tests can run. There is no QEMU host or smoke script on `main`. |
| Windows | None in this tree | There is no Windows host on `main`. |

## Quick start

Clone:

```sh
git clone https://github.com/Maftuuh1922/Agentfone.git
cd Agentfone
```

### macOS

Host checks that do not start Android, from the repository root, with Python 3:

```sh
(cd scripts && python3 -B -m unittest test_lineage_metrics)
(cd native/lineage24/enforcing/devfix && python3 -B -m unittest test_preview test_phone_nodes test_trace test_readiness test_probe_status test_disk test_vz_profile)
```

Building the Phone app is an Intel Mac step. [`preview.sh`](native/lineage24/enforcing/devfix/preview.sh) needs Clang, Rust, a scratch directory at `$HERMES_HOME/cache/scratch`, and local kernel, ISO, ramdisk, driver, and APK files with the expected hashes. It installs `Gawai Phone.app`. Those inputs are not in the repository.

Media fetch for the pinned LineageOS 24 live image is [`native/lineage24/prepare.py`](native/lineage24/prepare.py). The cache path is under `~/Library/Application Support/Gawai/`.

### Linux

The same Python unit tests above can run. This tree has no Linux guest boot command.

### Windows

This tree has no Windows build or boot command.

## What to read in the code

| Topic | Code |
| --- | --- |
| Window, input, navigation, pause, VM config | [preview.m](native/lineage24/enforcing/devfix/preview.m) · [UI test](native/lineage24/enforcing/devfix/test_phone_ui.m) |
| APK transfer over read-only USB | [apk_disk.rs](native/lineage24/enforcing/devfix/apk_disk.rs) · [FAT test](native/lineage24/enforcing/devfix/test_apk_disk.py) |
| Media preparation and checks | [phone_image.py](native/lineage24/enforcing/devfix/phone_image.py) · [vz_profile.py](native/lineage24/enforcing/devfix/vz_profile.py) · [preview.sh](native/lineage24/enforcing/devfix/preview.sh) |
| Location tests | [GPS Test](native/lineage24/gps/Main.java) · [GPS Monitor](native/lineage24/gps/monitor/Main.java) · [GPS Drive](native/lineage24/gps/drive/Playback.java) |
| CPU and memory measurement | [lineage_metrics.py](scripts/lineage_metrics.py) |

## Known limits

- There is no standalone installer. Cloning the repository is not enough to boot.
- The guest has no network, ADB, or shared folder. Run one VM at a time. Images, user data, keys, built APKs, and logs are not included.
- Android Files can still use a lot of CPU. Measure Home and Files separately, and not while the VM is paused.
- Recents can return to Home. The app list and split screen still need a device check.
- GPS helpers are separate test apps. See the [location test guide](native/lineage24/gps/README.md). A successful install does not prove that another app received coordinates.

## Contributing

Open an issue or a pull request against `main`.

- Keep the guest offline: no public ADB listener, no shared folder, and no virtual NIC on the default path.
- Do not commit kernels, ISOs, ramdisks, driver images, APKs, keystores, or personal paths.
- Say what you ran on a Mac and what still needs a boot.
- Host unit tests do not prove Android behavior.

## License

Agentfone is licensed under the [Apache License 2.0](LICENSE). Android images keep their own licenses and are not redistributed in this repository.
