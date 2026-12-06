use std::sync::Arc;
use std::time::Duration;

use whatsapp_rust::prelude::*;
use whatsapp_rust::waproto::whatsapp as wa;
use whatsapp_rust::{
    GroupMetadata, GroupSubject, ProfilePictureRequest, ProfilePictureTarget, ProfilePictureType,
};

use crate::config::EngineConfig;
use crate::error::{EngineError, EngineResult};
use crate::identity::{SenderIdentity, jid_from_phone};
use crate::interactive::{CarouselBuilder, InteractiveBuilder};
use crate::media::{
    self, DownloadedMedia, MediaKind, MediaMessageCache, build_audio_message,
    build_document_message, build_image_message, build_sticker_message, build_video_message,
};
use crate::router::CommandSummary;

/// Informasi pesan yang di-reply (quoted).
#[derive(Debug, Clone)]
pub struct QuotedMessage {
    pub stanza_id: Option<String>,
    pub participant: Option<String>,
    pub message: wa::Message,
    pub body: Option<String>,
    pub media_kind: Option<MediaKind>,
}

/// Konteks pesan ergonomis gaya `zapo-js` milik `MallzDev-rust-engine`.
///
/// Menyediakan 1-baris helper untuk reply, kirim media, download media/quoted,
/// auto-resolve LID ↔ nomor HP, cek owner, cek admin grup, manajemen grup, dsb.
#[derive(Clone)]
pub struct Ctx {
    raw: MessageContext,
    config: Arc<EngineConfig>,
    sender: SenderIdentity,
    body: String,
    pub prefix: String,
    pub command: String,
    pub args: Vec<String>,
    pub args_text: String,
    registered_commands: Arc<Vec<CommandSummary>>,
    media_cache: Arc<MediaMessageCache>,
}

impl Ctx {
    pub(crate) async fn new(
        raw: MessageContext,
        config: Arc<EngineConfig>,
        body: String,
        registered_commands: Arc<Vec<CommandSummary>>,
        media_cache: Arc<MediaMessageCache>,
    ) -> Self {
        let sender = SenderIdentity::resolve(&raw).await;
        Self {
            raw,
            config,
            sender,
            body,
            prefix: String::new(),
            command: String::new(),
            args: Vec::new(),
            args_text: String::new(),
            registered_commands,
            media_cache,
        }
    }

    pub(crate) fn with_command_parts(
        mut self,
        prefix: String,
        command: String,
        args: Vec<String>,
        args_text: String,
    ) -> Self {
        self.prefix = prefix;
        self.command = command;
        self.args = args;
        self.args_text = args_text;
        self
    }

    // ─── Info Dasar & Identitas ───────────────────────────────────────────────

    /// Akses `MessageContext` asli milik `whatsapp-rust` jika butuh fitur low-level.
    pub fn raw(&self) -> &MessageContext {
        &self.raw
    }

    /// Akses `Arc<Client>` asli milik `whatsapp-rust`.
    pub fn client(&self) -> &Arc<Client> {
        &self.raw.client
    }

    /// Konfigurasi engine yang sedang aktif.
    pub fn config(&self) -> &EngineConfig {
        &self.config
    }

    /// Daftar semua command yang terdaftar di router (berguna untuk bikin `.menu` otomatis).
    pub fn commands(&self) -> &[CommandSummary] {
        &self.registered_commands
    }

    /// Teks pesan atau caption media.
    pub fn body(&self) -> &str {
        &self.body
    }

    /// Argumen ke-`idx` (0-indexed), misal `ctx.arg(0)`.
    pub fn arg(&self, idx: usize) -> Option<&str> {
        self.args.get(idx).map(String::as_str)
    }

    /// Nama tampilan WhatsApp pengirim (`pushName`).
    pub fn push_name(&self) -> String {
        if self.raw.info.push_name.is_empty() {
            "User".to_string()
        } else {
            self.raw.info.push_name.to_string()
        }
    }

    /// JID chat (bisa private `@lid`/`@s.whatsapp.net` atau grup `@g.us`).
    pub fn chat_jid(&self) -> &Jid {
        &self.raw.info.source.chat
    }

