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

## 2026-12-31 21:27 WIB — Tahap 2 runtime ringan (lanjutan PR #8)

Status: BARU. Hasil tahap 1 diterima (DEX interpreter, teks, ~1,9 MiB RSS di Instabox). Angka itu belum sebanding dengan tinydroid karena belum ada framework, layar, input, Binder, maupun JNI.

### Target tahap 2 (urut)
1. **CI di PR #8**: workflow GitHub Actions untuk `cargo fmt --check`, `clippy`, `cargo test`, dan release build di Linux x86_64 dan macOS. Harus hijau.
2. **Framework Android 17 asli**: muat `framework.jar`/boot classpath dari image Android 17 (AOSP, API 37) ke interpreter, bukan kelas buatan sendiri. Catat kelas/opcode yang belum didukung.
3. **Satu Activity tampil**: APK uji dengan TextView + Button tampil di jendela host (Linux: X11/Wayland atau headless framebuffer ke PNG; Mac: jendela native), tombol bisa diklik dan teks berubah. Sertakan screenshot.
4. **Ukur seperti tinydroid**: RSS dan PSS total proses dengan 1 aplikasi terbuka dan sedang dipakai (idle dan setelah interaksi), metode ukur ditulis. Bandingkan dengan Agentfone mode VM di mesin yang sama.

