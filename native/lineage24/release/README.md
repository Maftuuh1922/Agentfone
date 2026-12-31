# V1 — preflight lokal saja

Mac Intel, Command Line Tools, Python 3.9+ dan Rust lokal. Jika perlu set `RUSTC` ke path compiler asli yang sudah terpasang (bukan shim pengunduh). Dari direktori `release/`:

```sh
python3 -B -m unittest -v test_gate
python3 -B gate.py              # dry run dalam memori
python3 -B gate.py --strict     # keputusan rilis, saat ini exit 2
python3 -B gate.py --stage      # opsional, buat source-dry-run.tar (0600) sekali
shasum -a 256 source-dry-run.tar
tar -tvf source-dry-run.tar
```

Exit 0 hanya berarti pemeriksaan lokal lulus; 1 kegagalan teknis, 2 pada `--strict` berarti rilis diblokir (argumen salah juga 2). Jangan unggah arsip. Hapus sendiri salinan lokal setelah diperiksa; file lama tidak ditimpa. Bandingkan SHA-256 hasil dry run dan arsip. Tidak ada jalur penerbitan.

`PINS` membatasi nama **dan isi** ke snapshot yang diperiksa. Jika berubah, tinjau diff, privasi, hak penggunaan, dependensi dan perilaku offline sebelum menyesuaikan pin satu per satu. Jangan regenerasi otomatis. Ini bukan pemindai rahasia umum. HANDOFF, cache, data, log, media, kunci, biner, alat release dan file lain tidak diambil. Referensi sesi lokal di test_run diganti fixture sintetis hanya pada salinan. USTAR diurutkan, metadata tetap; dua snapshot harus identik.

Gate menguji isi staging di direktori privat sementara: plist, sintaks shell, Python monitor/fokus, link runner tanpa menjalankannya, unit Cocoa input (perlu sesi GUI), unit Rust serta CLI verifier dengan input sintetis. Tidak menjalankan skrip shell proyek, mengakses cache ROM, menginstal atau menyalakan VM. Hasil bukan bukti boot, visual, performa, autentisitas ROM atau keamanan.

`BLOCKS` adalah veto manual untuk snapshot ini, bukan deteksi otomatis status legal/sertifikat. Jangan hapus tanpa keputusan pemilik dan bukti baru: lisensi sumber dan audit dependensi; izin publikasi terpisah; tetap tanpa ROM pihak ketiga; untuk aplikasi distribusi perlu signing dan notarisasi terverifikasi serta perbaikan enforcing tanpa melonggarkan kebijakan. Uji guest berikutnya memerlukan izin terpisah dan bukti satu sesi: layanan stabil, Home → Settings → Home, tampilan dan input nyata. Mode Lab permissive tidak memenuhi syarat.
