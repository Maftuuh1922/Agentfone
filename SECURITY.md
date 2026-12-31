# Security

## Isolation defaults

Gawai Phone boots Android with:

- `androidboot.selinux=enforcing`
- no virtual network adapter
- no shared folders
- a read-only system ISO and driver disk
- a single-session lock on the persistent data disk
- SHA-256 checks of kernel, ramdisk, ISO parts, and driver image

Do not loosen those defaults to work around a bug.

## Reporting

Report suspected guest escape, host file overwrite, unexpected network access,
or media-integrity bypass privately to the repository owner. Include the Gawai
revision, Mac model, macOS version, and the serial log if you have one. Do not
attach personal userdata images.

## Signing

Local builds are ad-hoc signed (`codesign -s -`) so Virtualization.framework
will start. Ad-hoc signing is not Developer ID signing and is not notarization.
Distribution to other Macs needs an Apple Developer identity that the builder
supplies through `GW_CODESIGN_IDENTITY`. Private keys stay off git.