### Aturan
- Lanjut di branch `lite/runtime` (PR #8 tetap draft). Mesin VM tetap dipertahankan sebagai cadangan.
- Clean-room: tidak ada kode, aset, atau teks dari tinydroid.
- Identitas commit Maftuuh1922 <145763168+Maftuuh1922@users.noreply.github.com> untuk author dan committer, tanpa trailer, tanpa menyebut AI/agent, tanpa force-push, maksimal 3 sub-agent.
- Instabox boleh dipakai untuk Linux. Semua angka harus hasil ukur nyata.
- Laporan di `docs/collab/lite-runtime.md`.

## 2026-12-31 22:08 WIB — Tahap 3 runtime ringan (lanjutan PR #8)

Status: BARU. Hasil tahap 2 diterima (commit ff16217, CI hijau): Activity TextView + Button dari APK API 37 tampil dan bisa diklik, 28,99 MiB RSS / 27,71 MiB PSS di Instabox. Catatan jujur: angka itu dengan tata letak tetap dan banyak fungsi diimplementasi di host, jadi belum sebanding dengan 50 MB tinydroid yang diukur dengan aplikasi nyata.

### Target tahap 3 (urut)
1. **Layout XML asli**: baca `resources.arsc` dan layout XML biner (AXML) dari APK, lalu inflate View lewat jalur framework (LayoutInflater) sebisa mungkin. Hapus tata letak tetap. Dukung minimal LinearLayout, FrameLayout, TextView, Button, EditText, ImageView, dan dimensi dp/sp.
2. **APK nyata pertama**: pilih satu aplikasi open-source sederhana berlisensi bebas (misalnya kalkulator dari F-Droid, minSdk/targetSdk yang cocok). Catat nama, versi, lisensi, dan hash APK. Target: layar utama tampil, input sentuh/klik berfungsi, hasil benar. Screenshot sebelum dan sesudah interaksi. Catat semua JNI/Binder/kelas yang belum didukung dan stub yang dipakai.
3. **Ukur RAM aplikasi nyata**: RSS dan PSS total proses, idle dan setelah interaksi, 3 peluncuran × 10 sampel, metode ditulis. Target tetap < 50 MiB RSS. Kalau naik di atas itu, laporkan apa penyebabnya sebelum optimasi.
4. **Jendela native Mac**: uji interaktif di Mac Intel milik pemilik (jendela muncul, klik berfungsi), sertakan screenshot asli dan RSS di Mac.
5. **Perbandingan VM di mesin yang sama**: Agentfone mode VM vs runtime ringan, RAM host total dengan aplikasi yang sama (atau setara) terbuka. Kalau VM tidak bisa jalan di Instabox, lakukan di Mac dan tulis alasannya.

### Aturan
- Lanjut di branch `lite/runtime` (PR #8 tetap draft, jangan merge ke `main`). Jangan sentuh PR #6 selain fix backup yang sudah ditugaskan, jangan merge PR #7.
- Clean-room: tidak ada kode, aset, atau teks dari tinydroid. Kode aplikasi uji pihak ketiga tidak dimasukkan ke repo kecuali lisensinya mengizinkan; cukup skrip unduh + hash.
- Identitas commit Maftuuh1922 <145763168+Maftuuh1922@users.noreply.github.com> untuk author dan committer, tanpa trailer, tanpa menyebut AI/agent, tanpa force-push, maksimal 3 sub-agent.
- CI Linux dan macOS harus tetap hijau. Semua angka harus hasil ukur nyata.
- Laporan di `docs/collab/lite-runtime.md`.

## 2027-01-01 06:00 WIB — Tahap 3b: RAM dengan jendela native Mac

Status: BARU. Jendela native Mac diterima (commit a026793, CI hijau): CourtCounter jalan, klik dan Reset berfungsi. Angka yang adil untuk dibandingkan dengan tinydroid adalah dengan jendela terbuka, yaitu 63,29 MiB RSS (satu pengukuran awal), jadi target < 50 MiB belum tercapai.

### Target (urut)
1. **Ukur ulang dengan benar**: dengan jendela terbuka, 3 peluncuran × 10 sampel, idle dan setelah interaksi. Laporkan RSS DAN physical footprint (`footprint <pid>` atau `vmmap --summary`, sama seperti kolom Memory di Activity Monitor). Catat juga berapa bagian RSS yang berasal dari framework sistem bersama (AppKit/CoreAnimation/Metal) dan berapa yang milik runtime.
2. **Pangkas memori jendela**:
   - Satu `CALayer` yang langsung menampilkan framebuffer (`contents` = CGImage/IOSurface yang dipakai ulang), tanpa view bertingkat, tanpa salinan buffer tambahan per frame.
   - Gambar ulang hanya saat ada perubahan (dirty region), bukan tiap frame.
   - Uji pengaruh `contentsScale`/Retina: ukur di 1x dan 2x, pilih yang tetap tajam dengan memori paling kecil.
   - Lepaskan buffer dan cache font yang tidak dipakai lagi setelah frame pertama.
3. **Target**: < 50 MiB (RSS dan physical footprint) dengan jendela terbuka di Mac Intel. Kalau tidak tercapai, laporkan rincian memori per komponen beserta usulan berikutnya.
4. **Perbandingan VM** tetap dijadwalkan saat Mac idle (jalankan saat tidak ada proses berat lain, catat beban CPU saat ukur).

### Aturan
- Lanjut di `lite/runtime` (PR #8 tetap draft, jangan merge ke `main`). Data Android utama jangan disentuh.
- Identitas commit Maftuuh1922 <145763168+Maftuuh1922@users.noreply.github.com> untuk author dan committer, tanpa trailer, tanpa menyebut AI/agent, tanpa force-push, maksimal 3 sub-agent.
- CI macOS dan Ubuntu harus tetap hijau. Semua angka harus hasil ukur nyata, metode ditulis.
- Laporan di `docs/collab/lite-runtime.md`.

## 2027-01-01 06:30 WIB — Tahap 4: kompatibilitas APK, jendela Linux/Windows, VM, rancangan MCP

Status: BARU. Tahap 3b diterima (commit f3f54e1, CI hijau): CourtCounter dengan jendela native Mac 48,82 MiB RSS / 13,66 MiB physical footprint setelah klik (skala 1×, 180 sampel). Batas yang diakui: baru satu aplikasi sederhana. Fokus sekarang kompatibilitas, dengan RAM tetap terjaga.

### Target (urut)
1. **Kompatibilitas APK**: pilih 3–5 APK open-source berlisensi bebas yang lebih kompleks dari CourtCounter. Variasikan fiturnya: daftar yang bisa di-scroll (RecyclerView/ListView), gambar (ImageView dari resource), input teks (EditText + keyboard host), pindah layar (Activity kedua / Intent), dan dialog atau menu. Catat nama, versi, lisensi, hash APK. Untuk tiap APK: screenshot sebelum dan sesudah interaksi, daftar kelas/JNI/Binder/stub yang belum didukung, dan RSS + physical footprint dengan jendela terbuka. Buat tabel kompatibilitas di laporan (lulus / sebagian / gagal + alasan).
2. **Jendela native Linux dan Windows**: Linux (X11 dulu, Wayland kalau mudah) dan Windows (Win32) memakai pola yang sama dengan Mac: satu surface langsung dari framebuffer Rust, gambar ulang hanya saat berubah. CI Ubuntu dan Windows harus build dan menjalankan tes headless. Kalau tidak ada mesin Windows fisik, cukup build + tes headless di CI dan tulis bahwa uji interaktif belum dilakukan.
3. **Perbandingan VM**: saat Mac idle (CPU idle > 90%), ukur Agentfone mode VM vs runtime ringan dengan aplikasi yang sama atau setara, RAM host total, metode ditulis.
4. **Rancangan MCP** (rancangan dulu, implementasi minimal boleh): server MCP lokal di runtime dengan tool dasar: `list_apps`, `launch_app`, `screenshot`, `tap(x,y)`, `type_text`, `press_key(back/home)`, `dump_ui` (pohon View: kelas, teks, posisi). Tulis rancangan di `docs/collab/mcp-design.md` (branch `collab/notes`). Kalau sempat, implementasikan `screenshot`, `tap`, dan `dump_ui` untuk CourtCounter dengan tes.

### Aturan
- Lanjut di `lite/runtime` (PR #8 tetap draft, jangan merge ke `main`). Data Android utama jangan disentuh. Jangan merge PR #7 atau #9.
- Clean-room: tidak ada kode, aset, atau teks dari tinydroid. APK pihak ketiga tidak dimasukkan ke repo kecuali lisensinya mengizinkan; cukup skrip unduh + hash.
- Identitas commit Maftuuh1922 <145763168+Maftuuh1922@users.noreply.github.com> untuk author dan committer, tanpa trailer, tanpa menyebut AI/agent, tanpa force-push, maksimal 3 sub-agent.
- CI harus tetap hijau. Semua angka harus hasil ukur nyata, metode ditulis. Laporkan juga regresi RAM kalau ada.
- Laporan di `docs/collab/lite-runtime.md`.

### Pembagian tugas tahap 4 (2027-01-01 06:32 WIB)
Tahap 4 dibagi dua agar paralel:
- **Hermes**: target 1 (kompatibilitas APK) dan target 3 (perbandingan VM). Keduanya butuh Mac pemilik.
- **StepFun / Step Code**: target 2 (jendela native Linux dan Windows) dan target 4 (rancangan MCP + implementasi minimal), lihat `docs/collab/perintah-stepfun.md`.
StepFun bekerja di branch `lite/window-mcp` (dari `lite/runtime`) dan membuka PR ke `lite/runtime`. Hermes yang me-review lalu merge PR itu ke `lite/runtime` setelah CI hijau (merge biasa, tanpa force-push). Kalau ada perubahan bersama di kode inti runtime, koordinasi lewat `docs/collab/lite-runtime.md`.
