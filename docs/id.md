# Panduan tatadot

[README](../README.md) | [English](en.md)

## Instalasi

> **Catatan:** tatadot hanya pernah diuji langsung di Arch Linux. Binary siap pakai untuk distro Linux lain, macOS (`x86_64`, `aarch64`), dan Windows (`x86_64`) dibuild melalui GitHub Actions dan belum pernah diuji secara langsung di platform tersebut.

Anda dapat memasang binary siap pakai dari GitHub Releases (Linux dan macOS lewat `install.sh`, atau Windows lewat arsip `.zip`), atau build dari sumber. Untuk build dari sumber, siapkan Git, Rust 1.88 atau lebih baru beserta Cargo, dan terminal interaktif berukuran minimal 80 kolom kali 24 baris. Jalankan perintah berikut dari direktori utama kode sumber tatadot:

```sh
git --version
cargo --version
cargo install --locked --path .
tatadot --version
```

Cargo biasanya memasang binary di `$HOME/.cargo/bin`. Jika perintah `tatadot` belum ditemukan, jalankan `export PATH="$HOME/.cargo/bin:$PATH"` di Bash atau shell sejenis. Simpan baris itu di konfigurasi shell agar berlaku di sesi berikutnya. Jika memakai Make, `make install` memasang binary ke `$HOME/.local/bin` secara default. Untuk memilih direktori lain, gunakan misalnya `make install BINDIR="$HOME/bin"`. Anda juga bisa menjalankan `cargo build --release --locked` lalu membuka `./target/release/tatadot` dari direktori sumber.

## Letak file dan riwayat Git

- **Work tree** adalah direktori yang berisi file yang dibaca aplikasi. Contohnya direktori home, direktori konfigurasi Neovim, atau direktori terpisah untuk uji pemulihan.
- **Bare repository** menyimpan riwayat, branch, dan indeks Git yang dipakai untuk staging. Jika work tree-nya `$HOME`, opsi `-r .dotfiles` menempatkan bare repo di `$HOME/.dotfiles`.
- **Proyek** adalah pasangan work tree dan bare repo yang diberi nama di `config.toml`. Nama ini bersifat lokal dan bisa dipakai kembali di mesin lain.

Contoh perintah memakai sintaks shell seperti Bash. Ganti nama, email, path, dan URL contoh dengan nilai yang sesuai. Pilih alur di bawah berdasarkan letak file dan riwayat Git Anda saat ini.

## Mulai dari file yang belum dikelola Git

### Atur identitas Git

```sh
git config --global user.name "Nama Anda"
git config --global user.email "anda@example.com"
```

`init` dan `clone` memeriksa identitas Git. Jika identitas hanya ingin disimpan di bare repo baru, tambahkan `-n "Nama Anda" -e "anda@example.com"` ke perintah yang dipakai. Salah satu opsi bisa diberikan sendiri jika nilai lainnya sudah diatur. Nama dan email ini digunakan sebagai identitas penulis commit. Autentikasi ke remote menggunakan kunci SSH atau kredensial HTTPS.

### Buat dan buka proyek

```sh
tatadot init -r .dotfiles -p home-dotfiles "$HOME"
tatadot -p home-dotfiles
```

Direktori work tree harus sudah ada saat menjalankan `init`. Path relatif pada `-r` dihitung dari work tree. Pilih lokasi yang belum dipakai untuk bare repo. Jika `-b` tidak diberikan, `init` membuat nama branch berdasarkan perangkat, misalnya `linux-laptop`. Untuk memilih nama sendiri, tambahkan `-b laptop`. Jika argumen work tree dikosongkan, CLI menggunakan direktori saat ini.

Perintah singkat `tatadot -r .dotfiles "$HOME"` membuka bare repo yang sudah ada. Jika path belum ada dan opsi setup tidak disertakan, tatadot meminta konfirmasi untuk membuat repo. Gunakan `init` saat memang ingin membuat repo baru.

### Pilih file dan buat commit pertama

