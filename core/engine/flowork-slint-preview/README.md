# Flowork Slint Desktop Preview

Prototype desktop Flowork menggunakan Rust dan Slint 1.19.1. Aplikasi ini
berjalan sebagai jendela Wayland/X11 biasa; belum menjadi compositor dan belum
menggantikan Niri, Smithay, atau aplikasi GTK.

Jalankan dari root repository:

```sh
cargo run --manifest-path engine/flowork-slint-preview/Cargo.toml
```

Preview mencakup wallpaper lokal, panel atas, launcher aplikasi, File Manager
dengan tampilan grid/list/spatial dan area yang bisa di-scroll, pencarian,
multi-select, menu klik kanan, favorites, tags, preview berkas, dan operasi
Copy/Cut/Paste. Hasil launcher dapat dipilih dengan klik. Penghapusan permanen
meminta konfirmasi; konflik paste meminta pilihan. Ekstraksi ZIP, TAR, dan
TAR.GZ menggunakan parser lokal, menolak path traversal dan symlink, serta
menerapkan batas jumlah entri dan ukuran hasil ekstraksi. Arsip XZ/ZST belum
didukung untuk ekstraksi.

Kolom pencarian launcher selalu tampil di desktop dan bisa difokuskan dengan
`Ctrl+K`; tombol `Esc` membersihkan pencarian tanpa menyembunyikan kolomnya.
Tombol START membuka menu daya Restart/Shut Down dengan konfirmasi.
Panel atas menampilkan jendela aplikasi yang sedang terbuka dengan judul
maksimal 10 karakter. Klik nama untuk memfokuskan, klik tombol tutup atau klik
tengah untuk menutup aplikasi. Niri menjaga aplikasi eksternal tetap floating
dan menyisakan ruang atas agar panel desktop selalu terlihat.

Desktop Agent menyimpan riwayat secara lokal dan menyediakan inspeksi workspace
read-only; koneksi ke LLM eksternal belum tersedia. File yang dilampirkan hanya
dibaca sebagai preview terbatas, tidak dieksekusi. Launcher membaca aplikasi
dari berkas `.desktop` yang terpasang. Panel membaca konektivitas internet dari
NetworkManager setiap 15 detik, serta volume dan mute sink audio default melalui
`pactl`; slider dan tombol mute mengubah sink tersebut. Status baterai dibaca
dari sysfs. Nilai status yang tidak tersedia ditandai sebagai placeholder.
Jendela preview dan panelnya tetap dikelola oleh compositor yang sedang
digunakan.

Untuk paket desktop OTA, executable release disimpan di direktori proyek sebagai
`flowork-slint-preview` (bukan di `target/`, yang memang dikecualikan dari mirror).
Updater membuat snapshot file lama sebelum mengganti executable; rollback delta
terakhir dapat dilakukan dengan `flowork-update --rollback`.
