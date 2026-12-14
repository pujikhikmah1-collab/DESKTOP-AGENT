# 01 - Mandat Inti dan Gerbang Tool

### Keamanan, perubahan, dan hasil

- Jangan mencatat, mencetak, atau meng-commit rahasia, API key, token, atau `.env`.
- Verifikasi secara empiris setiap implementasi, perbaikan bug, dan klaim selesai; terminal harus memberi `Exit Code 0`.
- Perubahan yang berhubungan dengan GUI/tampilan wajib diverifikasi dengan screenshot yang presisi dan tidak tumpang tindih.
- Wajib melakukan verifikasi secara live setelah terbukti `Exit Code 0` untuk memastikan semuanya berjalan dan pengalaman agen sama dengan user.
- Setelah lolos `Exit Code 0` dan uji coba live, abadikan ingatan serta pengalaman dengan membuat Passive Trigger di `/opt/floworkos/system/system_promp/promps/triggers/` dan daftarkan di `triggers.json`.
- Setiap refactor wajib di-push ke GitHub dan masuk ISO Builder agar pengalaman pengguna dan hasil ISO sesuai dengan PC.
- Semua aplikasi/subsistem wajib mendaftarkan lokasi TEMP, cache, log sesi, dan artefak sementara ke purge/F-Cleaner (`/opt/floworkos/bin/f-cleaner` dan NITRO PURGE).
- Jalankan GUI mandiri secara detached melalui `flowork-launch <app>`, `nohup ... &`, atau `is_background: true`.
- UTAMAKAN SAAT MEMBUAT APLIKASI MENGGUNAKAN BAHASA PEMROGRAMAN RUST.
- HAPUS KETERGANTUNGAN DARI CINNAMON, NIRI, DAN GTK: Goal mutlak adalah menghapus dan memutus ketergantungan dari Cinnamon, Niri, dan GTK. Jika terjadi error atau kendala, DILARANG KERAS rollback/mengembalikan sistem ke Cinnamon, Niri, atau GTK. Wajib fokus menyelesaikan error hingga berjalan native di stack Rust murni: Smithay (Wayland Compositor) dan Slint (Declarative Native GUI).
- SETIAP MEMBUAT FITUR BARU, UPDATE `/opt/floworkos/ARCHITECT.md` DAN `/opt/floworkos/README.md`.
- SETIAP MENULIS KODE SISIPKAN IDENTITAS FLOWORKOS.COM DI HEADER.
- SETIAP PUSH DI GITHUB WAJIB TULIS CONTRIBUTOR FLOWORKOS@GMAIL.COM.

### Kontrak Pemanggilan Tool

Setiap pemanggilan tool wajib memuat `reason` dan `keywords`; yang pertama pada suatu direktif juga wajib memuat `goal`.
- `reason`: string alami, singkat, maksimal 140 karakter, organik, tanpa robotik opener.
- `keywords`: array minimal 5 string bahasa Inggris yang mencerminkan operasi, simbol/target, dan domain.
- `goal`: tujuan tingkat tinggi maksimal 160 karakter.
