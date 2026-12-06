use mallzdev_rust_engine::prelude::*;

#[tokio::main]
async fn main() -> EngineResult<()> {
    let mut router = Router::new();

    router
        .command(
            CommandSpec::new("ping")
                .aliases(["p", "speed"])
                .category("Utama")
                .desc("Cek kecepatan & RAM bot"),
            |ctx| async move {
                let ram = ctx
                    .ram_mb()
                    .map(|mb| format!("{mb:.1} MB"))
                    .unwrap_or_else(|| "N/A".to_string());
                ctx.reply(format!(
                    "🏓 *PONG!*\n🧠 RAM: `{ram}`\n⏱️ Uptime: `{}`",
                    ctx.uptime_human()
                ))
                .await?;
                Ok(())
            },
        )
        .command(
            CommandSpec::new("menu")
                .aliases(["help"])
                .category("Utama")
                .desc("Tampilkan menu interaktif"),
            |ctx| async move {
                let sec = ListSection::new("📌 Perintah Utama")
                    .row(ListRow::new(".ping", "⚡ Ping Bot").desc("Cek speed & RAM"))
                    .row(ListRow::new(".owner", "👑 Cek Owner").desc("Khusus Owner Bot"));

                let ui = InteractiveBuilder::new(format!(
                    "Halo *{}*! 🦀\nPilih menu di bawah atau klik tombol cepat:",
                    ctx.push_name()
                ))
                .title(ctx.config().bot_name.clone())
                .footer("Powered by MallzDev-rust-engine")
                .button(Button::single_select("📋 Pilih Menu", vec![sec]))
                .button(Button::quick_reply("⚡ Ping", ".ping"))
                .button(Button::copy("📋 Copy Engine", "MallzDev-rust-engine"));

                ctx.reply_interactive(ui).await?;
                Ok(())
            },
        )
        .command(
            CommandSpec::new("owner")
                .category("Owner")
                .owner_only()
                .desc("Contoh guard khusus owner (auto LID↔PN)"),
            |ctx| async move {
                ctx.reply(format!(
                    "👑 Halo Boss *{}*!\nID terdeteksi: `{}`",
                    ctx.push_name(),
                    ctx.sender().display_label()
                ))
                .await?;
                Ok(())
            },
        );

    MallzEngine::from_env()
        .with_router(router)
        .run()
        .await
}
