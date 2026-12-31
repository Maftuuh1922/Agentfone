# Gawai · Android di macOS

**Mulai dari [Gawai Phone — native build 8](native/lineage24/enforcing/devfix/preview.m)**. Jalur ini menjalankan LineageOS 24 x86_64 di Apple Virtualization.framework pada Mac Intel. Antarmukanya memakai AppKit, sedangkan penulisan media USB virtual memakai Rust. Tidak memakai QEMU untuk jalur ini.

| Yang mau dilihat | Kode |
| --- | --- |
| Jendela, input, navigasi, jeda dan konfigurasi VM | [preview.m](native/lineage24/enforcing/devfix/preview.m) · [tes UI](native/lineage24/enforcing/devfix/test_phone_ui.m) |
| Pengiriman APK melalui USB baca-saja | [apk_disk.rs](native/lineage24/enforcing/devfix/apk_disk.rs) · [tes FAT](native/lineage24/enforcing/devfix/test_apk_disk.py) |
| Penyiapan dan pemeriksaan media | [phone_image.py](native/lineage24/enforcing/devfix/phone_image.py) · [vz_profile.py](native/lineage24/enforcing/devfix/vz_profile.py) · [preview.sh](native/lineage24/enforcing/devfix/preview.sh) |
| Pengujian lokasi | [GPS Test](native/lineage24/gps/Main.java) · [GPS Monitor](native/lineage24/gps/monitor/Main.java) · [GPS Drive](native/lineage24/gps/drive/Playback.java) |
| Pengukuran CPU dan memori | [lineage_metrics.py](scripts/lineage_metrics.py) |
| Jalur SDK terpisah: Rust, GUI dan MCP | [src/](src/) · [Cargo.toml](Cargo.toml) |

**Status: kode untuk ditinjau, bukan rilis siap pakai.** Phone masih offline. Beban CPU di Files, tampilan aplikasi terbaru dan penerimaan GPS lintas aplikasi masih perlu verifikasi atau perbaikan. Jangan jalankan dua VM sekaligus. Folder lain di `native/` mencakup eksperimen lama; hasilnya bukan bukti performa Phone.

Repo ini tidak menyertakan ISO, image disk, data Android, APK bertanda tangan, tangkapan layar, kunci atau log. `preview.sh` memerlukan artefak lokal dengan hash yang sesuai, toolchain macOS dan direktori kerja lokal; kloning repo saja belum cukup untuk boot. Skrip laboratorium dapat bergantung pada berkas hasil uji yang tidak disertakan. Ikon SDK dapat dibuat dengan `scripts/make_icon.py`.

Pemeriksaan tanpa memulai VM di Mac pengembangan:

```sh
cargo test --offline
(cd scripts && python3 -B -m unittest test_lineage_metrics)
(cd native/lineage24/enforcing/devfix && python3 -B -m unittest test_preview test_phone_nodes test_trace)
```

---

## Dokumentasi jalur SDK lama (bukan Gawai Phone)