    /// Apakah pesan datang dari grup.
    pub fn is_group(&self) -> bool {
        self.raw.info.source.is_group
    }

    /// Apakah pesan datang dari private chat.
    pub fn is_private(&self) -> bool {
        !self.is_group()
    }

    /// Apakah pesan dikirim oleh bot sendiri.
    pub fn is_from_me(&self) -> bool {
        self.raw.info.source.is_from_me
    }

    /// Identitas pengirim yang sudah auto-resolved (PN + LID).
    pub fn sender(&self) -> &SenderIdentity {
        &self.sender
    }

    /// Nomor HP murni pengirim (misal `"6281234567890"`), otomatis di-resolve dari LID.
    pub fn sender_pn(&self) -> Option<&str> {
        self.sender.phone.as_deref()
    }

    /// JID nomor HP pengirim (`628xxx@s.whatsapp.net`), jika berhasil di-resolve.
    pub fn sender_pn_jid(&self) -> Option<String> {
        self.sender.pn_jid()
    }

    /// JID LID pengirim (`126xxx@lid`), jika ada.
    pub fn sender_lid_jid(&self) -> Option<String> {
        self.sender.lid_jid()
    }

    /// Cek apakah pengirim adalah Owner (otomatis cocokkan PN maupun LID!).
    pub fn is_owner(&self) -> bool {
        self.sender.matches_any(&self.config.owner_numbers)
    }

    /// Daftar JID yang di-mention di pesan ini.
    pub fn mentioned_jids(&self) -> Vec<String> {
        media::extract_context_info(&self.raw.message)
            .map(|c| c.mentioned_jid.clone())
            .unwrap_or_default()
    }

    /// Ambil pesan yang sedang di-reply (quoted), jika ada.
    pub fn quoted(&self) -> Option<QuotedMessage> {
        let ci = media::extract_context_info(&self.raw.message)?;
        let qmsg = ci.quoted_message.as_option()?.clone();
        let body = media::extract_body(&qmsg);
        let media_kind = media::detect_media_kind(&qmsg);
        Some(QuotedMessage {
            stanza_id: ci.stanza_id.clone(),
            participant: ci.participant.clone(),
            message: qmsg,
            body,
            media_kind,
        })
    }

    /// Jenis media pada pesan ini (jika ada).
    pub fn media_kind(&self) -> Option<MediaKind> {
        media::detect_media_kind(&self.raw.message)
    }

    /// ID tombol / list row jika pesan ini berasal dari klik tombol interaktif.
    pub fn button_id(&self) -> Option<String> {
        crate::interactive::extract_button_id(&self.raw.message)
    }

    // ─── Kirim Pesan & Reaksi (1 Baris!) ──────────────────────────────────────

    /// Balas pesan dengan quote (reply langsung ke pesan pengirim).
    pub async fn reply(&self, text: impl Into<String>) -> EngineResult<SendResult> {
        self.raw
            .reply_quoting(text.into())
            .await
            .map_err(|e| EngineError::Client(e.to_string()))
    }

    /// Kirim teks biasa di chat yang sama tanpa quote.
    pub async fn send_text(&self, text: impl Into<String>) -> EngineResult<SendResult> {
        self.raw
            .reply(text.into())
            .await
            .map_err(|e| EngineError::Client(e.to_string()))
    }

    /// Kirim teks dengan quote + mention beberapa JID.
    pub async fn reply_mentions(
        &self,
        text: impl Into<String>,
        mentions: Vec<String>,
    ) -> EngineResult<SendResult> {
        let mut q = self.raw.build_quote_context();
        q.mentioned_jid = mentions;
        let msg = wa::Message::text_with_context(text, q);
        self.raw
            .send_message(msg)
            .await
            .map_err(|e| EngineError::Client(e.to_string()))
    }

    /// Kirim teks ke chat/nomor JID lain (contoh kirim ke owner atau broadcast).
    pub async fn send_to(&self, to: &Jid, text: impl Into<String>) -> EngineResult<SendResult> {
        let msg = wa::Message::text(text);
        self.raw
            .client
            .send(SendRequest::new(to, msg))
            .await
            .map_err(|e| EngineError::Client(e.to_string()))
    }

