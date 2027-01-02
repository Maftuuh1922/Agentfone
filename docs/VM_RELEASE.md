# Publishing a VM image release

This note is for the owner. It does not publish anything.

The launcher downloads a signed manifest from the latest GitHub release:

- `vm-manifest.json`
- `vm-manifest.json.sig`

The matching public key is pinned in `runtime/src/vm.rs`. The private key stays off the repository.

## Prepare the media

Linux and Windows x86_64 use the virtio disks:

```sh
python3 -B native/lineage24/prepare_virtio_x86.py --download
```

That writes `vda.img`, `vdb.img`, `efi_vars.fd`, and `READY` under the media root `x86_64/` directory.

The Mac app uses the VZ files under the media root:

- `kernel`
- `preview5/seed.img`
- `preview5/driver.img`
- `preview5/phone-init-v1.img`
- `preview5/phone-vz-v3.iso`

Do not commit those images.

## Build the manifest

Create an Ed25519 key once and keep the private key offline:

```sh
openssl genpkey -algorithm Ed25519 -out vm-manifest.pem
```

Then build the release files from the prepared directories:

```sh
python3 -B scripts/build_vm_manifest \
  --version lineage-24.0-20261217 \
  --base https://github.com/Maftuuh1922/Agentfone/releases/download/vm-lineage-24.0-20261217 \
  --key vm-manifest.pem \
  --out /tmp/agentfone-vm-release \
  --linux-x86-64 "$HOME/.local/share/gawai/native/lineage24" \
  --mac-x86-64 "$HOME/Library/Application Support/Gawai/native/lineage24"
```

The script writes each media file, or 2 GiB parts when a file is larger, plus the signed manifest. File names in the manifest match the paths the VM opens after install under `~/.agentfone/vm/<version>/`. `SHA256SUMS` is written by the launcher after the download checks out.

## Publish

Create a GitHub release and upload every file in the output directory, including the manifest and its signature. The launcher reads `releases/latest`.

After the release exists, `agentfone vm install` stores the files in `~/.agentfone/vm/<version>/` and starts the VM with `AGENTFONE_VM_IMAGE` set to that directory. APKs in `~/.agentfone/apps` are installed over ADB on `127.0.0.1`.
