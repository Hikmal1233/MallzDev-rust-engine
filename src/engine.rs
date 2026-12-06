use std::future::Future;
use std::sync::Arc;

use qrcode::QrCode;
use qrcode::render::unicode;
use whatsapp_rust::pair_code::PairCodeOptions;
use whatsapp_rust::prelude::*;
use whatsapp_rust::store::SqliteStore;

use crate::config::EngineConfig;
use crate::context::Ctx;
use crate::error::{EngineError, EngineResult};
use crate::media::{self, MediaMessageCache};
use crate::router::{BoxFuture, CommandSummary, Router};

type RawMessageHook = Arc<dyn Fn(Ctx) -> BoxFuture<'static, EngineResult<()>> + Send + Sync>;
type ConnectedHook = Arc<dyn Fn(Arc<Client>) -> BoxFuture<'static, ()> + Send + Sync>;

/// Runner utama `MallzDev-rust-engine`.
///
/// Mengurus SQLite session, QR / Custom Pairing Code, Auto LID↔PN resolver,
/// Command Router, auto-reconnect, dan graceful Ctrl+C shutdown secara otomatis.
pub struct MallzEngine {
    config: EngineConfig,
    router: Router,
    on_message_hook: Option<RawMessageHook>,
    on_connected_hook: Option<ConnectedHook>,
}

impl MallzEngine {
    /// Buat instance engine baru dengan `EngineConfig`.
    pub fn new(config: EngineConfig) -> Self {
        Self {
            config,
            router: Router::new(),
            on_message_hook: None,
            on_connected_hook: None,
        }
    }

    /// Shortcut buat engine langsung dari `.env`.
    pub fn from_env() -> Self {
        Self::new(EngineConfig::from_env())
    }

    /// Pasang `Router` yang berisi semua command bot.
    pub fn with_router(mut self, router: Router) -> Self {
        self.router = router;
        self
    }

    /// Pasang handler custom untuk semua pesan masuk non-command (atau pesan bebas).
    pub fn on_message<F, Fut>(mut self, hook: F) -> Self
    where
        F: Fn(Ctx) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = EngineResult<()>> + Send + 'static,
    {
        self.on_message_hook = Some(Arc::new(move |ctx| Box::pin(hook(ctx))));
        self
    }

    /// Pasang callback saat bot berhasil terhubung ke server WhatsApp.
    pub fn on_connected<F, Fut>(mut self, hook: F) -> Self
    where
        F: Fn(Arc<Client>) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = ()> + Send + 'static,
    {
        self.on_connected_hook = Some(Arc::new(move |client| Box::pin(hook(client))));
        self
    }