1. Di **File Manager** (`1`), pilih file seperti `.bashrc` dan tekan `Space`. File langsung masuk indeks Git dan siap di-commit. Pilih file satu per satu jika sebuah direktori berisi campuran pengaturan, cache, dan kredensial.
2. Buka **Working Directory** (`2`) dan periksa file yang sudah di-stage beserta diff-nya. Tekan `Enter` untuk fokus ke diff dan `Esc` untuk kembali. File yang belum dilacak bisa ditemukan lewat File Manager.
3. Tekan `c` dan isi ringkasan, misalnya `Simpan konfigurasi shell`. Gunakan `Tab` jika ingin menambahkan deskripsi. Tekan `Enter` dari kolom ringkasan atau `Ctrl+S` dari salah satu kolom untuk membuat commit.

Periksa diff agar password, token, dan kunci privat tidak ikut di-commit atau di-push. Menghapus file pada commit berikutnya masih menyisakan isi versi sebelumnya dalam riwayat Git.

### Kirim ke remote

Buat repository kosong di layanan hosting Git yang Anda pakai. Setelah commit pertama, tekan huruf besar `P` dari panel TUI mana pun. Jika diminta menambahkan `origin`, masukkan URL repository. tatadot akan menambahkan remote dan mencoba push. Push pertama yang berhasil untuk branch tanpa upstream akan mengatur upstream di `origin`.

Anda juga bisa menambahkan `-u git@github.com:AKUN-ANDA/dotfiles.git` saat menjalankan `tatadot init`. Jika remote sudah berisi riwayat dotfiles yang ingin dipakai, gunakan alur pemulihan di bawah.

## Gunakan repository yang sudah ada

### Pulihkan dari remote

Gunakan alur ini pada mesin lain atau jika dotfiles sudah di-commit ke remote Git. Sumbernya boleh berupa repository Git biasa di layanan hosting. tatadot membuat **bare clone lokal**, lalu melakukan checkout file ke work tree.

```sh
tatadot clone git@github.com:AKUN-ANDA/dotfiles.git \
  -r .dotfiles -p home-dotfiles "$HOME"
tatadot -p home-dotfiles
```

- Tanpa `-b`, clone menggunakan branch default repository sumber.
- Tambahkan `-b laptop` untuk memulihkan branch `laptop`. Jika branch itu belum ada, tatadot membuat branch lokal dari branch default. Periksa ringkasan clone untuk memastikan branch yang dipakai.
- Lokasi bare repo tujuan harus belum ada. Clone dapat membuat direktori work tree yang belum ada.
- File yang sudah ada pada path yang akan di-checkout dipindahkan ke `<work-tree>/.dotfiles-backup/<timestamp>/` jika terdeteksi bentrok. Struktur path relatif tetap sama di dalam backup. Untuk menentukan lokasi sendiri, tambahkan `--backup-dir "$HOME/dotfiles-restore-backup"` dan gunakan direktori baru. Path backup relatif dihitung dari work tree.

Untuk memeriksa hasil restore sebelum menerapkannya ke home, gunakan work tree dan nama proyek terpisah:

```sh
tatadot clone git@github.com:AKUN-ANDA/dotfiles.git \
  -r .dotfiles -p uji-restore "$HOME/dotfiles-restore-test"
tatadot -p uji-restore
```

Periksa file dan ringkasan clone sebelum mengulangnya pada work tree yang sebenarnya. Setelah memulihkan ke direktori yang sudah berisi file, bandingkan hasil checkout dengan backup dan gabungkan pengaturan lokal yang masih diperlukan. Jika `.bashrc` dipindahkan, misalnya, pakai `diff -u` dengan path backup yang tercetak dan lokasi file hasil checkout.

### Pulihkan dari repository Git biasa di mesin yang sama

Gunakan path absolut repository sumber sebagai argumen `clone`. Ini cocok jika sebelumnya konfigurasi disimpan di checkout Git biasa.

```sh
tatadot clone "$HOME/src/dotfiles" \
  -r .dotfiles -p dotfiles-pulihan "$HOME/dotfiles-restore-test"
```

