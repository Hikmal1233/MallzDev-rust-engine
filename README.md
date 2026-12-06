<div align="center">

<img src="assets/banner.png" alt="MallzDev-rust-engine Banner" width="100%" />

<br /><br />

[![Rust](https://img.shields.io/badge/Rust-2024_Edition-orange?style=for-the-badge&logo=rust&logoColor=white)](https://www.rust-lang.org/)
[![License: MIT](https://img.shields.io/badge/License-MIT-10B981?style=for-the-badge)](LICENSE)
[![Version](https://img.shields.io/badge/Release-v0.1.0-38BDF8?style=for-the-badge)](https://github.com/Hikmal1233/MallzDev-rust-engine/tags)
[![Stars](https://img.shields.io/github/stars/Hikmal1233/MallzDev-rust-engine?style=for-the-badge&color=F59E0B)](https://github.com/Hikmal1233/MallzDev-rust-engine/stargazers)

**Engine & SDK Bot WhatsApp Pure Rust (gaya ergonomis `zapo-js`)**  
Performa compiled native (`~0.08 ms` latency, `~17 MB` RAM), tanpa Node.js / Baileys, dengan **Auto LID ↔ PN**, **Button Interaktif**, **List Menu**, **Carousel**, **Media**, dan **Command Router**.

</div>

---

## ✨ Fitur Utama

| Modul | Kemampuan |
| :--- | :--- |
| 🔍 **Auto LID ↔ PN** | Resolve nomor HP asli otomatis dari `@lid` melalui 3 lapis (`sender` → `sender_alt` → SQLite `lid_pn_mapping`). |
| 🎛️ **Interactive UI** | `Button::quick_reply`, `Button::single_select` (List Menu), `Button::copy`, `Button::url`, `Button::call`, & **Carousel Cards** dengan auto-injeksi `<biz>` stanza + auto-eksekusi klik tombol ke Router. |
| 📦 **Media 1-Baris** | Kirim & download Gambar, Video/GIF, Audio/Voice Note, Stiker WebP, dan Dokumen — otomatis unwrap **View-Once & Ephemeral**. |
| 👥 **Manajemen Grup** | `group_metadata()`, `is_sender_admin()`, `is_bot_admin()`, `group_kick()`, `group_add()`, `group_promote()`, `group_demote()`, `group_invite_link()`, `group_set_subject()`, `group_set_announce()`. |
| 🧩 **Command Router** | Modular dengan built-in guard: `owner_only`, `group_only`, `private_only`, `admin_only`, `bot_admin_only`, `aliases`, `category`, dan `cooldown`. |
| 🔐 **Login Fleksibel** | Mendukung **Pairing Code Custom (8 karakter)** maupun **Scan QR Code** langsung di terminal dengan sesi SQLite otomatis. |

---

## 📦 Instalasi

Tambahkan ke `Cargo.toml` project bot Rust kamu:

```toml
[dependencies]
MallzDev-rust-engine = { git = "https://github.com/Hikmal1233/MallzDev-rust-engine", branch = "main" }
tokio = { version = "1", features = ["full"] }
```

Atau install langsung lewat CLI:

```bash
cargo add --git https://github.com/Hikmal1233/MallzDev-rust-engine
cargo add tokio --features full
```

---

## 🚀 Quickstart

### 1. Buat file `.env`
```env
BOT_NAME="My Rust Bot"
OWNER_NUMBER="6281234567890"
PREFIXES=". ! / #"
DB_PATH="whatsapp.db"
PAIR_PHONE="628xxxxxxxxxx"
PAIR_CUSTOM_CODE="MALLZDEV"
```

### 2. Tulis `src/main.rs`
```rust
use mallzdev_rust_engine::prelude::*;

#[tokio::main]
async fn main() -> EngineResult<()> {
    let mut router = Router::new();

    // Command dasar
    router.command(
        CommandSpec::new("ping")
            .aliases(["p", "speed"])
            .category("Utama")
            .desc("Cek kecepatan & RAM bot"),
        |ctx| async move {
            ctx.reply(format!(
                "🏓 *PONG!*\n🧠 RAM: `{:.1} MB`\n⏱️ Uptime: `{}`",
                ctx.ram_mb().unwrap_or(0.0),
                ctx.uptime_human()
            ))
            .await?;
            Ok(())
        },
    );

    // Button Interaktif + List Menu (klik tombol otomatis mengeksekusi command!)
    router.command(
        CommandSpec::new("menu")
            .aliases(["help"])
            .category("Utama")
            .desc("Tampilkan menu interaktif"),
        |ctx| async move {
            let section = ListSection::new("📌 Menu Utama")
                .row(ListRow::new(".ping", "⚡ Ping Bot").desc("Cek latency & RAM Rust"))
                .row(ListRow::new(".owner", "👑 Cek Owner").desc("Guard khusus owner"));

            let ui = InteractiveBuilder::new(format!("Halo *{}*! 🦀", ctx.push_name()))
                .title("🦀 MallzDev Rust Engine")
                .footer("Pure Rust • Auto LID↔PN")
                .button(Button::single_select("📋 Pilih Menu", vec![section]))
                .button(Button::quick_reply("⚡ Ping", ".ping"))
                .button(Button::copy("📋 Copy Repo", "Hikmal1233/MallzDev-rust-engine"))
                .button(Button::url("🌐 GitHub", "https://github.com/Hikmal1233/MallzDev-rust-engine"));

            ctx.reply_interactive(ui).await?;
            Ok(())
        },
    );

    // Guard khusus Owner (otomatis mendeteksi nomor HP meski masuk sebagai @lid)
    router.command(
        CommandSpec::new("owner")
            .owner_only()
            .desc("Command khusus Owner Bot"),
        |ctx| async move {
            ctx.reply(format!("👑 Halo Boss *{}*!", ctx.push_name())).await?;
            Ok(())
        },
    );

    MallzEngine::from_env()
        .with_router(router)
        .run()
        .await
}
```

### 3. Jalankan Example Bawaan
```bash
cargo run --example basic_bot
```

---

## 🛠️ Cheatsheet `Ctx` (1-Baris)

```rust
// Pesan & Reaksi
ctx.reply("Halo!").await?;
ctx.send_text("Tanpa quote").await?;
ctx.reply_mentions("Halo @user", vec!["628xxx@s.whatsapp.net".into()]).await?;
ctx.react("🔥").await?;
ctx.typing().await?;

// Media (Upload & Download otomatis)
ctx.reply_image(bytes, "image/jpeg", Some("Caption".into())).await?;
ctx.reply_video(bytes, "video/mp4", None, false).await?;
ctx.reply_audio(bytes, "audio/ogg; codecs=opus", true).await?; // ptt = voice note
ctx.reply_sticker(webp_bytes, false).await?;
ctx.reply_document(bytes, "application/pdf", "file.pdf", None).await?;
let media = ctx.download_any_media().await?; // otomatis cek pesan ini atau quoted + unwrap View-Once!

// Grup
let meta = ctx.group_metadata().await?;
let is_admin = ctx.is_sender_admin().await?;
let link = ctx.group_invite_link(false).await?;
```

---

## 📄 Lisensi

Dirilis di bawah lisensi **MIT** — lihat [LICENSE](LICENSE).  
Dibuat oleh **MallzDev** ([@Hikmal1233](https://github.com/Hikmal1233)).
