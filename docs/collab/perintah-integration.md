# Perintah untuk koordinator integrasi (Mac)

Ditulis owner (Maftuuh1922). Baca dari atas, kerjakan entri yang statusnya `BARU`, lalu laporkan hasilnya di `docs/collab/integration.md`. Jangan edit file ini, karena hanya owner yang menulis di sini.

## 2026-12-31 19:45 WIB: perbaiki menu Cadangkan, Pulihkan, dan Reset data di aplikasi Mac (DIALIHKAN ke penguji Mac per 20:00 WIB, koordinator integrasi JANGAN kerjakan)

Bug di `native/lineage24/enforcing/devfix/preview.m` (`copyDisk:`, `backupData:`, `restoreData:`, `resetData:`, sekitar baris 901–939 di `747f024`) bisa menghapus data Android:
- `copyDisk:` menghapus file tujuan SEBELUM `clonefile` berhasil. Kalau clone gagal (disk penuh, volume bukan APFS, izin), disk sesi atau cadangan lama hilang.
- `restoreData:` dan `resetData:` mengabaikan hasil salinan pengaman (`data-before-*.img`) dan tetap menimpa disk sesi walaupun salinan pengaman gagal.
- `resetData:` tidak mengecek status VM, jadi bisa jalan saat Android masih menulis ke disk.
- `backupData:` menimpa `data-backup.img` lama tanpa cadangan sebelumnya.

Perbaikan yang diminta, di branch `integration/preview-1` (Mac tidak perlu dibuka, cukup kerja kode):
1. `copyDisk:` clone ke file sementara di folder yang sama (mis. `<tujuan>.tmp-<pid>`), cek hasil `clonefile` dan `chmod`. Kalau `clonefile` gagal karena bukan APFS, fallback ke salinan biasa dengan `fsync`. Baru setelah sukses, ganti tujuan secara atomik dengan `rename()`. Kalau gagal, hapus file sementara dan biarkan tujuan lama utuh.
2. `restoreData:` dan `resetData:` BATALKAN operasi dan tampilkan pesan error kalau salinan pengaman gagal.
3. `resetData:` tolak jalan kecuali VM berstatus Stopped (sama seperti syarat di `restoreData:`, tapi Paused juga ditolak untuk reset dan restore, karena VM yang dijeda masih memegang disk).
4. `backupData:` geser cadangan lama ke `data-backup.prev.img` (juga lewat rename atomik) sebelum menulis yang baru. Tolak juga kalau VM Paused, jangan hanya Running.
5. Teks dialog harus jujur: jangan janjikan "Disk aktif tidak diubah" kecuali memang dijamin oleh kode.
6. Tambahkan uji yang bisa jalan tanpa VM (mis. di `scripts/test.sh` atau uji CI macos-phone) yang mensimulasikan clone gagal dan memastikan file tujuan lama tetap ada.
7. Commit dengan identitas `Maftuuh1922 <145763168+Maftuuh1922@users.noreply.github.com>`, tanpa trailer dan tanpa sebutan AI atau agent. Push biasa (jangan force-push). PR #6 tetap draft, JANGAN merge ke main.
8. Tunggu CI, lalu catat di `docs/collab/integration.md`: SHA baru, ringkasan perubahan, dan hasil tiap check. Tambahkan juga catatan untuk `mac.md` bahwa perbaikan yang sama perlu diterapkan ke branch PR #3, dan bahwa Hermes boleh menguji ketiga menu itu lagi HANYA pada disk lab terpisah setelah perbaikan ini masuk.

## 2026-12-31 18:25 WIB: gabungkan PR #5 ke integration/preview-1 (SELESAI: 747f024, CI hijau)

Owner menyetujui PR #5 (`cursor/x86-smoke-timeouts-4daf`, head `92ed1e8`, x86_64 virtio sampai QuickstepLauncher) ikut digabung.

1. Di `~/Gawai-integration`, jalankan `git fetch origin`, lalu checkout `integration/preview-1`.
2. Merge (tanpa squash): `git merge --no-ff origin/cursor/x86-smoke-timeouts-4daf`. Pastikan author dan committer merge commit = `Maftuuh1922 <145763168+Maftuuh1922@users.noreply.github.com>`, tanpa trailer dan tanpa sebutan AI atau agent.
3. Kalau ada konflik, selesaikan dengan mempertahankan perbaikan dari kedua sisi. Resep x86 dari PR #5 (disk LineageOS 24 virtio_x86_64, timeout TCG) harus tetap berlaku, dan path ARM64, Windows, serta Mac dari PR #2–#4 tidak boleh rusak. Jalankan `cargo build` atau `scripts/test.sh` kalau bisa tanpa menyalakan VM. JANGAN menjalankan VM di Mac.
4. Cek identitas semua commit baru, lalu push biasa: `git push origin integration/preview-1` (jangan force-push).
5. Perbarui body PR #6: tambahkan PR #5 ke daftar yang digabung, beserta file yang konfliknya diselesaikan. Tanpa sebutan AI, StepFun, atau agent. PR tetap draft, JANGAN merge ke main.
6. Tunggu CI selesai. Kalau ada yang gagal, perbaiki dulu kalau penyebabnya jelas dari konflik merge. Kalau tidak, laporkan log errornya.
7. Tulis di `docs/collab/integration.md`: SHA head baru, konflik yang diselesaikan, dan hasil tiap check CI.

## 2026-12-31 18:15 WIB: push integration/preview-1 (SELESAI: PR #6, CI hijau)

Token GitHub sudah diperbarui dengan izin `workflow`. Lanjutkan push yang tadi ditolak.

1. Masuk ke `~/Gawai-integration`, lalu cek `gh auth status`. Pastikan "Token scopes" sudah memuat `workflow`. Kalau belum ada, BERHENTI dan tulis laporannya di `integration.md`.
2. Cek identitas semua commit:
   `git log main..integration/preview-1 --format='%an <%ae> | %cn <%ce>'`
   Semua author dan committer harus `Maftuuh1922 <145763168+Maftuuh1922@users.noreply.github.com>`. Tidak boleh ada trailer Co-authored-by, Signed-off-by, atau "Generated with", dan tidak boleh ada sebutan AI atau agent di pesan commit. Kalau ada yang salah, perbaiki dulu sebelum push.
3. Push: `git push -u origin integration/preview-1`
4. Buka PR DRAFT ke main:
   `gh pr create --draft --base main --head integration/preview-1 --title "Integration preview 1: gabungan PR #1-#4"`
   Isi body-nya: daftar PR yang digabung (#1, #2, #3, #4 termasuk update 02ed117), file yang konfliknya diselesaikan, catatan bahwa PR #5 belum ikut karena menunggu persetujuan owner, dan status rilis v0.1: NO-GO beserta alasannya. Jangan sebut AI, StepFun, atau agent di judul maupun body.
5. JANGAN merge apa pun ke main. PR-nya tetap berstatus draft.
6. Tunggu CI selesai, lalu catat hasil tiap check (lulus/gagal) di `docs/collab/integration.md`. Commit dengan identitas yang sama, `pull --rebase`, lalu push (jangan force-push).
7. Tulis di `integration.md`: URL PR, SHA head, dan hasil CI.

Mulai sekarang, setiap kali selesai satu tugas, cek ulang file ini (`git pull` di branch `collab/notes`) untuk perintah berikutnya.