Commit dulu perubahan yang ingin dibawa. Clone mengambil riwayat yang sudah di-commit dan menjadikan path repository sumber sebagai `origin`. Jika sumber menyimpan file di path seperti `bash/.bashrc`, hasil checkout memakai path yang sama. Periksa struktur itu sebelum menggunakan home sebagai work tree. Jika kelak ingin push ke layanan hosting, ubah URL di bare repo:

```sh
git --git-dir="$HOME/dotfiles-restore-test/.dotfiles" remote set-url origin \
  git@github.com:AKUN-ANDA/dotfiles.git
```

### Buka bare repository lokal yang sudah ada

Gunakan alur ini jika file sudah berada di work tree yang sesuai dan bare repo-nya sudah tersedia, misalnya dari setup dotfiles manual:

```sh
git --git-dir="$HOME/.dotfiles" rev-parse --is-bare-repository
tatadot -r "$HOME/.dotfiles" "$HOME"
```

Perintah pertama semestinya mencetak `true`. Saat pasangan tersebut dibuka, tatadot memakai indeks Git dan work tree yang ada. Jika bare repo yang Anda miliki hanya berupa backup dan file belum dipulihkan, gunakan path absolut bare repo tersebut sebagai sumber `tatadot clone` dengan tujuan bare repo baru, seperti contoh restore dari repo lokal.

