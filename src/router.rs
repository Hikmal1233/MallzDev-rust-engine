use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::time::Instant;

use crate::context::Ctx;
use crate::error::EngineResult;

pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;
pub type CommandHandler = Arc<dyn Fn(Ctx) -> BoxFuture<'static, EngineResult<()>> + Send + Sync>;

/// Metadata ringkas command (untuk ditampilkan di `.menu` otomatis).
#[derive(Debug, Clone)]
pub struct CommandSummary {
    pub name: String,
    pub aliases: Vec<String>,
    pub desc: String,
    pub usage: String,
    pub category: String,
    pub owner_only: bool,
    pub group_only: bool,
    pub private_only: bool,
    pub admin_only: bool,
    pub bot_admin_only: bool,
    pub cooldown_secs: u64,
}

/// Spesifikasi command (builder ergonomis untuk daftar command di `Router`).
#[derive(Debug, Clone)]
pub struct CommandSpec {
    pub name: String,
    pub aliases: Vec<String>,
    pub desc: String,
    pub usage: String,
    pub category: String,
    pub owner_only: bool,
    pub group_only: bool,
    pub private_only: bool,
    pub admin_only: bool,
    pub bot_admin_only: bool,
    pub cooldown_secs: u64,
}

impl CommandSpec {
    pub fn new(name: impl Into<String>) -> Self {
        let name = name.into().to_lowercase();
        Self {
            usage: name.clone(),
            name,
            aliases: Vec::new(),
            desc: String::new(),
            category: "Umum".to_string(),
            owner_only: false,
            group_only: false,
            private_only: false,
            admin_only: false,
            bot_admin_only: false,
            cooldown_secs: 0,
        }
    }

    pub fn aliases<I, S>(mut self, aliases: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.aliases = aliases
            .into_iter()
            .map(|a| a.into().to_lowercase())
            .collect();
        self
    }

    pub fn desc(mut self, desc: impl Into<String>) -> Self {
        self.desc = desc.into();
        self
    }

    pub fn usage(mut self, usage: impl Into<String>) -> Self {
        self.usage = usage.into();
        self
    }

    pub fn category(mut self, category: impl Into<String>) -> Self {
        self.category = category.into();
        self
    }

    pub fn owner_only(mut self) -> Self {
        self.owner_only = true;
        self
    }

    pub fn group_only(mut self) -> Self {
        self.group_only = true;
        self
    }

    pub fn private_only(mut self) -> Self {
        self.private_only = true;
        self
    }

    pub fn admin_only(mut self) -> Self {
        self.group_only = true;
        self.admin_only = true;
        self
    }

    pub fn bot_admin_only(mut self) -> Self {
        self.group_only = true;
        self.bot_admin_only = true;
        self
    }

    pub fn cooldown(mut self, secs: u64) -> Self {
        self.cooldown_secs = secs;
        self
    }

    fn summary(&self) -> CommandSummary {
        CommandSummary {
            name: self.name.clone(),
            aliases: self.aliases.clone(),
            desc: self.desc.clone(),
            usage: self.usage.clone(),
            category: self.category.clone(),
            owner_only: self.owner_only,
            group_only: self.group_only,
            private_only: self.private_only,
            admin_only: self.admin_only,
            bot_admin_only: self.bot_admin_only,
            cooldown_secs: self.cooldown_secs,
        }
    }
}

struct RegisteredCommand {
    spec: CommandSpec,
    handler: CommandHandler,
}

/// Router command modular dengan built-in guard (`owner_only`, `group_only`,
/// `admin_only`, `bot_admin_only`, dan `cooldown` per user).
#[derive(Default)]
pub struct Router {
    entries: Vec<Arc<RegisteredCommand>>,
    lookup: HashMap<String, Arc<RegisteredCommand>>,
    cooldowns: Mutex<HashMap<(String, String), Instant>>,
}

impl Router {
    pub fn new() -> Self {
        Self::default()
    }

    /// Daftarkan command baru dengan closure/async fn.
    ///
    /// ```ignore
    /// router.command(
    ///     CommandSpec::new("ping").aliases(["p", "speed"]).desc("Cek respon"),
    ///     |ctx| async move {
    ///         ctx.reply("Pong!").await?;
    ///         Ok(())
    ///     },
    /// );
    /// ```
    pub fn command<F, Fut>(&mut self, spec: CommandSpec, handler: F) -> &mut Self
    where
        F: Fn(Ctx) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = EngineResult<()>> + Send + 'static,
    {
        let entry = Arc::new(RegisteredCommand {
            spec,
            handler: Arc::new(move |ctx| Box::pin(handler(ctx))),
        });

        self.lookup
            .insert(entry.spec.name.clone(), Arc::clone(&entry));
        for alias in &entry.spec.aliases {
            self.lookup.insert(alias.clone(), Arc::clone(&entry));
        }
        self.entries.push(entry);
        self
    }

