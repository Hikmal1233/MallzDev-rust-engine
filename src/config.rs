use std::env;
use std::time::Instant;

use crate::identity::clean_digits;

/// Konfigurasi utama `MallzDev-rust-engine`.
/// Bisa dibuat lewat `EngineConfig::from_env()` atau builder chaining.
#[derive(Debug, Clone)]
pub struct EngineConfig {
    pub bot_name: String,
    pub owner_numbers: Vec<String>,
    pub prefixes: Vec<String>,
    pub db_path: String,
    pub pair_phone: Option<String>,
    pub pair_custom_code: Option<String>,
    pub ignore_self: bool,
    pub print_qr: bool,
    pub auto_typing: bool,
    pub started_at: Instant,
}

impl Default for EngineConfig {
    fn default() -> Self {
        Self {
            bot_name: "MallzDev Bot".to_string(),
            owner_numbers: Vec::new(),
            prefixes: vec![".".to_string(), "!".to_string(), "/".to_string(), "#".to_string()],
            db_path: "whatsapp.db".to_string(),
            pair_phone: None,
            pair_custom_code: None,
            ignore_self: true,
            print_qr: true,
            auto_typing: false,
            started_at: Instant::now(),
        }
    }
}

impl EngineConfig {
    /// Load konfigurasi dari file `.env` + environment variables.
    pub fn from_env() -> Self {
        let _ = dotenvy::dotenv();

        let bot_name = env::var("BOT_NAME")
            .ok()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| "MallzDev Bot".to_string());

        let owner_numbers: Vec<String> = env::var("OWNER_NUMBER")
            .unwrap_or_default()
            .split([',', ' ', ';'])
            .map(clean_digits)
            .filter(|s| !s.is_empty())
            .collect();

        let prefixes: Vec<String> = env::var("PREFIXES")
            .unwrap_or_else(|_| ". ! / #".to_string())
            .split_whitespace()
            .map(|s| s.to_string())
            .filter(|s| !s.is_empty())
            .collect();

        let db_path = env::var("DB_PATH")
            .ok()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| "whatsapp.db".to_string());

        let pair_phone = env::var("PAIR_PHONE")
            .ok()
            .map(|s| clean_digits(&s))
            .filter(|s| s.len() >= 8);

        let pair_custom_code = env::var("PAIR_CUSTOM_CODE")
            .ok()
            .map(|s| s.trim().to_uppercase())
            .filter(|s| s.len() == 8);

        let auto_typing = env::var("AUTO_TYPING")
            .ok()
            .map(|s| matches!(s.trim().to_lowercase().as_str(), "1" | "true" | "yes" | "on"))
            .unwrap_or(false);

        Self {
            bot_name,
            owner_numbers,
            prefixes: if prefixes.is_empty() {
                vec![".".to_string()]
            } else {
                prefixes
            },
            db_path,
            pair_phone,
            pair_custom_code,
            ignore_self: true,
            print_qr: true,
            auto_typing,
            started_at: Instant::now(),
        }
    }

    pub fn with_bot_name(mut self, name: impl Into<String>) -> Self {
        self.bot_name = name.into();
        self
    }

    pub fn with_owner(mut self, owner: impl AsRef<str>) -> Self {
        let digits = clean_digits(owner.as_ref());
        if !digits.is_empty() && !self.owner_numbers.contains(&digits) {
            self.owner_numbers.push(digits);
        }
        self
    }

    pub fn with_owners<I, S>(mut self, owners: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        for o in owners {
            self = self.with_owner(o);
        }
        self
    }

    pub fn with_prefixes<I, S>(mut self, prefixes: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        let list: Vec<String> = prefixes
            .into_iter()
            .map(Into::into)
            .filter(|s| !s.is_empty())
            .collect();
        if !list.is_empty() {
            self.prefixes = list;
        }
        self
    }

    pub fn with_db_path(mut self, path: impl Into<String>) -> Self {
        self.db_path = path.into();
        self
    }

    pub fn with_pair_code(mut self, phone: impl AsRef<str>, custom_code: Option<&str>) -> Self {
        let p = clean_digits(phone.as_ref());
        if p.len() >= 8 {
            self.pair_phone = Some(p);
        }
        self.pair_custom_code = custom_code
            .map(|c| c.trim().to_uppercase())
            .filter(|c| c.len() == 8);
        self
    }

    pub fn with_auto_typing(mut self, enabled: bool) -> Self {
        self.auto_typing = enabled;
        self
    }

    pub fn with_ignore_self(mut self, ignore: bool) -> Self {
        self.ignore_self = ignore;
        self
    }

    pub fn with_print_qr(mut self, print_qr: bool) -> Self {
        self.print_qr = print_qr;
        self
    }

    /// Cek apakah nomor/LID cocok dengan daftar owner.
    pub fn is_owner_number(&self, raw: &str) -> bool {
        let clean = clean_digits(raw);
        !clean.is_empty() && self.owner_numbers.iter().any(|o| o == &clean)
    }
}
