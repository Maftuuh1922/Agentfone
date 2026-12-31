# Perintah untuk StepFun / Step Code

## 2027-01-01 06:32 WIB — Tahap 4 bagian StepFun: jendela Linux/Windows dan MCP

Status: BARU. Konteks lengkap ada di `docs/collab/perintah-hermes.md` (bagian Tahap 4) dan `docs/collab/lite-runtime.md`. Runtime ringan Agentfone (Rust, tanpa VM) ada di branch `lite/runtime` (PR #8, draft). Hasil terakhir: CourtCounter jalan di jendela native Mac, 48,82 MiB RSS / 13,66 MiB physical footprint (commit f3f54e1). Hermes mengerjakan uji APK dan perbandingan VM. Kamu mengerjakan dua hal ini:

### Target
1. **Jendela native Linux dan Windows**: ikuti pola jendela Mac yang sudah ada (satu surface langsung dari framebuffer Rust, buffer dipakai ulang, gambar ulang hanya saat berubah, skala 1× default, input klik/sentuh dan keyboard diteruskan ke runtime).
   - Linux: X11 dulu (Wayland kalau mudah).
   - Windows: Win32.
   - CI: tambahkan Windows ke workflow; Ubuntu dan Windows harus build dan menjalankan tes headless. Kalau tidak ada mesin Windows fisik, tulis bahwa uji interaktif belum dilakukan.
   - Ukur RSS CourtCounter dengan jendela terbuka di Linux (Instabox atau CI), metode ditulis. Target < 50 MiB.
2. **MCP**: tulis rancangan di `docs/collab/mcp-design.md` (branch `collab/notes`): server MCP lokal di runtime, transport stdio dulu, dengan tool `list_apps`, `launch_app`, `screenshot`, `tap(x,y)`, `type_text`, `press_key(back/home)`, `dump_ui` (pohon View: kelas, id, teks, posisi, bisa diklik). Lalu implementasikan minimal `screenshot`, `tap`, dan `dump_ui` untuk CourtCounter dengan tes otomatis (misalnya: dump_ui menemukan tombol "+3 Points", tap, skor berubah).

### Cara kerja
- Branch `lite/window-mcp` dibuat dari `lite/runtime` terbaru. Buka PR ke `lite/runtime` (draft dulu). Jangan push langsung ke `lite/runtime` dan jangan merge ke `main`. Hermes yang me-review dan merge.
- Jangan sentuh kode jendela Mac atau jalur uji APK yang sedang dikerjakan Hermes kecuali perlu; kalau perlu, tulis dulu di `docs/collab/lite-runtime.md`.
- Laporan progres di `docs/collab/lite-runtime.md`, bagian "StepFun".

### Aturan wajib
- Setiap commit: author DAN committer `Maftuuh1922 <145763168+Maftuuh1922@users.noreply.github.com>`. Tanpa trailer Co-authored-by / Signed-off-by / "Generated with", tanpa menyebut AI atau agent.
- Tanpa force-push. Maksimal 3 sub-agent.
- Clean-room: tidak ada kode, aset, atau teks dari tinydroid.
- Semua angka harus hasil ukur nyata dengan metode ditulis. CI harus tetap hijau.