    /// Kirim teks langsung ke nomor HP (misal `"6281234567890"`).
    pub async fn send_to_phone(
        &self,
        phone: &str,
        text: impl Into<String>,
    ) -> EngineResult<SendResult> {
        let jid = jid_from_phone(phone)
            .ok_or_else(|| EngineError::Config(format!("Nomor HP tidak valid: {phone}")))?;
        self.send_to(&jid, text).await
    }

    /// Kirim gambar (reply quoting) dari bytes.
    pub async fn reply_image(
        &self,
        bytes: Vec<u8>,
        mimetype: impl Into<String>,
        caption: Option<String>,
    ) -> EngineResult<SendResult> {
        let msg = build_image_message(
            &self.raw.client,
            bytes,
            mimetype,
            caption,
            Some(self.raw.build_quote_context()),
        )
        .await?;
        self.raw
            .send_message(msg)
            .await
            .map_err(|e| EngineError::Client(e.to_string()))
    }

    /// Kirim video (reply quoting) dari bytes.
    pub async fn reply_video(
        &self,
        bytes: Vec<u8>,
        mimetype: impl Into<String>,
        caption: Option<String>,
        gif_playback: bool,
    ) -> EngineResult<SendResult> {
        let msg = build_video_message(
            &self.raw.client,
            bytes,
            mimetype,
            caption,
            gif_playback,
            Some(self.raw.build_quote_context()),
        )
        .await?;
        self.raw
            .send_message(msg)
            .await
            .map_err(|e| EngineError::Client(e.to_string()))
    }

    /// Kirim audio atau voice note (`ptt = true`) dari bytes.
    pub async fn reply_audio(
        &self,
        bytes: Vec<u8>,
        mimetype: impl Into<String>,
        ptt: bool,
    ) -> EngineResult<SendResult> {
        let msg = build_audio_message(
            &self.raw.client,
            bytes,
            mimetype,
            ptt,
            Some(self.raw.build_quote_context()),
        )
        .await?;
        self.raw
            .send_message(msg)
            .await
            .map_err(|e| EngineError::Client(e.to_string()))
    }

    /// Kirim stiker WebP (reply quoting) dari bytes.
    pub async fn reply_sticker(
        &self,
        bytes: Vec<u8>,
        is_animated: bool,
    ) -> EngineResult<SendResult> {
        let msg = build_sticker_message(
            &self.raw.client,
            bytes,
            is_animated,
            Some(self.raw.build_quote_context()),
        )
        .await?;
        self.raw
            .send_message(msg)
            .await
            .map_err(|e| EngineError::Client(e.to_string()))
    }

    /// Kirim dokumen/file (reply quoting) dari bytes.
    pub async fn reply_document(
        &self,
        bytes: Vec<u8>,
        mimetype: impl Into<String>,
        filename: impl Into<String>,
        caption: Option<String>,
    ) -> EngineResult<SendResult> {
        let msg = build_document_message(
            &self.raw.client,
            bytes,
            mimetype,
            filename,
            caption,
            Some(self.raw.build_quote_context()),
        )
        .await?;
        self.raw
            .send_message(msg)
            .await
            .map_err(|e| EngineError::Client(e.to_string()))
    }

    /// Kirim pesan Button Interaktif (reply quoting) — otomatis injeksi `<biz>` node!
    pub async fn reply_interactive(
        &self,
        builder: InteractiveBuilder,
    ) -> EngineResult<SendResult> {
        let msg = builder
            .build_message(&self.raw.client, Some(self.raw.build_quote_context()))
            .await?;
        self.raw
            .send_message(msg)
            .await
            .map_err(|e| EngineError::Client(e.to_string()))
    }

    /// Kirim pesan Button Interaktif tanpa quote.
    pub async fn send_interactive(
        &self,
        builder: InteractiveBuilder,
    ) -> EngineResult<SendResult> {
        let msg = builder.build_message(&self.raw.client, None).await?;
        self.raw
            .send_message(msg)
            .await
            .map_err(|e| EngineError::Client(e.to_string()))
    }