**Gawai 0.1.0** · Produk [Muhammad Maftuh](https://github.com/muhammadmaftuh) © 2026 · bundle id `dev.muhammadmaftuh.gawai`

Gawai adalah aplikasi macOS native (Rust, **tanpa crate eksternal**) yang menampilkan Android di Mac Anda dalam jendela transparan tanpa kotak: hanya bodi ponsel, layar Android, dan pil ikon melayang. Di baliknya, Gawai mengemudikan **Android Emulator resmi dari Android SDK** dalam mode headless, lalu menambahkan jalur input cepat, kontrol sentuh/keyboard yang responsif, rotasi layar yang aman, dan **server MCP bawaan** agar asisten AI bisa mengoperasikan Android langsung.

> Tagline: *Android ringan di Mac Anda.*

**Uji native Mac Intel:** `~/Applications/Gawai.app/Contents/MacOS/gawai --native-check` menjalankan uji Android 11 terpisah tanpa QEMU menggunakan disk sementara. Lihat `native/README.md` untuk prasyarat, arti kode keluar dan batasannya. GUI dan MCP tetap memakai mesin SDK.

---

## Kenapa masih ada QEMU?

Karena **Android OS-nya** (kernel Linux, ART, SurfaceFlinger, HAL, system image) dijalankan oleh mesin emulator resmi Android SDK — `qemu-system-x86_64-headless` dengan akselerasi Hypervisor.framework. Menulis ulang Android OS dari nol bukan hal realistis untuk proyek ini.

Yang Gawai kerjakan adalah **lapisan host** di sekeliling mesin itu:

| Lapisan | Milik siapa | Isi |
|---|---|---|
| Android OS + kernel + ART | Google / AOSP (system image AVD) | Android 11 (API 30), x86_64 |
| Mesin emulasi | Android Emulator resmi (QEMU headless) | CPU virtualization, GPU, sensor, audio, jaringan |
| **Host, UI, input, rotasi, MCP** | **Gawai (Rust, proyek ini)** | Jendela AppKit via FFI, jalur input evdev, streaming frame gRPC `streamScreenshot` (tanpa PNG), fallback konsol adaptif, 15 tool MCP |

Jadi Gawai bukan "emulator baru pengganti QEMU"; Gawai adalah **pengalaman memakai Android di Mac** yang jauh lebih ringan dan fokus daripada membuka Android Studio.

---

## Perbandingan jujur dengan emulator lain

| | **Gawai** | Android Studio Emulator (GUI) | BlueStacks / Genymotion |
|---|---|---|---|
| Mesin | Emulator resmi SDK (headless QEMU), AVD yang sudah ada | Sama (resmi) | Mesin sendiri / VirtualBox |
| Ukuran host | **± 0,5 MB** (satu binary Rust) + app bundle < 1 MB | Ratusan MB – beberapa GB (IDE) | Ratusan MB – GB |
| UI | Jendela ponsel tanpa kotak ala iPhone Mirroring, pil ikon vektor | Jendela emulator dengan toolbar, panel samping | Jendela dengan sidebar iklan/fitur |
| Dependensi | SDK + AVD yang sudah terpasang; tanpa crate Rust eksternal | Android Studio + SDK | Installer besar, akun/iklan |
| MCP bawaan | **Ya, 15 tool** (stdio JSON-RPC) | Tidak | Tidak |
| Konsumsi RAM | Didominasi QEMU: ± 1,6–3,6 GB | Sama + IDE | Mirip |
| CPU host (idle) | QEMU ± 12–30% dengan GPU host; host Gawai ± 0,5% | Lebih tinggi (UI+IDE) | Mirip |
| Kontrol skrip/AI | MCP langsung, tanpa langkah UI | Lewat adb manual | Terbatas |

Catatan: angka RAM/CPU diukur di Mac ini (Intel i5-8250U, 8 core logis, 12 GB RAM, macOS 26.7) dan bisa berbeda tergantung beban host.

---

## Fitur

- **Jendela transparan tanpa kotak**: `NSWindow` transparan dengan `NSView` kustom; yang terlihat hanya siluet ponsel (bezel tipis tanpa kamera dan garis navigasi palsu) dan pil ikon putih melayang.
- **Enam tombol di pil ikon** (digambar sendiri sebagai vektor, bukan SF Symbol): Home, Kembali, Terakhir (Recents), Putar layar, Screenshot, Menu (Kontrol Keyboard, Tentang, Keluar).
- **Lampu status**: hijau = aktif, kuning = menyiapkan, merah = galat.
- **Ukuran menyesuaikan layar**: jendela 430×660 (minimum 380×560), dijepit ke `visibleFrame` layar dan diletakkan di tengah; ponsel selalu mempertahankan rasio Android (9:16 potret / 16:9 lanskap).
- **Mouse & sentuh responsif (streaming)**: scroll dua jari atau roda mouse = geser vertikal, klik = ketuk, seret = swipe, tahan ≥ 550 ms = tekan lama, dengan riak visual. Sentuhan **dialirkan langsung saat itu juga**: `TouchDown` dikirim begitu tombol mouse ditekan, `TouchMove` tiap ± 33 ms selama diseret, dan `TouchUp` saat dilepas — tidak ada gestur yang ditahan sampai mouse dilepas. Jadi menarik *notification shade*, menggulir daftar, atau drag-and-drop terasa mengikuti kursor.
- **Jalur input cepat evdev**: `adb shell` persisten + tulis event biner langsung ke `/dev/input/event2` (sentuh) dan `/dev/input/event13` (keyboard). Event sentuh ditulis ke evdev pada milidetik yang sama saat diproses (satu swipe 19 event selesai ± 0,6 dtk di tengah beban host berat). Bila adbd belum root atau perangkat belum siap, gestur jatuh ke `adb shell input` sintetis saat dilepas. Jalur cepat **dipanaskan di latar belakang** sejak aplikasi mulai, jadi input pertama tidak menunggu probe.
- **Keyboard**: ketik langsung ke jendela (huruf, angka, simbol ASCII, Backspace, Enter, Tab, Esc, tombol panah). Teks beruntun digabung menjadi satu batch.
- **Render GPU host**: emulator dijalankan dengan `-gpu host -feature -ForceSwiftshader` (GLES di GPU host/Metal, Vulkan di SwiftShader) — di Mac ini membuat latensi ketikan turun dari ± 0,4–0,9 detik menjadi ± 0,1 detik per tombol.
- **Streaming frame gRPC (frame-driven)**: Gawai menyalakan endpoint gRPC emulator lewat perintah konsol `grpc 8554` (tanpa restart) lalu membuka `streamScreenshot` dalam format RGBA8888 mentah (default 360×640, mengikuti orientasi). Frame dikirim **saat Android menggambar**, bukan di-polling, dan langsung menjadi `CGImage` lewat `CGDataProvider` — tanpa encode/decode PNG dan tanpa ImageIO. Klien HTTP/2 (h2c) + protobuf minimal ditulis sendiri di `src/grpc.rs` tanpa crate eksternal.
- **Tangkapan layar adaptif (fallback & MCP)**: bila gRPC tidak tersedia, UI memakai konsol `screenrecord screenshot` adaptif (± 22 fps aktif, ± 2,5 fps diam). Setelah frame gRPC pertama diterima, polling PNG berhenti hingga stream terputus. ⌘S meminta gambar saat diperlukan.
- **Rotasi aman**: putar 90° hanya jika layar benar-benar tegak (potret ↔ lanskap); aplikasi yang terkunci potret (mis. launcher) ditolak dengan pesan jelas dan layar dikembalikan tegak — tidak ada frame miring.
- **Snapshot cepat**: AVD memakai snapshot `default_boot` (launcher tegak bersih). Emulator dimulai dengan `-no-snapshot-save` agar snapshot bersih tidak tertimpa saat keluar.
- **Server MCP bawaan**: `gawai --mcp`, tanpa dependensi, mendukung protokol 2026 stateless dan handshake 2024-11-05…2025-11-25.

---

## Persyaratan

- macOS 11 atau lebih baru (x86_64 atau Apple Silicon dengan Rosetta untuk image x86_64).
- Android SDK di `~/Library/Android/sdk` (bisa diubah lewat `ANDROID_SDK_ROOT` / `ANDROID_HOME`) berisi:
  - `emulator/emulator`
  - `platform-tools/adb`
  - system image + AVD, default: **`Android_Ultra_Ringan`** (Android 11 / API 30, `google_apis`, x86_64, layar 540×960 @ 240 dpi, 2 vCPU, permintaan RAM 1536 MB; SDK dapat menaikkannya ke 2048 MB).
  - AVD lain bisa dipakai lewat `--avd NAMA` atau env `GAWAI_AVD` (mis. `Android_Ringan`: Android 13, 720×1280, Play Store).

---

## Build & pasang

```bash
cd ~/gawai

# 1) Uji & analisis statis
export PATH="$HOME/.cargo/bin:$PATH"
cargo test          # 24 tes
cargo clippy -- -D warnings

# 2) Bangun app bundle + ikon, pasang ke ~/Applications/Gawai.app
./scripts/bundle_app.sh

# 3) Pasang CLI ke ~/.local/bin
cp target/release/gawai ~/.local/bin/gawai

# 4) Jalankan
open -n -a Gawai
# atau: gawai          (membuka jendela GUI)
# atau: gawai --check  (diagnosa SDK/AVD/emulator)
```

Berkas penting:

| Berkas | Fungsi |
|---|---|
| `src/main.rs` | CLI: GUI, `--mcp`, `--check`, `--version`, `--help` |
| `src/engine.rs` | Mesin: cari SDK/AVD, spawn/attach emulator, konsol, aktifkan gRPC + thread stream, tangkapan layar adaptif, input cepat evdev + worker, rotasi |
| `src/grpc.rs` | Klien HTTP/2 (h2c) + protobuf minimal untuk `streamScreenshot` (frame RGBA8888 mentah) |
| `src/gui/mod.rs`, `src/gui/callbacks.rs`, `src/gui/objc.rs` | UI AppKit native lewat FFI: jendela transparan, layar ponsel, pil ikon, menu, dialog |
| `src/mcp.rs` | Server MCP stdio + 15 tool |
| `src/json.rs` | Parser/penulis JSON minimal |
| `scripts/make_icon.py` | Ikon prosedural (kotak hijau + kepala robot Android putih) → `assets/AppIcon.icns` |
| `scripts/bundle_app.sh` | Build release, rakit `Gawai.app`, ad-hoc codesign |
| `assets/AppIcon.icns`, `assets/AppIcon-1024.png` | Ikon aplikasi & pratinjau |

---

## Pemakaian jendela

| Aksi | Efek |
|---|---|
| Klik di layar | Ketuk |
| Seret | Geser / swipe |
| Tahan (≥ 550 ms) | Tekan lama |
| Mengetik | Teks masuk ke kolom yang difokuskan di Android |
| ⌘R | Putar layar (potret ↔ lanskap) |
| ⌘S | Simpan screenshot PNG |
| ⌘[ | Kembali |
| ⌘⇧H | Home |
| Esc | Kembali |
| Seret latar transparan | Pindahkan jendela |
| Sudut/tepi jendela | Ubah ukuran (minimum 380×560; ponsel ikut menskalakan) |

Pil ikon di kanan ponsel (atas → bawah): **Home**, **Kembali**, **Terakhir**, **Putar**, **Screenshot**, **Kamera/Menu** — klik ikon terakhir untuk menu **Kontrol Keyboard…**, **Tentang Gawai**, dan **Keluar**.

Emulator yang dipakai:

- Bila emulator sudah berjalan di port konsol **5554**, Gawai memeriksa nama AVD lalu **menempel** hanya jika cocok dan tidak mematikannya saat ditutup.
- Bila belum ada, Gawai **menyalakan emulator headless sendiri** (log: `~/Library/Logs/gawai.log`) dan mematikannya dengan rapi saat jendela ditutup / sesi MCP berakhir.

---

## MCP (Model Context Protocol)

Gawai punya server MCP bawaan lewat stdio:

```bash
gawai --mcp [--avd NAMA]
```

Contoh pendaftaran di `~/.config/opencode/opencode.json`:

```json
{
  "mcp": {
    "servers": {
      "gawai": {
        "type": "local",
        "command": ["/Users/YOUR_USERNAME/.local/bin/gawai", "--mcp"]
      }
    }
  }
}
```

Tool yang tersedia (11):

| Tool | Kegunaan |
|---|---|
| `status` | Info AVD, mode (milik sendiri vs menempel), orientasi, ukuran layar logis, foreground, jalur input |
| `screenshot` | Kirim PNG layar saat ini (image block + metadata); opsional simpan ke `path` |
| `tap` | Ketuk di `(x, y)` dalam piksel logis orientasi saat ini |
| `swipe` | Geser `(x1,y1) → (x2,y2)` dengan durasi |
| `long_press` | Tekan lama di `(x, y)` |
| `text` | Ketik teks ASCII (spasi, Tab, Enter, Backspace; `submit: true` untuk Enter di akhir) |
| `key` | Tombol bernama (`home`, `back`, `recents`, `enter`, `backspace`, `tab`, `escape`, `up/down/left/right`, `volume_up`, `volume_down`, `mute`, `power`, `search`, `menu`, `camera`) atau keycode Android 0–400 |
| `rotate` | Putar potret ↔ lanskap dengan jaminan layar tetap tegak; error jelas bila aplikasi terkunci potret |
| `launch_app` | Jalankan aplikasi berdasarkan package name |
| `list_apps` | Daftar package terpasang (opsional `include_system: true`) |
| `ui_hierarchy` | Dump XML hierarki UI via `uiautomator` untuk mencari koordinat/tombol |
| `device_info` | API, ABI, RAM Android dan antarmuka jaringan (bukan bukti internet aktif) |
| `wait_for_app` | Tunggu fokus `package`, `timeout_ms` 100–30000; verifikasi dengan screenshot |
| `app_performance` | Statistik frame Android `gfxinfo` untuk `package` tanpa reset; bukan FPS layar Mac |
| `install_apk` | Hanya nama `file` APK di direktori `GAWAI_APK_DIR`; `replace` opsional, default false |

Gunakan satu pengendali pada satu waktu. Buka Gawai.app lebih dulu agar sesi MCP tidak memiliki proses emulator. Hubungkan klien tepercaya lewat stdio, bukan port jaringan. File contoh: `gawai.mcp.example.json` (sesuaikan path absolut). Untuk mengizinkan instalasi, tambahkan variabel lingkungan `GAWAI_APK_DIR` pada konfigurasi server dengan path absolut folder khusus APK tepercaya. Jangan masukkan file rahasia. Tanpa variabel ini instalasi ditolak. Periksa layar sebelum dan sesudah tindakan. Untuk Flutter: `flutter run -d emulator-5554` dari direktori aplikasi setelah Android siap.

Alur yang disarankan: `status` → `screenshot` → aksi (`tap`/`swipe`/`text`/…) → `screenshot` untuk verifikasi.

Catatan kepemilikan proses: tool MCP pertama yang dipanggil akan menempel ke emulator di port 5554 atau menyalakan emulator baru; emulator yang dinyalakan oleh sesi MCP dimatikan rapi saat sesi berakhir, sedangkan emulator yang sudah berjalan dibiarkan hidup.

---

## Variabel lingkungan

| Variabel | Fungsi |
|---|---|
| `GAWAI_AVD` | Nama AVD default (setara `--avd`) |
| `GAWAI_DEBUG` | Tulis log debug input/tangkapan ke stderr |
| `GAWAI_GUI_CAPTURE` | Mode uji: simpan tampilan jendela ke PNG lalu keluar |
| `GAWAI_GUI_CAPTURE_TICKS` | Jumlah tick sebelum keluar di mode capture (default 24) |
| `GAWAI_SELFTEST` | Mode uji: ketik teks otomatis lewat jalur GUI setelah frame pertama |
| `GAWAI_SELFTEST_TOUCH` | Mode uji: tarik sentuh otomatis `"x0,y0,x1,y1"` (0–1, relatif layar) lewat jalur GUI: TouchDown → 16 TouchMove → TouchUp |
| `GAWAI_STREAM_MAX_SIDE` | Sisi terpanjang frame gRPC (default `640` → potret 360×640 / lanskap 640×360; rentang 160–1080). Lebih kecil = lebih ringan, lebih besar = lebih tajam |
| `ANDROID_SDK_ROOT` / `ANDROID_HOME` | Lokasi SDK Android (default `~/Library/Android/sdk`) |

---

## Catatan performa

Riset & pengukuran di Mac ini (Intel i5-8250U, 2 vCPU emulator, 540×960, emulator 37.3.10):

| Jalur ambil layar | Waktu / frame | Keterangan |
|---|---|---|
| `adb exec-out screencap -p` | ± 500 ms | Paling lambat (SurfaceFlinger + PNG + adb) |
| konsol `screenrecord screenshot` | 31–36 ms | PNG di sisi emulator, harus di-polling; ± 22 fps saat aktif |
| **gRPC `streamScreenshot` (Gawai)** | **frame-driven, ± 6–28 ms** | RGBA8888 mentah, langsung jadi `CGImage`; ± 36 fps di UI saat drag, first-change ± 0,11 dtk sejak sentuh |

Stream gRPC adalah jalur yang sama yang dipakai Android Studio untuk jendela *Running Devices*. Lebih cepat daripada `scrcpy`, yang harus meng-encode H.264 di dalam guest (memakai vCPU yang sama dengan renderer Android). Di Mac ini, gRPC 360×640 memberi **first-change ± 0,11 dtk** dibanding **± 0,22 dtk** dengan polling PNG konsol, dan menghilangkan encode/decode PNG di kedua sisi.

- **Render**: `swiftshader_indirect` (render CPU) membuat ketikan terasa berat (> 0,5 dtk/karakter) dan memakan CPU QEMU 50–150%. Dengan `-gpu host -feature -ForceSwiftshader`, latensi satu tombol turun ke ± 0,09 dtk dan burst 5 karakter selesai < 0,5 dtk.
- **Input**: `adb shell` per perintah di Mac ini memakan 0,5–1 dtk; karena itu Gawai memakai satu `adb shell` persisten + tulis evdev, dan memanaskan jalur ini di latar belakang.
- **Sentuh streaming**: drag/scroll tidak menunggu mouse dilepas. Uji tarik notification shade di build release: TouchDown → TouchUp 0,58 dtk untuk 19 event, tiap event ditulis ke evdev di milidetik yang sama, dan shade terbuka penuh (`mCurrentFocus=NotificationShade`). Mouse klik/drag di **layar Android** selalu diteruskan ke emulator; jendela Gawai hanya dipindah dengan menarik **bezel ponsel** atau bagian kosong pil ikon. Bila tombol mouse dilepas di luar jendela, sentuh otomatis dilepas agar layar tidak terus mengikuti kursor.
- **Bila animasi Android tetap terasa berat**: QEMU bisa mencapai 100–150% CPU saat membuka notification shade / animasi SystemUI (render Chrome/SystemUI di 2 vCPU), terutama bila host juga sibuk (load average > 5). Input sudah tiba di Android seketika; yang tertunda adalah render di dalam emulator. Tutup aplikasi host yang rakus CPU, kecilkan `GAWAI_STREAM_MAX_SIDE` bila perlu, atau tunggu animasi selesai.
- **Host**: binary Gawai ± 0,58 MB; RSS GUI ± 43–46 MB, CPU GUI ± 0,8% idle (± 16–25% saat animasi 36 fps); server MCP ± 3–4 MB. Sisanya adalah QEMU (± 1,6 GB RSS, ± 24–33% CPU idle, ± 140% saat animasi shade).

---

## Batasan

- Hanya macOS (AppKit via FFI). Tidak ada dukungan Linux/Windows.
- Memerlukan Android SDK + AVD yang sudah terpasang; Gawai tidak mengunduh system image.
- Satu emulator per port konsol 5554.
- Streaming frame gRPC memerlukan Android Emulator 37.x yang mendukung perintah konsol `grpc <port>`; bila tidak tersedia, Gawai otomatis jatuh ke tangkapan PNG konsol.
- Rotasi hanya untuk aplikasi yang mendukung rotasi; launcher AVD ini terkunci potret dan akan ditolak dengan pesan.
- Gawai tidak berafiliasi dengan Google; Android adalah merek dagang Google LLC.
- Proyek ini bukan emulator Android dari nol: mesin emulasi tetap Android Emulator resmi (QEMU headless).

---

## Lisensi & kredit

© 2026 Muhammad Maftuh. Lisensi MIT (lihat `Cargo.toml`). Dibangun dengan Rust `std` + FFI AppKit/Objective-C tanpa crate eksternal.