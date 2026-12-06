//! # MallzDev-rust-engine
//!
//! Engine & SDK WhatsApp Bot Rust ergonomis (gaya `zapo-js`) di atas `whatsapp-rust`.
//!
//! Fitur bawaan:
//! - Auto-resolve **LID ↔ Nomor HP (PN)** (stanza + cache + SQLite)
//! - Helper 1 baris untuk reply, kirim/download media (foto, video, audio/VN, stiker, dokumen), react, typing
//! - Helper grup lengkap (metadata, cek admin otomatis LID/PN, kick, add, promote, demote, invite link)
//! - Command Router modular dengan guard `owner_only`, `group_only`, `private_only`, `admin_only`, `bot_admin_only`, dan `cooldown`
//! - Pairing Code custom 8 karakter & QR Code terminal otomatis

pub mod config;
pub mod context;
pub mod engine;
pub mod error;
pub mod identity;
pub mod interactive;
pub mod media;
pub mod router;

pub use whatsapp_rust;
pub use whatsapp_rust::waproto::whatsapp as wa;

pub mod prelude {
    pub use crate::config::EngineConfig;
    pub use crate::context::{Ctx, QuotedMessage, format_uptime, read_process_rss_mb};
    pub use crate::engine::MallzEngine;
    pub use crate::error::{EngineError, EngineResult};
    pub use crate::identity::{SenderIdentity, clean_digits, jid_from_phone};
    pub use crate::interactive::{
        Button, CarouselBuilder, InteractiveBuilder, InteractiveMedia, ListRow, ListSection,
    };
    pub use crate::media::{DownloadedMedia, MediaKind};
    pub use crate::router::{CommandSpec, CommandSummary, Router};
    pub use whatsapp_rust::Jid;
    pub use whatsapp_rust::waproto::whatsapp as wa;
}