Agar pasangan yang sudah ada muncul di `tatadot list` dan bisa dibuka dengan nama proyek, tambahkan entri `[[repos]]` seperti contoh di [Konfigurasi](#konfigurasi). Pastikan kedua path benar sebelum melakukan staging.

## Konfigurasi

tatadot memisahkan pengaturan UI statis dari daftar repository dinamis per mesin ke dua file berbeda:

- **Konfigurasi UI (`config.toml`)**: `$XDG_CONFIG_HOME/tatadot/config.toml` (default `~/.config/tatadot/config.toml`). Menyimpan `[ui]`, `[ui.theme]`, dan `[ui.keybinds]`. tatadot tidak pernah menulis ulang file ini, sehingga aman dimasukkan ke repo dotfiles. Bisa diarahkan dengan `TATADOT_CONFIG`.
- **Daftar repo (`repos.toml`)**: `$XDG_STATE_HOME/tatadot/repos.toml` (default `~/.local/state/tatadot/repos.toml` di Linux, direktori data lokal di macOS/Windows). Menyimpan `[[repos]]` dan `branch_hooks`, diperbarui otomatis oleh `init`, `clone`, dan `remove`. Bisa diarahkan dengan `TATADOT_REPOS` (atau otomatis mengikuti lokasi `TATADOT_CONFIG` saat variabel itu disetel). Entri `[[repos]]` lama di `config.toml` tetap terbaca otomatis sampai `repos.toml` dibuat.

`config.toml`:

```toml
[ui]
show_hidden = true
recursive_search = "auto"
recursive_search_scope = "root"
```

`repos.toml` (tulis path absolut karena nilai TOML tidak mengekspansi variabel shell atau `~`):

```toml
[[repos]]
name = "home-dotfiles"
work_tree = "/home/alex"
bare_repo = "/home/alex/.dotfiles"

[[repos]]
name = "nvim-config"
work_tree = "/home/alex/.config/nvim"
bare_repo = "/home/alex/.local/share/tatadot/nvim.git"
default_branch = "laptop"
```

Nilai awal `show_hidden` adalah `true`. `default_branch` bersifat opsional dan ditampilkan di daftar proyek jika diisi. Saat membuka proyek, tatadot memakai branch yang sedang aktif di Git.

```sh
tatadot list
tatadot -p home-dotfiles
tatadot -p nvim-config
tatadot "$HOME/.config/nvim"
```

Buka proyek dengan `-p`, dengan pasangan eksplisit `-r PATH WORK_TREE`, atau dengan path persis ke work tree. Tanpa path, tatadot memeriksa direktori saat ini. Jika beberapa proyek memakai work tree yang sama, pilih dengan `-p` atau `-r`. Jika tidak ada pendaftaran yang cocok, tatadot mencari bare repo `.dotfiles` di work tree yang dipilih.

Untuk membuat proyek khusus Neovim, dengan asumsi direktori konfigurasinya sudah ada:

```sh
tatadot init -r "$HOME/.local/share/tatadot/nvim.git" \
  -p nvim-config "$HOME/.config/nvim"
```

Jalankan `tatadot remove nvim-config` untuk menghapus pendaftarannya. File, riwayat, dan bare repo tetap ada di disk. Jalankan `tatadot list` untuk memeriksa daftar proyek.

### Colorscheme kustom

Semua warna elemen TUI dapat diatur di bawah `[ui.theme]` pada `config.toml`. Setiap kunci bersifat opsional; kunci yang tidak diisi akan mengikuti palet dasar di `[ui.theme]`, lalu nilai bawaan ANSI terminal (`reset` mempertahankan transparansi terminal).

Format warna yang didukung:

- Hex RGB: `"#rrggbb"` atau `"#rgb"` (mis. `"#a6e3a1"`, `"#f0a"`)
- Nama ANSI: `"reset"`, `"black"`, `"red"`, `"green"`, `"yellow"`, `"blue"`, `"magenta"`, `"cyan"`, `"gray"`, `"dark_gray"`, `"light_red"`, `"light_green"`, `"light_yellow"`, `"light_blue"`, `"light_magenta"`, `"light_cyan"`, `"white"`
- Indeks 256 warna: `"0"`..`"255"`

```toml
[ui.theme]
# Latar, teks, border, seleksi, dan aksen dasar
bg = "reset"
fg = "reset"
muted = "dark_gray"
dim = "dark_gray"
white = "white"
border_active = "green"
border_inactive = "dark_gray"
title_active = "green"
title_inactive = "yellow"
counter_active = "green"
counter_inactive = "dark_gray"
selection_bg = "dark_gray"
# selection_fg = "white"
selection_inactive_bg = "reset"
# selection_inactive_fg = "gray"
green = "green"
yellow = "yellow"
cyan = "cyan"
blue = "blue"
red = "red"
magenta = "magenta"

[ui.theme.header]
# bg, logo, separator, text, branch, sync, remote, stash, busy

[ui.theme.footer]
# bg, hint, meta, toast_ok, toast_error, switch_status

[ui.theme.file_manager]
# subbar_bg, search_bg, search_query, subbar_text, dir, file, ignored, symlink,
# badge_tracked, badge_modified, badge_staged, badge_untracked, badge_nested_git

[ui.theme.working_dir]
# subbar_bg, subbar_text, clean, index_status, worktree_status,
# path, path_staged, path_deleted, additions, deletions, new_label

[ui.theme.branches]
# current, other, hook_badge, upstream, sync_clean, sync_ahead, sync_behind, empty

[ui.theme.commits]
# hash_pushed, hash_unpushed, cherry_pick, subject, empty_title, empty_hint,
# graph = ["#f38ba8", "#f9e2af", "#89dceb", "#a6e3a1", "#cba6f7", "#89b4fa"],
# authors = ["#f38ba8", "#f9e2af", "#89dceb", "#cba6f7", "#a6e3a1"]

[ui.theme.diff]
# bg, added, removed, hunk, header, file_header, meta, context, line_number,
# preview_header, preview_dir, preview_file, preview_notice, scrollbar_thumb, scrollbar_track

[ui.theme.modal]
# bg, fg, border, border_unfocused, border_info, border_warning, border_error, border_accent,
# hint, prompt, input_prefix, input_hint, command_preview, confirm_ok, confirm_cancel,
# summary_warn, summary_over, help_global, help_file_manager, help_working_dir, help_git
```

### Keybind kustom

Semua keybind TUI dapat diatur di bawah `[ui.keybinds]` pada `config.toml`. Setiap kunci bersifat opsional dan memakai nilai bawaan jika tidak diisi. Nilainya bisa berupa satu tombol (`"q"`), array beberapa tombol (`["j", "down"]`), atau array kosong (`[]`) untuk menonaktifkan aksi.

Format tombol yang didukung:

- Karakter biasa (peka huruf besar/kecil): `"j"`, `"G"`, `"?"`, `"/"`, `"~"`, `"+"`
- Modifier: `"ctrl+..."`, `"alt+..."`, `"shift+..."` (mis. `"ctrl+f"`, `"shift+tab"`, `"alt+j"`)
- Tombol khusus: `"space"`, `"enter"`, `"esc"`, `"tab"`, `"shift+tab"` (`"backtab"`), `"backspace"`, `"delete"`, `"insert"`, `"up"`, `"down"`, `"left"`, `"right"`, `"home"`, `"end"`, `"pageup"`, `"pagedown"`, `"f1"`..`"f24"`

```toml
[ui.keybinds.global]
# quit = "q", force_quit = "ctrl+c", help = "?", hook_output = "O",
# panel_1 = "1", panel_2 = "2", panel_3 = "3", panel_4 = "4", panel_5 = "5",
# next_panel = "tab", prev_panel = "shift+tab",
# column_left = "H", column_right = "L",
# refresh = ["R", "f5"], fetch = "f", pull = "p", push = "P"

[ui.keybinds.navigation]
# down = ["j", "down"], up = ["k", "up"], top = ["g", "home"], bottom = ["G", "end"]

[ui.keybinds.file_manager]
# open = "enter", enter_dir = ["l", "right"], parent = ["backspace", "h", "left"],
# root = "~", toggle_hidden = ".", search = "/", clear_search = "esc",
# search_confirm = "enter", search_cancel = "esc", recursive_search = "ctrl+f",
# track = ["space", "a"], untrack = "u", edit = "e"

[ui.keybinds.working_dir]
# inspect_diff = "enter", toggle_stage = "space", toggle_stage_all = "a",
# commit = "c", commit_editor = "C", amend = "A", discard = "d",
# stash_push = "s", stash_manager = "S", edit = "e"

[ui.keybinds.branches]
# checkout = ["space", "enter"], new = "n", rename = "r",
# delete = "d", force_delete = "D", merge = "M", rebase = "b"

[ui.keybinds.commits]
# inspect_diff = "enter", checkout = "space", copy_hash = "y",
# cherry_pick_copy = "c", cherry_pick_paste = "v", cherry_pick_clear = "esc",
# rebase_interactive = "i", revert = "t", drop = "d"

[ui.keybinds.diff]
# back = "esc", half_page_down = "ctrl+d", half_page_up = "ctrl+u",
# page_down = "pagedown", page_up = "pageup",
# scroll_left = ["h", "left"], scroll_right = ["l", "right"]

[ui.keybinds.modal]
# close = ["esc", "enter", "q", "?"],
# confirm_yes = ["y", "Y", "enter"], confirm_no = ["n", "N", "esc"],
# input_confirm = "enter", input_cancel = "esc",
# commit_submit = "ctrl+s", commit_submit_summary = "enter",
# commit_toggle_field = ["tab", "shift+tab"], commit_close = "esc",
# stash_close = ["esc", "q"], stash_apply = "space", stash_pop = "g", stash_drop = "d",
# hook_close = ["esc", "O", "q"], hook_page_up = "pageup", hook_page_down = "pagedown",
# hook_left = ["h", "left"], hook_right = ["l", "right"]
```

### Hook perpindahan branch

Tambahkan tabel di bawah entri `[[repos]]` proyek yang sesuai pada `repos.toml`. Nama branch tujuan dicocokkan persis.

```toml
[repos.branch_hooks."cachyos-lenovo/hyprland-minimalist"]
pre_switch = "/home/alex/.config/tatadot/hooks/check-minimalist.sh"
post_switch = "/home/alex/.config/tatadot/hooks/reload-hyprland.sh"
```

Panel **Branches** menampilkan `[hook]` jika salah satu skrip dikonfigurasi. Saat pindah lewat Enter, Space, atau klik ganda, Tatadot menjalankan skrip dari work-tree dengan branch asal sebagai argumen pertama (kosong saat detached HEAD) dan branch tujuan sebagai argumen kedua. Tatadot menunggu `pre_switch` berhasil sebelum checkout dan menjalankan `post_switch` setelah checkout berhasil. Tanda branch aktif berubah begitu checkout berhasil, termasuk saat `post_switch` masih berjalan. Jika `post_switch` gagal, branch tujuan tetap aktif.

Gunakan path absolut ke skrip executable tepercaya yang tidak dilacak oleh branch mana pun. Karena `repos.toml` tersimpan di direktori state lokal di luar repo dotfiles, pengaturan hook tetap lokal per mesin. Buka ulang Tatadot setelah mengubah konfigurasi.

Skrip berjalan tanpa input interaktif atau batas waktu. Selama Tatadot menunggu, spinner di baris bawah menampilkan tahap yang sedang berjalan dan waktu sejak tahap tersebut dimulai. Alihkan stdout dan stderr jika hook menyalakan proses latar belakang yang berjalan terus, seperti Waybar.

Tekan `O` (huruf besar) untuk membuka **Hook output** saat hook berjalan atau setelah selesai. Popup menyimpan 256 baris terakhir dari perpindahan dengan hook, termasuk stderr. Gunakan tombol panah atau roda mouse untuk menggulir, `End` untuk mengikuti output terbaru, dan `Esc` untuk menutup. Navigasi panel tetap bisa dipakai selama hook berjalan. Operasi yang dapat mengubah repo tersedia kembali setelah perpindahan selesai.

Untuk mencoba, simpan skrip ini sebagai `~/.config/tatadot/hooks/test-post-switch.sh`. Isi `post_switch` dengan path absolut skrip tersebut. Kosongkan entri `pre_switch` dengan menghapus barisnya jika hanya ingin menguji post-switch.

```sh
#!/bin/sh
set -eu

cache_dir=${XDG_CACHE_HOME:-"$HOME/.cache"}/tatadot
mkdir -p "$cache_dir"
printf 'post-switch %s -> %s\n' "${1:-detached HEAD}" "$2" | tee -a "$cache_dir/switch-test.log"
```

```sh
chmod +x "$HOME/.config/tatadot/hooks/test-post-switch.sh"
tail -F "${XDG_CACHE_HOME:-$HOME/.cache}/tatadot/switch-test.log"
```

Pindah ke branch yang dikonfigurasi. Log akan mencatat branch asal dan tujuan. Pindah ke branch tanpa hook untuk memastikan log tidak bertambah.

## Menggunakan TUI

Huruf besar dan kecil menjalankan aksi yang berbeda. Tekan `1` sampai `5` untuk fokus ke panel tertentu, `Tab` atau `Shift+Tab` untuk berpindah panel, serta `H` atau `L` untuk berpindah kolom. Di daftar, gunakan `j` dan `k` atau tombol panah. `g` dan `G` menuju awal dan akhir daftar. Tekan `?` untuk bantuan, `R` atau `F5` untuk menyegarkan tampilan setelah perubahan dari luar TUI, serta `q` atau `Ctrl+C` untuk keluar.

### File Manager (1)

| Tombol                       | Aksi                                                                                                                          |
| ---------------------------- | ----------------------------------------------------------------------------------------------------------------------------- |
| `Enter`, `l`, Panah kanan    | Buka direktori yang dipilih. Pada file, `Enter` memindah fokus ke pratinjau.                                                  |
| `Backspace`, `h`, Panah kiri | Naik satu direktori, dengan batas di root work tree.                                                                          |
| `~`                          | Kembali ke root work tree.                                                                                                    |
| `/`, `Enter`, `Esc`          | Mulai filter direktori saat ini, pertahankan filter, atau hapus filter.                                                       |
| `Ctrl+F`                     | Buka pencarian rekursif sesuai cakupan yang diatur.                                                                           |
| `.`                          | Tampilkan atau sembunyikan file tersembunyi.                                                                                  |
| `Space`, `a`                 | Lacak dan stage file atau direktori.                                                                                          |
| `u`                          | Keluarkan path dari indeks Git sambil menyimpan file di disk. Commit perubahan tersebut untuk mencatat penghapusan dari repo. |
| `e`                          | Buka file di editor berdasarkan `VISUAL`, lalu `EDITOR`, lalu `vi`.                                                           |

File Manager menyembunyikan bare repo yang aktif. Sebelum melacak satu direktori sekaligus, periksa isinya. Untuk file khusus mesin yang ingin dikecualikan, tambahkan pola di `info/exclude` milik bare repo. Jika pola perlu ikut dibagikan, gunakan `.gitignore` yang di-commit. Aturan ignore berlaku pada file yang belum dilacak.

Untuk pencarian rekursif, pasang `fzf` atau skim (perintah `sk`). Di bagian `[ui]` pada `config.toml`, isi `recursive_search` dengan `"auto"` (default), `"fzf"`, `"skim"`, atau `"disabled"`. Mode `auto` memakai `fzf` jika tersedia, lalu mencoba `sk` jika `fzf` tidak ditemukan. Tekan `Ctrl+F` untuk mencari, `Enter` untuk menyorot dan melihat pratinjau file terpilih, atau `Esc` untuk kembali. Pencarian mengikuti pengaturan file tersembunyi dan melewati `.git`, bare repo aktif, serta symlink. Gunakan `/` untuk memfilter direktori aktif tanpa picker.

Atur `recursive_search_scope = "root"` untuk mencari dari root work tree (default), atau `"current"` untuk mencari secara rekursif dari direktori yang sedang dibuka di File Manager. Kedua mode memakai pengecualian yang sama.

### Working Directory (2)

| Tombol   | Aksi                                                                                                                                           |
| -------- | ---------------------------------------------------------------------------------------------------------------------------------------------- |
| `Space`  | Stage atau unstage file terpilih. Unstage file yang baru ditambahkan dapat meminta konfirmasi dan tetap menyimpan file di disk.                |
| `a`      | Stage semua perubahan file terlacak jika ada yang belum di-stage. Jika semuanya sudah di-stage, keluarkan semuanya dari staging.               |
| `Enter`  | Fokus ke diff file terpilih.                                                                                                                   |
| `c`, `C` | Commit perubahan yang di-stage lewat formulir TUI atau editor eksternal Git.                                                                   |
| `A`      | Amend commit terakhir setelah konfirmasi. Aksi ini mengubah ID commit.                                                                         |
| `d`      | Buang perubahan yang belum di-stage setelah konfirmasi. Untuk file baru, aksi ini mengeluarkannya dari indeks dan mempertahankan file di disk. |
| `s`, `S` | Simpan perubahan file terlacak ke stash atau buka Stash Manager.                                                                               |
| `e`      | Buka file di editor eksternal.                                                                                                                 |

Di Stash Manager, tekan `Space` untuk menerapkan stash sambil menyimpannya, `g` untuk menerapkan dan mengeluarkannya dari daftar, `d` untuk menghapusnya setelah konfirmasi, dan `Esc` untuk menutup. Stash memerlukan commit pertama dan hanya mencakup perubahan file yang dilacak.

### Branches (3), Commits (4), dan Diff (5)

| Panel    | Tombol                                          | Aksi                                                                                                                                                                                    |
| -------- | ----------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Branches | `Enter`, `Space`                                | Checkout branch yang dipilih.                                                                                                                                                           |
| Branches | `n`, `r`                                        | Buat dan pindah ke branch dari HEAD, atau ganti nama branch yang dipilih.                                                                                                               |
| Branches | `d`, `D`                                        | Hapus branch, atau hapus paksa meski ada commit yang belum digabung.                                                                                                                    |
| Branches | `M`, `b`                                        | Gabungkan branch yang dipilih ke HEAD, atau rebase branch aktif ke branch yang dipilih (otomatis abort jika konflik).                                                                   |
| Commits  | `Enter`, `y`                                    | Fokus ke diff commit atau salin hash commit.                                                                                                                                            |
| Commits  | `Space`                                         | Checkout commit yang dipilih dalam keadaan detached HEAD. Gunakan Branches untuk kembali ke branch.                                                                                     |
| Commits  | `c`, `v`, `Esc`                                 | Pilih/toggle commit untuk cherry-pick, terapkan commit terpilih ke branch aktif (otomatis abort jika konflik), atau bersihkan pilihan.                                                  |
| Commits  | `i`                                             | Mulai interactive rebase (`git rebase -i`) mulai dari commit terpilih di `$EDITOR`.                                                                                                     |
| Commits  | `t`, `d`                                        | Revert dengan membuat commit baru, atau drop commit dengan menulis ulang riwayat. Commit pertama tidak bisa di-drop. Gunakan revert jika ingin membatalkan perubahan di branch bersama. |
| Diff     | `j`/`k`, `Ctrl+D`/`Ctrl+U`, `PageDown`/`PageUp` | Gulir vertikal per baris atau beberapa baris sekaligus.                                                                                                                                 |
| Diff     | `h`/`l`, `g`/`G`, `Esc`                         | Gulir horizontal, lompat ke awal atau akhir, atau kembali ke panel sebelumnya.                                                                                                          |

### Sinkronkan dengan mesin lain

Tekan `f` untuk memperbarui referensi remote tanpa mengubah file, `p` untuk pull ke branch aktif, atau `P` untuk push. Operasi ini berjalan di latar belakang. Pull memakai upstream branch aktif dan strategi pull Git yang dikonfigurasi. Jika belum ada strategi yang dipilih, tatadot memakai merge. Untuk memakai dotfiles yang sama di beberapa mesin, checkout branch yang sama dan ambil perubahan terbaru sebelum mengedit. Untuk konfigurasi khusus per mesin, gunakan branch terpisah dan gabungkan perubahan yang ingin dipakai bersama.

## Pemecahan masalah

| Masalah                                         | Yang perlu diperiksa                                                                                                                                                                                                         |
| ----------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `tatadot` tidak ditemukan atau masih versi lama | Jalankan `command -v tatadot` dan `tatadot --version`. Periksa direktori instalasi dan urutannya di `PATH`.                                                                                                                  |
| Identitas Git belum tersedia                    | Atur nama dan email Git secara global, atau sertakan `-n` dan `-e` saat menjalankan `init` atau `clone`.                                                                                                                     |
| Proyek tidak ditemukan                          | Jalankan `tatadot list` dengan lingkungan konfigurasi yang sama. Buka dengan nama proyek atau sertakan path bare repo dan work tree. Periksa apakah `TATADOT_CONFIG` menunjuk ke file lain.                                  |
| Lokasi bare repo tujuan sudah ada               | Buka bare repo yang ada dengan `-r` atau pilih lokasi baru untuk `init` atau `clone`.                                                                                                                                        |
| File tidak muncul di Working Directory          | Cari file di File Manager, periksa pengaturan file tersembunyi dan filter, lalu stage file. File yang bersih dan file yang belum dilacak tidak tampil di Working Directory.                                                  |
| Push atau pull gagal autentikasi                | Uji remote dengan `git ls-remote URL_REMOTE`. Muat kunci SSH lewat `ssh-add`, atur `SSH_ASKPASS`, atau siapkan credential helper Git untuk HTTPS. Proses latar belakang tidak dapat meminta kredensial lewat input terminal. |
| Pull gagal karena upstream belum ada            | Tekan `P` untuk menerbitkan branch lokal dan mengatur upstream, atau atur upstream ke branch remote yang sudah ada lewat Git.                                                                                                |
| Pull, merge, atau checkout terhenti             | Baca pesan Git. Jika perubahan lokal bentrok, commit atau stash terlebih dahulu sesuai kebutuhan. Untuk konflik merge, periksa dan selesaikan dengan Git, lalu segarkan TUI dengan `R`.                                      |
| Terminal terlalu kecil                          | Perbesar terminal hingga minimal 80 kolom kali 24 baris.                                                                                                                                                                     |

Saat memakai Git langsung, isi **kedua path** agar Git menggunakan indeks dan work tree yang sama dengan tatadot. Untuk contoh work tree di home:

```sh
git -C "$HOME" --git-dir="$HOME/.dotfiles" --work-tree="$HOME" status
git --git-dir="$HOME/.dotfiles" remote -v
```

Lihat sintaks lengkap lewat `tatadot --help`, `tatadot init --help`, dan `tatadot clone --help`. Untuk melepas instalasi Cargo, jalankan `cargo uninstall tatadot`. Untuk instalasi Make, jalankan `make uninstall` dengan `BINDIR` yang sama seperti saat instalasi. Konfigurasi proyek, work tree, dan bare repo tersimpan terpisah dari binary.
