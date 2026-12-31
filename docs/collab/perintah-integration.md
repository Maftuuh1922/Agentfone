# Perintah untuk koordinator integrasi (Mac)

Ditulis owner (Maftuuh1922). Baca dari atas, kerjakan entri yang statusnya `BARU`, lalu laporkan hasilnya di `docs/collab/integration.md`. Jangan edit file ini, karena hanya owner yang menulis di sini.

## 2026-12-31 18:15 WIB: push integration/preview-1 (BARU)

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
