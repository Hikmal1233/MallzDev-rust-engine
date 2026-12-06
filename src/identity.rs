use whatsapp_rust::prelude::*;

/// Ambil hanya digit nomor HP/LID dari JID atau string bebas
/// (misal "+62 812-3456-7890" atau "6281234567890:12@s.whatsapp.net" -> "6281234567890").
pub fn clean_digits(raw: &str) -> String {
    raw.split('@')
        .next()
        .unwrap_or("")
        .split(':')
        .next()
        .unwrap_or("")
        .chars()
        .filter(|c| c.is_ascii_digit())
        .collect()
}

/// Konversi nomor HP string (misal "6281234567890" atau "+62 812-3456-7890") jadi `Jid` PN.
pub fn jid_from_phone(phone: &str) -> Option<Jid> {
    let digits = clean_digits(phone);
    if digits.len() < 6 {
        return None;
    }
    Some(Jid::pn(digits))
}

/// Identitas pengirim yang sudah otomatis di-resolve LID ↔ Nomor HP (PN),
/// mirip fitur auto-resolve LID di `zapo-js`.
#[derive(Debug, Clone)]
pub struct SenderIdentity {
    /// JID mentah dari WhatsApp (bisa `@lid` atau `@s.whatsapp.net`).
    pub raw_jid: Jid,
    /// Nomor HP murni tanpa domain (misal `"6281234567890"`), jika berhasil di-resolve.
    pub phone: Option<String>,
    /// User LID murni tanpa domain (misal `"100000012345678"`), jika ada.
    pub lid: Option<String>,
}

impl SenderIdentity {
    /// Resolve nomor HP (PN) & LID pengirim secara otomatis melalui 3 lapis:
    /// 1. Langsung dari `source.sender`
    /// 2. Dari `source.sender_alt` (bawaan stanza WhatsApp)
    /// 3. Dari cache + SQLite `lid_pn_mapping` via `client.get_lid_pn_entry`
    pub async fn resolve(ctx: &MessageContext) -> Self {
        let sender = &ctx.info.source.sender;
        let alt = ctx.info.source.sender_alt.as_ref();
        Self::resolve_from_parts(&ctx.client, sender, alt).await
    }

    /// Resolve sembarang JID (pengirim, quoted, mention, dsb) ke PN + LID.
    pub async fn resolve_jid(client: &Client, jid: &Jid) -> Self {
        Self::resolve_from_parts(client, jid, None).await
    }

    async fn resolve_from_parts(client: &Client, jid: &Jid, alt: Option<&Jid>) -> Self {
        let mut phone: Option<String> = None;
        let mut lid: Option<String> = None;

        if jid.server.is_pn_family() {
            phone = Some(jid.user.to_string());
        } else if jid.server.is_lid_family() {
            lid = Some(jid.user.to_string());
        }

        if let Some(alt_jid) = alt {
            if phone.is_none() && alt_jid.server.is_pn_family() {
                phone = Some(alt_jid.user.to_string());
            }
            if lid.is_none() && alt_jid.server.is_lid_family() {
                lid = Some(alt_jid.user.to_string());
            }
        }

        if phone.is_none() || lid.is_none() {
            if let Ok(Some(entry)) = client.get_lid_pn_entry(jid).await {
                if phone.is_none() && !entry.phone_number.is_empty() {
                    phone = Some(entry.phone_number.to_string());
                }
                if lid.is_none() && !entry.lid.is_empty() {
                    lid = Some(entry.lid.to_string());
                }
            }
        }

        Self {
            raw_jid: jid.clone(),
            phone,
            lid,
        }
    }

    /// JID format nomor HP (`628xxx@s.whatsapp.net`), jika berhasil di-resolve.
    pub fn pn_jid(&self) -> Option<String> {
        self.phone
            .as_ref()
            .map(|p| format!("{p}@s.whatsapp.net"))
    }

    /// JID format LID (`126xxx@lid`), jika ada.
    pub fn lid_jid(&self) -> Option<String> {
        self.lid.as_ref().map(|l| format!("{l}@lid"))
    }

    /// Nomor tampilan terbaik: prioritas nomor HP (`628xxx`), fallback ke user JID mentah.
    pub fn best_number(&self) -> String {
        self.phone
            .clone()
            .unwrap_or_else(|| self.raw_jid.user.to_string())
    }

    /// Format log ringkas: `"628xxx | 126xxx@lid"` jika keduanya ada.
    pub fn display_label(&self) -> String {
        match (&self.phone, &self.lid) {
            (Some(pn), Some(lid)) => format!("{pn} | {lid}@lid"),
            (Some(pn), None) => pn.clone(),
            _ => self.raw_jid.to_string(),
        }
    }

    /// Cek apakah identitas ini cocok dengan salah satu nomor/LID dalam list.
    pub fn matches_any(&self, numbers: &[String]) -> bool {
        if numbers.is_empty() {
            return false;
        }
        if let Some(ref pn) = self.phone {
            let clean = clean_digits(pn);
            if numbers.iter().any(|o| o == &clean) {
                return true;
            }
        }
        if let Some(ref lid) = self.lid {
            let clean = clean_digits(lid);
            if numbers.iter().any(|o| o == &clean) {
                return true;
            }
        }
        let raw_clean = clean_digits(self.raw_jid.user.as_str());
        !raw_clean.is_empty() && numbers.iter().any(|o| o == &raw_clean)
    }

    /// Cek apakah `SenderIdentity` ini mewakili `Jid` tertentu (bandingkan PN maupun LID).
    pub fn matches_jid(&self, other: &Jid) -> bool {
        if self.raw_jid.user == other.user {
            return true;
        }
        if let Some(ref pn) = self.phone {
            if pn.as_str() == other.user.as_str() {
                return true;
            }
        }
        if let Some(ref lid) = self.lid {
            if lid.as_str() == other.user.as_str() {
                return true;
            }
        }
        false
    }
}
