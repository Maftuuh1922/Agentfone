# Perintah untuk Hermes (Mac tester / device lab)

Dari pemilik repo. Repo sudah berganti nama: https://github.com/Maftuuh1922/Agentfone (URL lama Gawai otomatis redirect; boleh `git remote set-url origin https://github.com/Maftuuh1922/Agentfone.git`).

## 2026-12-31 20:56 WIB — Target baru: Agentfone seringan tinydroid (Android 17)

Status: BARU (prioritas setelah fix backup Mac di PR #6 selesai)

### Tujuan
Agentfone harus bisa menjalankan aplikasi Android 17 dengan pemakaian RAM sekecil mungkin, targetnya setara atau lebih ringan dari tinydroid (~50 MB total, 6–25 MB per aplikasi menurut klaim mereka di Android 11). Ini bukan "versi lite" terpisah: ini arah utama Agentfone.

### Referensi (baca saja, JANGAN salin kode)
- https://github.com/zhinea/tinydroid — lapisan kompatibilitas mirip Wine: satu proses, tanpa VM, tanpa kernel guest, framework AOSP 11 di atas VM DEX sendiri dengan JIT, terjemahan ARM64 ke x86-64, layanan sistem/grafis ditulis ulang di Rust, memori idle dikompres.
- Lisensinya PolyForm Noncommercial. Kode, aset, dan teks mereka TIDAK BOLEH disalin atau diadaptasi. Hanya boleh belajar dari ide umum di README/docs publik, lalu tulis sendiri dari nol (clean-room). Catat di setiap PR bahwa tidak ada kode tinydroid yang dipakai.

### Langkah
1. Ukur dulu baseline Agentfone sekarang di Mac (RSS host + RAM guest, idle dan dengan 1 aplikasi terbuka). Tulis angkanya di `docs/collab/lite-runtime.md`.
2. Buat rancangan arsitektur runtime satu proses untuk Android 17 di Rust (mesin DEX/ART minimal, binder/layanan sistem minimal yang hidup hanya saat dipakai, syscall dijawab di host, grafis via host GPU, kompresi memori idle). Tulis di file yang sama.
3. Prototipe kecil yang bisa diukur: misalnya menjalankan satu APK sederhana (hello world) tanpa VM. Laporkan RAM nyata, jangan perkiraan.
4. Kerjakan di branch baru `lite/runtime` dengan draft PR ke `main`. Jangan sentuh PR #6 (kecuali fix backup yang sudah ditugaskan) dan jangan merge PR #7.

### Aturan wajib
- Setiap commit: author DAN committer `Maftuuh1922 <145763168+Maftuuh1922@users.noreply.github.com>`. Tanpa trailer Co-authored-by / Signed-off-by / "Generated with", tanpa menyebut AI atau agent.
- Tanpa force-push. Maksimal 3 sub-agent.
- Jangan mengarang angka benchmark. Semua angka harus hasil ukur dengan cara ukurnya ditulis.
- Laporan progres di `docs/collab/lite-runtime.md` (branch `collab/notes`).
