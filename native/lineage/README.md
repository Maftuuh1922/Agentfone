# LineageOS 14.1 — uji Apple Virtualization.framework Intel

## Peluncur lokal Gawai Native
`open "$HOME/Applications/Gawai Native.app"` (berbeda dari Gawai.app SDK). Jendela tidak dibatasi waktu. ⌘1 Trebuchet, ⌘, Settings, ⌘[ Back, ⌘2 Wake, ⌘Q meminta sync dan shutdown, dengan fallback stop setelah 15 detik. Jangan menjalankan probe dengan disk yang sama saat aplikasi hidup. Jaringan dan folder bersama dimatikan. Jangan gunakan akun pribadi.

`sh bundle.sh` hanya untuk pemasangan awal lokal; membutuhkan ikon bundle SDK, ISO terverifikasi dan data-v1.img ext4 4 GiB di cache Lineage. Skrip menolak menimpa aplikasi. Mode terminal tetap dibatasi waktu. GW_LINEAGE_DATA=1 memasang data-v1.img sebagai vdb; GW_TEST_HOME=1 memilih Trebuchet melalui intent eksplisit saat resolver tampil, tanpa menyimpan pilihan default. Uji cold/warm: boot teramati 221,2/54,8 detik, marker /data/local/tmp/gawai-test-v1 tetap ada. Lihat launcher-verified.png dan settings-verified.png. Dialog telemetri diserahkan ke pengguna.

Target: cm-x86_64-14.1-r5-k419.iso, Android-x86 CM 14.1-r5 k419. [Rilis](https://www.android-x86.org/releases/releasenote-cm-x86-14-1-r5.html), [metadata FossHub](https://www.fosshub.com/Android-x86-old.html), [mirror OSDN IIJ](https://ftp.iij.ad.jp/pub/osdn.jp/android-x86/68670/). UI FossHub hanya mencantumkan checksum. TLS situs rilis kedaluwarsa saat diuji; tidak ada bypass TLS. SHA1 dari catatan rilis yang diberikan dan SHA256 dari FossHub dipatok di prepare.sh. Cache 0400 di `~/Library/Application Support/Gawai/native/lineage`. Jangan jalankan VM bila verifikasi gagal.

```sh
set -e
umask 077
w=$(mktemp -d "$TMPDIR/lineage.XXXXXXXX")
sh prepare.sh "$w"
sh build.sh "$w"
sh test.sh "$w"
python3 probe.py "$w" 900 live "SRC= DATA= SETUPWIZARD=0 HWACCEL=0"
```

Dua CPU, RAM 3 GiB, virtio-gpu 1024×768, konsol hvc0, hanya ISO virtio-blk baca-saja, tanpa NIC dan tanpa berbagi direktori. Batas 900 detik ditambah waktu penghentian. `probe.py` menyimpan serial, log host dan framebuffer guest melalui serial (bukan tangkapan desktop) di subdirektori baru. Tidak ada perubahan pada aplikasi atau SDK.

## Uji 900 detik — 29 Desember 2026, 21:50:05 WIB

Satu boot, jendela 1184. Pada +230,1 detik dexopt Settings.apk; +368,4 detik layanan window tersedia; +423,9 detik pertama teramati sys.boot_completed=1, SurfaceFlinger dan zygote running, fokus android/com.android.internal.app.ResolverActivity. Frame +424,7 detik `chooser.png` (fb0) dan `chooser-window.png` (jendela VZ) menunjukkan pemilih Home Taskbar/Trebuchet. Bukan launcher. Log awal `longlive.log`; log lengkap di scratch `lineage.jCDwlwi2/longlive/timeline.log`.

Pilih Trebuchet → Just once secara manual bila pemilih Home muncul. Jangan menerima dialog izin atau persetujuan. Probe otomatis merekam launcher, membuka Settings, lalu mengirim HOME dan memeriksa fokus kembali. Bila pemilih Home muncul kembali, pilihan sementara perlu diulang. Frame berada pada subdirektori launcher/settings/returned sebagai fb.png. Klik desktop tidak diizinkan dalam sesi latar ini.

## Hasil awal 29 Desember 2026

ISO 732954624 byte dari OSDN JAIST (awalan) dan IIJ (sisa memakai ranges.py), kedua hash cocok sebelum ekstraksi dengan bsdtar. Jika transfer tunggal timeout, jalankan `python3 /path/ke/ranges.py` dari direktori kerja berisi download.part parsial lalu ulangi prepare.sh untuk verifikasi. Kernel 4.19.175, Android 7.1.2 userdebug, SELinux guest bawaan permissive, /data tmpfs. Tidak untuk penggunaan daring.

Default GBM/DRM: SurfaceFlinger SIGABRT `no suitable EGLConfig found`. HWACCEL=0 memakai Google SwiftShader, SurfaceFlinger dan zygote running. Capture jendela macOS gagal; frame.py mendekode /dev/graphics/fb0 1024x768 BGRX lewat hvc0. Dua frame diperiksa: animasi boot, bukan launcher. Lihat boot.png dan boot-earlier.png (run berbeda). Pada uji 155 detik, system_server masih menjalankan dexopt termasuk SystemUI; sys.boot_completed belum 1, layanan window belum ditemukan, input belum diuji. VM berhenti normal. Uji berikut perlu satu boot lebih panjang karena tmpfs mengulang dexopt tiap boot.