    /// Ambil daftar ringkasan seluruh command yang sudah terdaftar.
    pub fn summaries(&self) -> Vec<CommandSummary> {
        self.entries.iter().map(|e| e.spec.summary()).collect()
    }

    /// Parse prefix & command dari isi teks pesan.
    pub fn parse_command<'a>(
        body: &'a str,
        prefixes: &'a [String],
    ) -> Option<(String, String, Vec<String>, String)> {
        let trimmed = body.trim();
        if trimmed.is_empty() {
            return None;
        }

        let matched_prefix = prefixes.iter().find(|p| trimmed.starts_with(p.as_str()))?;
        let without_prefix = trimmed[matched_prefix.len()..].trim();
        if without_prefix.is_empty() {
            return None;
        }

        let mut parts = without_prefix.split_whitespace();
        let raw_cmd = parts.next()?;
        let name = raw_cmd.to_lowercase();
        let args: Vec<String> = parts.map(|s| s.to_string()).collect();
        let args_text = without_prefix[raw_cmd.len()..].trim().to_string();

        Some((matched_prefix.clone(), name, args, args_text))
    }

    /// Dispatch command masuk beserta seluruh pengecekan guard & cooldown.
    pub async fn dispatch(&self, ctx: Ctx) -> EngineResult<bool> {
        let Some(entry) = self.lookup.get(&ctx.command).cloned() else {
            return Ok(false);
        };

        let spec = &entry.spec;

        if spec.owner_only && !ctx.is_owner() {
            let _ = ctx
                .reply("⛔ Perintah ini khusus untuk *Owner Bot*!")
                .await;
            return Ok(true);
        }

        if spec.group_only && !ctx.is_group() {
            let _ = ctx
                .reply("👥 Perintah ini hanya bisa dipakai di dalam *Grup*!")
                .await;
            return Ok(true);
        }

        if spec.private_only && ctx.is_group() {
            let _ = ctx
                .reply("💬 Perintah ini hanya bisa dipakai di *Private Chat*!")
                .await;
            return Ok(true);
        }

        if spec.admin_only && !ctx.is_owner() {
            match ctx.is_sender_admin().await {
                Ok(true) => {}
                Ok(false) => {
                    let _ = ctx
                        .reply("🛡️ Perintah ini khusus untuk *Admin Grup*!")
                        .await;
                    return Ok(true);
                }
                Err(err) => {
                    let _ = ctx
                        .reply(format!("❌ Gagal cek status admin grup: {err}"))
                        .await;
                    return Ok(true);
                }
            }
        }

        if spec.bot_admin_only {
            match ctx.is_bot_admin().await {
                Ok(true) => {}
                Ok(false) => {
                    let _ = ctx
                        .reply("🤖 Jadikan *Bot sebagai Admin Grup* terlebih dahulu!")
                        .await;
                    return Ok(true);
                }
                Err(err) => {
                    let _ = ctx
                        .reply(format!("❌ Gagal cek status admin bot: {err}"))
                        .await;
                    return Ok(true);
                }
            }
        }

        if spec.cooldown_secs > 0 && !ctx.is_owner() {
            let user_key = ctx.sender().best_number();
            let key = (spec.name.clone(), user_key);
            let now = Instant::now();
            let remaining = if let Ok(mut map) = self.cooldowns.lock() {
                if let Some(&last) = map.get(&key) {
                    let elapsed = now.duration_since(last).as_secs();
                    if elapsed < spec.cooldown_secs {
                        Some(spec.cooldown_secs - elapsed)
                    } else {
                        map.insert(key, now);
                        None
                    }
                } else {
                    map.insert(key, now);
                    None
                }
            } else {
                None
            };

            if let Some(remain) = remaining {
                let _ = ctx
                    .reply(format!(
                        "⏳ Tunggu *{remain} detik* sebelum memakai `{}{}` lagi.",
                        ctx.prefix, spec.name
                    ))
                    .await;
                return Ok(true);
            }
        }

        if ctx.config().auto_typing {
            let _ = ctx.typing().await;
        }

        let cmd_name = ctx.command.clone();
        if let Err(err) = (entry.handler)(ctx.clone()).await {
            eprintln!("[MallzEngine][ERR] Command '{cmd_name}' gagal: {err}");
            let _ = ctx.reply(format!("❌ Terjadi kesalahan: {err}")).await;
        }

        Ok(true)
    }
}
