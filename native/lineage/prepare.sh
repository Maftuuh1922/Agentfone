#!/bin/sh
set -eu
umask 077
cd "${1:?private work dir}"
file=cm-x86_64-14.1-r5-k419.iso
cache="$HOME/Library/Application Support/Gawai/native/lineage"
mkdir -p "$cache"
check() {
 printf '%s  %s\n' 973050d4dc2d4addc14a7aa310926cbf98f76dae "$1" | shasum -a 1 -c - &&
 printf '%s  %s\n' 207b64bb107a985d658e3325bec82e694e62a69d636d7ab6516de5dea6b410f1 "$1" | shasum -a 256 -c -
}
if [ ! -e "$cache/$file" ]; then
 if [ -f download.part ]; then
   check download.part || exit 1
   chmod 400 download.part; mv -n download.part "$cache/$file"
 else
 for base in https://ftp.iij.ad.jp/pub/osdn.jp/android-x86/68670/; do
   printf 'Mirror: %s\n' "$base"
   if curl -fsS --proto '=https' --connect-timeout 15 --max-time 600 --max-filesize 750000000 -o download.part "$base$file" && check download.part; then
     chmod 400 download.part; mv -n download.part "$cache/$file"; break
   fi
 done
 fi
fi
check "$cache/$file" || exit 1
bsdtar -tf "$cache/$file"
for f in kernel initrd.img; do bsdtar -xOf "$cache/$file" "$f" > "$f"; test -s "$f"; done
file kernel initrd.img
