# Gawai — uji Hypervisor.framework pada Mac Intel

Syarat: `sysctl kern.hv_support` bernilai 1, Command Line Tools, Rust edisi 2021. Jalankan `cd ~/gawai/native && ./build.sh`. Bila shim rustup lambat, gunakan `RUSTC="$HOME/.rustup/toolchains/stable-x86_64-apple-darwin/bin/rustc" ./build.sh`.

Skrip mengompilasi `main.rs` dengan rustc --test tanpa Cargo, menandatangani hanya `probe` secara ad hoc dengan `com.apple.security.hypervisor`, memeriksa tanda tangan lalu menjalankan tes. FFI dan konstanta mengacu pada hv.h, hv_types.h, hv_arch_x86.h, hv_arch_vmx.h dan hv_vmx.h di Hypervisor.framework/Headers SDK macOS 15.2 lokal.

Tes membuat VM dan memetakan satu halaman 4096 byte RX pada alamat fisik tamu 0. Satu vCPU mode real menjalankan `MOV AX,0x1234; CPUID` dengan satu panggilan run_until (batas 10 juta tick Mach). CPUID memicu VM exit sebelum mengubah register. Tes memeriksa exit, RIP dan RAX serta hasil penghancuran vCPU, pelepasan pemetaan dan penghancuran VM. Exit lain membuat tes gagal, tanpa perulangan. Biarkan framework mengelola VMCS link pointer: penulisan field 0x2800 ditolak pada host uji.

## Hasil: tervalidasi untuk instruksi x86

Tes gagal dengan status register nol lalu lulus pada perangkat nyata: exit 0xa, RIP 3, RAX 0x1234. Ini bukan boot Android. Backend SDK tidak digunakan atau diganti.

## Uji kernel Android 11 melalui COM1

Jalankan `cd ~/gawai/native && RUSTC="$HOME/.cargo/bin/rustc" sh boot.sh`. Tes terpisah ini membaca kernel-ranchu dan ramdisk API 30 Google APIs x86_64 dari SDK lokal. RAM tamu 128 MiB, satu vCPU, tanpa disk pengguna. Tes memakai startup_32 dan membiarkan kernel beralih ke mode 64-bit. Hypervisor menangani register syscall, guest menangani page fault awal dan probe mengemulasi register revisi microcode tanpa mengubah host.

Tes berhenti setelah banner serial Linux 5.4.249-android11. Ini membuktikan eksekusi awal kernel, **bukan** proses init, tampilan Android, ADB atau performa aplikasi. Tidak ada perangkat penyimpanan, grafis, jaringan atau input pada tes ini. Profil CPU dan layout khusus image lokal, bukan VMM umum.

## Backend uji Virtualization.framework (tanpa QEMU)

`~/Applications/Gawai.app/Contents/MacOS/gawai --native-check` menjalankan diagnosis sekali selama sekitar 35 detik. Dari proyek bisa memakai `cargo run -- --native-check`. Jalur ini memakai Rust sebagai pengendali dan `native/vz.m` sebagai jembatan Objective-C ke Apple Virtualization.framework, bukan loop vCPU pada `boot.rs`. Keduanya terpisah dari mesin SDK yang dipakai GUI dan MCP.

Persyaratan: Mac Intel dengan virtualisasi, image lokal API 30 Google APIs x86_64 dan Android platform-tools termasuk `mke2fs`. RAM 1 GiB, 2 vCPU. Image system/vendor hanya dibaca. Metadata adalah salinan template SDK; `/data` ext4 menggunakan berkas sparse sementara 4 GiB. Tidak membuka disk pengguna, snapshot, maupun port ADB dari backend SDK. Pada boot Android penuh, DHCP mendapat IP tetapi TCP ADB belum terhubung. Akses keluar TCP berhasil hanya dalam uji kernel terpisah.

### Memisahkan kegagalan jaringan dan grafis

Dari `~/gawai/native`, jalankan berurutan:

- `sh nat.sh` (NDK x86_64 Android 30). Boot kernel-ranchu dengan tambahan init uji sementara, tanpa disk terpasang. Menguji DHCP, route dan koneksi TCP ke 1.1.1.1:443; bukan DNS, TLS, internet aplikasi atau boot Android. Kode 0 mensyaratkan marker TCP OK.
- `python3 -m unittest test_netcheck` lalu `python3 -u netcheck.py`. Boot Android dengan disk sementara. Hanya gunakan lease aktif MAC acak VM sendiri. Cek TCP 5555, status ADB dan shell; ping terpisah dalam shell. Kode 2 bila VM berhenti sebelum terhubung atau indikator tidak lengkap, 3 bila ADB belum device, 4 bila percobaan TCP habis. Periksa keluaran untuk membedakan kegagalan ping dan ADB.
- Pengujian lokal menunjukkan siklus berhenti berulang pada hwcomposer, SurfaceFlinger, zygote dan netd. Image API 30 ini tidak menyediakan hwcomposer.drm dan minigbm. Untuk eksperimen baru pilih paket guest x86_64 yang menyertakan composer DRM, mapper + allocator minigbm dan kernel VirtIO/VSOCK yang sesuai. Jangan memasangkan vendor lintas versi dengan system SDK. Verifikasi dengan shell, sys.boot_completed, fokus launcher dan uji input sebelum mengubah backend aplikasi.

 Tes ini tidak mengubah konfigurasi AVD dan tidak menyimpan instalasi APK.

Kode keluar: 0 = semua indikator tahap uji terlihat tanpa sinyal crash compositor; 1 = kesalahan peluncuran; 2 = sebagian indikator belum terlihat; 3 = `hwcomposer` mati karena sinyal. Kode 0 pun tidak membuktikan launcher, respons sentuh atau koneksi ADB. Log serial terbatas untuk pengembangan: `cd ~/gawai/native && sh vz.sh` (jangan membagikan log mentah tanpa pemeriksaan). Ketersediaan driver VirtIO GPU tidak menjamin kompatibilitas HAL grafis Ranchu. Jangan gunakan backend ini untuk pekerjaan sehari-hari hingga SurfaceFlinger stabil, ADB terhubung dan layar terverifikasi.