    /// Kirim pesan Carousel Cards (reply quoting) — otomatis injeksi `<biz>` node!
    pub async fn reply_carousel(&self, builder: CarouselBuilder) -> EngineResult<SendResult> {
        let msg = builder
            .build_message(&self.raw.client, Some(self.raw.build_quote_context()))
            .await?;
        self.raw
            .send_message(msg)
            .await
            .map_err(|e| EngineError::Client(e.to_string()))
    }

    /// Kirim pesan Carousel Cards tanpa quote.
    pub async fn send_carousel(&self, builder: CarouselBuilder) -> EngineResult<SendResult> {
        let msg = builder.build_message(&self.raw.client, None).await?;
        self.raw
            .send_message(msg)
            .await
            .map_err(|e| EngineError::Client(e.to_string()))
    }

    /// Beri reaksi emoji ke pesan pengirim (contoh `"⏳"`, `"✅"`, `"🔥"`).
    pub async fn react(&self, emoji: &str) -> EngineResult<SendResult> {
        self.raw
            .react(emoji)
            .await
            .map_err(|e| EngineError::Client(e.to_string()))
    }

    /// Hapus reaksi emoji bot dari pesan pengirim.
    pub async fn unreact(&self) -> EngineResult<SendResult> {
        self.react("").await
    }

    /// Kirim status "sedang mengetik..." ke chat ini.
    pub async fn typing(&self) -> EngineResult<()> {
        self.raw
            .client
            .chatstate()
            .send_composing(self.chat_jid())
            .await
            .map_err(|e| EngineError::Client(e.to_string()))
    }

    /// Kirim status "sedang merekam audio..." ke chat ini.
    pub async fn recording(&self) -> EngineResult<()> {
        self.raw
            .client
            .chatstate()
            .send_recording(self.chat_jid())
            .await
            .map_err(|e| EngineError::Client(e.to_string()))
    }

    /// Hentikan status mengetik/merekam.
    pub async fn paused(&self) -> EngineResult<()> {
        self.raw
            .client
            .chatstate()
            .send_paused(self.chat_jid())
            .await
            .map_err(|e| EngineError::Client(e.to_string()))
    }

    // ─── Download Media ───────────────────────────────────────────────────────

    /// Download media dari pesan ini langsung.
    pub async fn download_media(&self) -> EngineResult<DownloadedMedia> {
        media::download_from_message(&self.raw.client, &self.raw.message).await
    }

    /// Download media dari pesan yang sedang di-reply (quoted).
    /// Otomatis mengambil salinan media asli dari cache engine jika WhatsApp
    /// men-strip `media_key` / `file_sha256` pada pesan View-Once!
    pub async fn download_quoted_media(&self) -> EngineResult<DownloadedMedia> {
        let quoted = self
            .quoted()
            .ok_or_else(|| EngineError::Media("Tidak ada pesan yang di-reply".to_string()))?;

        // Prioritaskan pesan asli dari cache (utuh dengan media_key & sha256 untuk View-Once!)
        if let Some(ref sid) = quoted.stanza_id {
            if let Some(cached_msg) = self.media_cache.get(sid) {
                if let Ok(dl) = media::download_from_message(&self.raw.client, &cached_msg).await {
                    return Ok(dl);
                }
            }
        }

        media::download_from_message(&self.raw.client, &quoted.message)
            .await
            .map_err(|err| {
                let s = err.to_string();
                if s.contains("Missing file_sha256") || s.contains("media reference") {
                    EngineError::Media(
                        "Kunci media tidak tersedia (pesan View-Once sudah di-strip WhatsApp / dikirim sebelum bot online). Kirim View-Once baru saat bot aktif lalu reply lagi!".to_string(),
                    )
                } else {
                    err
                }
            })
    }

