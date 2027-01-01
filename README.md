# Agentfone · Native

Agentfone menjalankan LineageOS 24 (Android 17, x86_64) di Mac Intel lewat Apple Virtualization.framework. Antarmuka macOS memakai AppKit. Modul Rust menyiapkan media USB virtual untuk mengirim APK ke Android. Mesin ringan ada di [runtime](runtime/README.md).

**Mulai dari [kode utama Agentfone](native/lineage24/enforcing/devfix/preview.m)** untuk melihat cara aplikasi membuat mesin virtual, menampilkan layar ponsel, dan menangani input.

| Yang mau dilihat | Kode |
| --- | --- |
| Jendela, input, navigasi, jeda dan konfigurasi VM | [preview.m](native/lineage24/enforcing/devfix/preview.m) · [tes UI](native/lineage24/enforcing/devfix/test_phone_ui.m) |
| Pengiriman APK melalui USB baca-saja | [apk_disk.rs](native/lineage24/enforcing/devfix/apk_disk.rs) · [tes FAT](native/lineage24/enforcing/devfix/test_apk_disk.py) |
| Penyiapan dan pemeriksaan media | [phone_image.py](native/lineage24/enforcing/devfix/phone_image.py) · [vz_profile.py](native/lineage24/enforcing/devfix/vz_profile.py) · [preview.sh](native/lineage24/enforcing/devfix/preview.sh) |
| Pengujian lokasi | [GPS Test](native/lineage24/gps/Main.java) · [GPS Monitor](native/lineage24/gps/monitor/Main.java) · [GPS Drive](native/lineage24/gps/drive/Playback.java) |
| Pengukuran CPU dan memori | [lineage_metrics.py](scripts/lineage_metrics.py) |

## Menjalankan pemeriksaan tanpa menyalakan Android

Dari direktori utama di Mac dengan Python 3:

```sh
(cd scripts && python3 -B -m unittest test_lineage_metrics)
(cd native/lineage24/enforcing/devfix && python3 -B -m unittest test_preview test_phone_nodes test_trace test_readiness test_probe_status test_disk test_vz_profile)
```

## Batas build 8

- **Belum ada pemasang mandiri.** Untuk merakit aplikasi, `preview.sh` membutuhkan Clang dan Rust, direktori kerja `$HERMES_HOME/cache/scratch`, kernel, ISO, ramdisk yang sudah disesuaikan, driver, serta APK lokal dengan hash yang sesuai. Kloning kode saja belum cukup untuk boot.
- **Isolasi.** Android berjalan tanpa jaringan, ADB, atau folder bersama. Jalankan satu VM saja. Image, data pengguna, kunci, APK hasil build, dan log tidak disertakan.
- **Performa.** Android Files masih dapat memakai CPU tinggi. Ukur layar Home dan Files secara terpisah, bukan saat VM dijeda.
- **Navigasi.** Tombol aplikasi terakhir terkadang kembali ke Home. Tampilan daftar aplikasi dan mode layar terbagi masih perlu diuji.
- **GPS.** Ikuti [panduan pengujian lokasi](native/lineage24/gps/README.md). Keberhasilan instalasi tidak membuktikan aplikasi lain menerima koordinat.