    /// Jalankan bot hingga menerima `Ctrl+C` (SIGINT) atau logout/disconnect permanen.
    pub async fn run(self) -> EngineResult<()> {
        let cfg = Arc::new(self.config);
        let router = Arc::new(self.router);
        let summaries: Arc<Vec<CommandSummary>> = Arc::new(router.summaries());
        let media_cache = Arc::new(MediaMessageCache::new(500));
        let msg_hook = self.on_message_hook;
        let conn_hook = self.on_connected_hook;

        let pair_label = cfg
            .pair_phone
            .as_deref()
            .map(|p| match &cfg.pair_custom_code {
                Some(code) => format!("Pairing Code ({p} | {code})"),
                None => format!("Pairing Code ({p})"),
            })
            .unwrap_or_else(|| "Scan QR Code".to_string());

        println!("==================================================");
        println!("  🦀 {} (MallzDev-rust-engine v{})", cfg.bot_name, env!("CARGO_PKG_VERSION"));
        println!("  📦 Core    : whatsapp-rust 0.8 (SQLite)");
        println!("  💾 Storage : {}", cfg.db_path);
        println!("  ⚡ Prefix  : {}", cfg.prefixes.join(" "));
        println!("  🧩 Command : {} terdaftar", summaries.len());
        println!("  🔐 Login   : {pair_label}");
        println!("==================================================\n");

        let backend = SqliteStore::open(&cfg.db_path)
            .await
            .map_err(|e| EngineError::Storage(e.to_string()))?;

        let mut builder = Bot::builder().with_backend(backend);

        if let Some(ref phone) = cfg.pair_phone {
            builder = builder.with_pair_code(PairCodeOptions {
                phone_number: phone.clone(),
                custom_code: cfg.pair_custom_code.clone(),
                ..Default::default()
            });
        }

        let print_qr = cfg.print_qr;
        let bot_name_conn = cfg.bot_name.clone();
        let cfg_msg = Arc::clone(&cfg);

        let bot = builder
            .on_qr_code(move |code_str, timeout| async move {
                if !print_qr {
                    return;
                }
                println!(
                    "\n📱 Scan QR Code WhatsApp ini (berlaku {} detik):",
                    timeout.as_secs()
                );
                match QrCode::new(code_str.as_bytes()) {
                    Ok(code) => {
                        let art = code
                            .render::<unicode::Dense1x2>()
                            .dark_color(unicode::Dense1x2::Light)
                            .light_color(unicode::Dense1x2::Dark)
                            .build();
                        println!("{art}");
                    }
                    Err(_) => println!("QR Data: {code_str}"),
                }
            })
            .on_pair_code(|code, _timeout| async move {
                println!("\n🔑 KODE PAIRING WHATSAPP: {code}");
                println!("   Buka WhatsApp > Perangkat Tertaut > Tautkan dengan nomor telepon\n");
            })
            .on_pair_code_error(|err, _client| async move {
                eprintln!("\n⚠️ Gagal request Pairing Code: {err:?}\n");
            })
            .on_connected(move |client| {
                let name = bot_name_conn.clone();
                let hook = conn_hook.clone();
                async move {
                    println!("✅ [{name}] Terhubung ke WhatsApp! Bot siap menerima pesan.");
                    if let Some(cb) = hook {
                        cb(client).await;
                    }
                }
            })
            .on_logged_out(|_info| async move {
                eprintln!(
                    "⚠️ Sesi WhatsApp telah logout. Hapus file database (.db) untuk login ulang."
                );
            })
            .on_message(move |raw_ctx| {
                let cfg = Arc::clone(&cfg_msg);
                let router = Arc::clone(&router);
                let summaries = Arc::clone(&summaries);
                let media_cache = Arc::clone(&media_cache);
                let hook = msg_hook.clone();

                async move {
                    // Simpan payload media asli (termasuk View-Once) ke cache agar bisa di-download saat di-reply!
                    if media::detect_media_kind(&raw_ctx.message).is_some() {
                        media_cache.insert(
                            raw_ctx.info.id.to_string(),
                            (*raw_ctx.message).clone(),
                        );
                    }

                    if cfg.ignore_self && raw_ctx.info.source.is_from_me {
                        return;
                    }

                    let body = media::extract_body(&raw_ctx.message).unwrap_or_default();
                    let parsed = Router::parse_command(&body, &cfg.prefixes);

                    // Kalau bukan command dan tidak ada raw message hook, skip hemat CPU
                    if parsed.is_none() && hook.is_none() {
                        return;
                    }

                    let mut ctx = Ctx::new(
                        raw_ctx,
                        Arc::clone(&cfg),
                        body,
                        summaries,
                        media_cache,
                    )
                    .await;

                    if let Some((prefix, cmd_name, args, args_text)) = parsed {
                        ctx = ctx.with_command_parts(prefix, cmd_name, args, args_text);
                        println!(
                            "[CMD] {} ({}){} di {} -> {}{} {}",
                            ctx.push_name(),
                            ctx.sender().display_label(),
                            if ctx.is_owner() { " [OWNER]" } else { "" },
                            ctx.chat_jid(),
                            ctx.prefix,
                            ctx.command,
                            ctx.args_text
                        );
                        if let Ok(true) = router.dispatch(ctx.clone()).await {
                            return;
                        }
                    }

                    if let Some(cb) = hook {
                        if let Err(err) = cb(ctx).await {
                            eprintln!("[MallzEngine][ERR] on_message hook gagal: {err}");
                        }
                    }
                }
            })
            .build()
            .await
            .map_err(|e| EngineError::Client(e.to_string()))?;

        let client = bot.client();
        let handle = bot.spawn();
        tokio::pin!(handle);

        tokio::select! {
            reason = &mut handle => {
                println!("ℹ️ Bot berhenti dengan alasan: {reason:?}");
            }
            _ = tokio::signal::ctrl_c() => {
                println!("\n🛑 Ctrl+C diterima, mematikan {} dengan rapi...", cfg.bot_name);
                let _ = client.shutdown().await;
            }
        }

        Ok(())
    }
}