    /// Download media dari pesan ini, atau otomatis fallback ke pesan yang di-reply
    /// (persis pola `const q = m.quoted || m` di bot WA, termasuk View-Once!).
    pub async fn download_any_media(&self) -> EngineResult<DownloadedMedia> {
        if self.media_kind().is_some() {
            return self.download_media().await;
        }
        if let Some(q) = self.quoted() {
            let has_cached = q
                .stanza_id
                .as_deref()
                .and_then(|sid| self.media_cache.get(sid))
                .is_some();
            if q.media_kind.is_some() || has_cached {
                return self.download_quoted_media().await;
            }
        }
        Err(EngineError::Media(
            "Kirim atau reply gambar/video/audio/stiker/dokumen terlebih dahulu".to_string(),
        ))
    }

    // ─── Helper Grup ──────────────────────────────────────────────────────────

    /// Ambil metadata grup saat ini (nama, deskripsi, peserta, admin).
    pub async fn group_metadata(&self) -> EngineResult<GroupMetadata> {
        if !self.is_group() {
            return Err(EngineError::Group("Bukan di dalam grup".to_string()));
        }
        self.raw
            .client
            .groups()
            .fetch_metadata(self.chat_jid())
            .await
            .map_err(|e| EngineError::Group(e.to_string()))
    }

    /// Cek apakah pengirim adalah admin grup (otomatis cocokkan PN maupun LID!).
    pub async fn is_sender_admin(&self) -> EngineResult<bool> {
        let meta = self.group_metadata().await?;
        Ok(meta.participants.iter().any(|p| {
            p.is_admin()
                && (self.sender.matches_jid(&p.jid)
                    || p.phone_number
                        .as_ref()
                        .is_some_and(|pn| self.sender.matches_jid(pn))
                    || p.lid
                        .as_ref()
                        .is_some_and(|lid| self.sender.matches_jid(lid)))
        }))
    }

    /// Cek apakah bot sendiri adalah admin grup (otomatis cocokkan PN & LID bot!).
    pub async fn is_bot_admin(&self) -> EngineResult<bool> {
        let meta = self.group_metadata().await?;
        let own_pn = self.raw.client.pn();
        let own_lid = self.raw.client.lid();
        Ok(meta.participants.iter().any(|p| {
            if !p.is_admin() {
                return false;
            }
            let match_jid = |target: &Jid| {
                p.jid.user == target.user
                    || p.phone_number.as_ref().is_some_and(|x| x.user == target.user)
                    || p.lid.as_ref().is_some_and(|x| x.user == target.user)
            };
            own_pn.as_ref().is_some_and(match_jid) || own_lid.as_ref().is_some_and(match_jid)
        }))
    }

    /// Kick peserta dari grup saat ini.
    pub async fn group_kick(&self, targets: &[Jid]) -> EngineResult<()> {
        if !self.is_group() {
            return Err(EngineError::Group("Bukan di dalam grup".to_string()));
        }
        self.raw
            .client
            .groups()
            .remove_participants(self.chat_jid().clone(), targets)
            .await
            .map_err(|e| EngineError::Group(e.to_string()))?;
        Ok(())
    }

    /// Tambahkan peserta ke grup saat ini.
    pub async fn group_add(&self, targets: &[Jid]) -> EngineResult<()> {
        if !self.is_group() {
            return Err(EngineError::Group("Bukan di dalam grup".to_string()));
        }
        self.raw
            .client
            .groups()
            .add_participants(self.chat_jid().clone(), targets)
            .await
            .map_err(|e| EngineError::Group(e.to_string()))?;
        Ok(())
    }

    /// Jadikan peserta sebagai admin grup.
    pub async fn group_promote(&self, targets: &[Jid]) -> EngineResult<()> {
        if !self.is_group() {
            return Err(EngineError::Group("Bukan di dalam grup".to_string()));
        }
        self.raw
            .client
            .groups()
            .promote_participants(self.chat_jid().clone(), targets)
            .await
            .map_err(|e| EngineError::Group(e.to_string()))?;
        Ok(())
    }

