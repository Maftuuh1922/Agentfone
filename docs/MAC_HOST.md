# Mac Phone host

The Gawai Phone window is the Virtualization.framework app in
`native/lineage24/enforcing/devfix/preview.m`. SELinux stays enforcing. The
default guest stays offline.

## Build

```sh
./scripts/doctor.sh
./native/lineage24/enforcing/devfix/preview.sh
```

The app is compiled for both `x86_64` and `arm64`. Virtualization.framework
can boot the current x86_64 Android image only on an Intel Mac. On Apple
Silicon the app opens and refuses that guest. ARM guest boot is a separate
media path.

`--check-host` prints the host architecture and whether the Intel guest is
allowed. It does not start a VM.

## What the host changed for Build 8 follow-up

- Recents sends Option-Tab instead of Command-Tab.
- Scroll becomes a drag on the Android display. Volume stays behind the
  existing option.
- Wake sends Shift and a pointer nudge, not Space.
- Keep-awake and testing mode hold the Mac display and skip automatic pause.
- Serial output goes to a capped `serial.log` instead of an unbounded stdout
  flood.
- Closing the window requests guest stop and waits. USB transfer blocks close.
- Settings show session disk size and free Mac space. Backup, restore, and
  reset keep the previous disk beside the session.
- Diagnostics can save a screenshot and a filtered serial excerpt.
- Explicit paste types Mac clipboard text into Android. One chosen file can
  go to the read-only USB disk.
- virtio-sound output and a memory balloon are attached. Guest support still
  needs a Mac boot.
- Distribution signing uses `scripts/notarize-macos.sh` when a Developer ID
  identity is present. Ad-hoc builds are not notarized.

## Owner verification

Host tests cannot close the guest items. On the Intel Mac, use one session
id and one git revision, then follow the checklist in the Mac pull request
and `docs/VERIFY.md`.

Measure Files CPU with `scripts/measure_session.py` and
`scripts/measure_mac.py cpu`. Scan the serial log with
`scripts/measure_mac.py serial`.