    /// Turunkan admin grup menjadi anggota biasa.
    pub async fn group_demote(&self, targets: &[Jid]) -> EngineResult<()> {
        if !self.is_group() {
            return Err(EngineError::Group("Bukan di dalam grup".to_string()));
        }
        self.raw
            .client
            .groups()
            .demote_participants(self.chat_jid().clone(), targets)
            .await
            .map_err(|e| EngineError::Group(e.to_string()))?;
        Ok(())
    }

    /// Ambil link undangan grup saat ini (`reset = true` untuk revoke link lama).
    pub async fn group_invite_link(&self, reset: bool) -> EngineResult<String> {
        if !self.is_group() {
            return Err(EngineError::Group("Bukan di dalam grup".to_string()));
        }
        self.raw
            .client
            .groups()
            .get_invite_link(self.chat_jid().clone(), reset)
            .await
            .map_err(|e| EngineError::Group(e.to_string()))
    }

    /// Ubah nama/subjek grup saat ini.
    pub async fn group_set_subject(&self, subject: impl Into<String>) -> EngineResult<()> {
        if !self.is_group() {
            return Err(EngineError::Group("Bukan di dalam grup".to_string()));
        }
        let subj = GroupSubject::new(subject.into())
            .map_err(|e| EngineError::Group(e.to_string()))?;
        self.raw
            .client
            .groups()
            .set_subject(self.chat_jid().clone(), subj)
            .await
            .map_err(|e| EngineError::Group(e.to_string()))
    }

    /// Buka/tutup grup (`only_admins = true` berarti hanya admin yang bisa kirim pesan).
    pub async fn group_set_announce(&self, only_admins: bool) -> EngineResult<()> {
        if !self.is_group() {
            return Err(EngineError::Group("Bukan di dalam grup".to_string()));
        }
        self.raw
            .client
            .groups()
            .set_announce(self.chat_jid().clone(), only_admins)
            .await
            .map_err(|e| EngineError::Group(e.to_string()))
    }

    // ─── Utilitas ─────────────────────────────────────────────────────────────

    /// Ambil URL foto profil kontak atau grup.
    pub async fn profile_picture_url(&self, jid: &Jid) -> EngineResult<Option<String>> {
        let target = if jid.server == Server::Group {
            ProfilePictureTarget::Group(jid)
        } else {
            ProfilePictureTarget::Contact(jid)
        };
        let req = ProfilePictureRequest::new(target, ProfilePictureType::Full);
        let outcome = self
            .raw
            .client
            .pictures()
            .lookup(req)
            .await
            .map_err(|e| EngineError::Client(e.to_string()))?;
        Ok(outcome.into_found().map(|pic| pic.url))
    }

    /// Durasi bot berjalan sejak startup.
    pub fn uptime(&self) -> Duration {
        self.config.started_at.elapsed()
    }

    /// Format uptime cantik Bahasa Indonesia (contoh `"2j 15m 4d"`).
    pub fn uptime_human(&self) -> String {
        format_uptime(self.uptime())
    }

    /// Penggunaan RAM proses bot saat ini (MB) via Linux `/proc/self/status`.
    pub fn ram_mb(&self) -> Option<f64> {
        read_process_rss_mb()
    }
}

/// Format `Duration` menjadi string ringkas Bahasa Indonesia (`1h 2j 3m 4d`).
pub fn format_uptime(dur: Duration) -> String {
    let total = dur.as_secs();
    let days = total / 86400;
    let hours = (total % 86400) / 3600;
    let mins = (total % 3600) / 60;
    let secs = total % 60;
    if days > 0 {
        format!("{days}h {hours}j {mins}m {secs}d")
    } else if hours > 0 {
        format!("{hours}j {mins}m {secs}d")
    } else if mins > 0 {
        format!("{mins}m {secs}d")
    } else {
        format!("{secs}d")
    }
}

/// Baca penggunaan RAM (VmRSS) proses ini langsung dari `/proc/self/status` di Linux.
pub fn read_process_rss_mb() -> Option<f64> {
    let text = std::fs::read_to_string("/proc/self/status").ok()?;
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix("VmRSS:") {
            let kb: f64 = rest.split_whitespace().next()?.parse().ok()?;
            return Some(kb / 1024.0);
        }
    }
    None
}
