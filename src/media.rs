use std::collections::{HashMap, VecDeque};
use std::sync::Mutex;

use whatsapp_rust::download::{DownloadLimits, MediaType};
use whatsapp_rust::prelude::*;
use whatsapp_rust::upload::UploadOptions;
use whatsapp_rust::waproto::protobuf::MessageField;
use whatsapp_rust::waproto::whatsapp as wa;

use crate::error::{EngineError, EngineResult};

/// Cache ringan in-memory (FIFO ring) untuk menyimpan payload media asli (termasuk View-Once)
/// berdasarkan `message_id`. Diperlukan karena WhatsApp menghapus `media_key` & `file_sha256`
/// dari `quoted_message` saat pesan View-Once di-reply.
#[derive(Debug)]
pub struct MediaMessageCache {
    max_entries: usize,
    inner: Mutex<(VecDeque<String>, HashMap<String, wa::Message>)>,
}

impl MediaMessageCache {
    pub fn new(max_entries: usize) -> Self {
        Self {
            max_entries: max_entries.max(32),
            inner: Mutex::new((VecDeque::new(), HashMap::new())),
        }
    }

    pub fn insert(&self, id: String, msg: wa::Message) {
        if id.is_empty() {
            return;
        }
        if let Ok(mut guard) = self.inner.lock() {
            let (order, map) = &mut *guard;
            if !map.contains_key(&id) {
                while order.len() >= self.max_entries {
                    if let Some(old_id) = order.pop_front() {
                        map.remove(&old_id);
                    }
                }
                order.push_back(id.clone());
            }
            map.insert(id, msg);
        }
    }

    pub fn get(&self, id: &str) -> Option<wa::Message> {
        self.inner
            .lock()
            .ok()
            .and_then(|guard| guard.1.get(id).cloned())
    }
}

/// Jenis media WhatsApp.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaKind {
    Image,
    Video,
    Audio,
    Sticker,
    Document,
}

impl MediaKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            MediaKind::Image => "image",
            MediaKind::Video => "video",
            MediaKind::Audio => "audio",
            MediaKind::Sticker => "sticker",
            MediaKind::Document => "document",
        }
    }
}

/// Hasil download media dari pesan masuk atau pesan yang di-reply (quoted).
#[derive(Debug, Clone)]
pub struct DownloadedMedia {
    pub bytes: Vec<u8>,
    pub kind: MediaKind,
    pub mimetype: String,
    pub caption: Option<String>,
    pub filename: Option<String>,
}

/// Ambil `ContextInfo` (info reply/quoted & mentions) dari berbagai tipe pesan WhatsApp.
pub fn extract_context_info(msg: &wa::Message) -> Option<&wa::ContextInfo> {
    let base = msg.get_base_message();
    if let Some(m) = base.extended_text_message.as_option() {
        return m.context_info.as_option();
    }
    if let Some(m) = base.image_message.as_option() {
        return m.context_info.as_option();
    }
    if let Some(m) = base.video_message.as_option() {
        return m.context_info.as_option();
    }
    if let Some(m) = base.ptv_message.as_option() {
        return m.context_info.as_option();
    }
    if let Some(m) = base.audio_message.as_option() {
        return m.context_info.as_option();
    }
    if let Some(m) = base.document_message.as_option() {
        return m.context_info.as_option();
    }
    if let Some(m) = base.sticker_message.as_option() {
        return m.context_info.as_option();
    }
    None
}

/// Ambil isi teks, caption media, atau ID tombol interaktif yang diklik user.
/// Jika user menekan tombol `quick_reply` / `single_select` dengan `id: ".ping"`,
/// fungsi ini langsung mengembalikan `".ping"` agar Router otomatis mengeksekusinya.
pub fn extract_body(msg: &wa::Message) -> Option<String> {
    if let Some(btn_id) = crate::interactive::extract_button_id(msg) {
        return Some(btn_id);
    }
    if let Some(text) = msg.text_content() {
        let trimmed = text.trim();
        if !trimmed.is_empty() {
            return Some(text.to_string());
        }
    }
    if let Some(cap) = msg.get_caption() {
        let trimmed = cap.trim();
        if !trimmed.is_empty() {
            return Some(cap.to_string());
        }
    }
    None
}

/// Cek apakah sebuah `wa::Message` mengandung media yang bisa di-download.
pub fn detect_media_kind(msg: &wa::Message) -> Option<MediaKind> {
    let base = msg.get_base_message();
    if base.image_message.as_option().is_some() {
        Some(MediaKind::Image)
    } else if base.video_message.as_option().is_some() || base.ptv_message.as_option().is_some() {
        Some(MediaKind::Video)
    } else if base.audio_message.as_option().is_some() {
        Some(MediaKind::Audio)
    } else if base.sticker_message.as_option().is_some() {
        Some(MediaKind::Sticker)
    } else if base.document_message.as_option().is_some() {
        Some(MediaKind::Document)
    } else {
        None
    }
}

/// Download media dari sebuah `wa::Message` (otomatis unwrap view-once / ephemeral).
pub async fn download_from_message(
    client: &Client,
    msg: &wa::Message,
) -> EngineResult<DownloadedMedia> {
    let base = msg.get_base_message();

    if let Some(img) = base.image_message.as_option() {
        let bytes = client
            .download(img, DownloadLimits::default())
            .await
            .map_err(|e| EngineError::Media(e.to_string()))?;
        return Ok(DownloadedMedia {
            bytes,
            kind: MediaKind::Image,
            mimetype: img
                .mimetype
                .clone()
                .unwrap_or_else(|| "image/jpeg".to_string()),
            caption: img.caption.clone(),
            filename: None,
        });
    }

    if let Some(vid) = base
        .video_message
        .as_option()
        .or_else(|| base.ptv_message.as_option())
    {
        let bytes = client
            .download(vid, DownloadLimits::default())
            .await
            .map_err(|e| EngineError::Media(e.to_string()))?;
        return Ok(DownloadedMedia {
            bytes,
            kind: MediaKind::Video,
            mimetype: vid
                .mimetype
                .clone()
                .unwrap_or_else(|| "video/mp4".to_string()),
            caption: vid.caption.clone(),
            filename: None,
        });
    }

    if let Some(aud) = base.audio_message.as_option() {
        let bytes = client
            .download(aud, DownloadLimits::default())
            .await
            .map_err(|e| EngineError::Media(e.to_string()))?;
        return Ok(DownloadedMedia {
            bytes,
            kind: MediaKind::Audio,
            mimetype: aud
                .mimetype
                .clone()
                .unwrap_or_else(|| "audio/ogg; codecs=opus".to_string()),
            caption: None,
            filename: None,
        });
    }

    if let Some(stk) = base.sticker_message.as_option() {
        let bytes = client
            .download(stk, DownloadLimits::default())
            .await
            .map_err(|e| EngineError::Media(e.to_string()))?;
        return Ok(DownloadedMedia {
            bytes,
            kind: MediaKind::Sticker,
            mimetype: stk
                .mimetype
                .clone()
                .unwrap_or_else(|| "image/webp".to_string()),
            caption: None,
            filename: None,
        });
    }

    if let Some(doc) = base.document_message.as_option() {
        let bytes = client
            .download(doc, DownloadLimits::default())
            .await
            .map_err(|e| EngineError::Media(e.to_string()))?;
        return Ok(DownloadedMedia {
            bytes,
            kind: MediaKind::Document,
            mimetype: doc
                .mimetype
                .clone()
                .unwrap_or_else(|| "application/octet-stream".to_string()),
            caption: doc.caption.clone(),
            filename: doc.file_name.clone(),
        });
    }

    Err(EngineError::Media(
        "Pesan tidak mengandung media yang dapat diunduh".to_string(),
    ))
}

/// Upload & bangun `wa::Message` untuk gambar (JPG/PNG/WebP).
pub async fn build_image_message(
    client: &Client,
    bytes: Vec<u8>,
    mimetype: impl Into<String>,
    caption: Option<String>,
    context_info: Option<wa::ContextInfo>,
) -> EngineResult<wa::Message> {
    let resp = client
        .upload(bytes, MediaType::Image, UploadOptions::default())
        .await
        .map_err(|e| EngineError::Media(e.to_string()))?;

    let mut inner = wa::message::ImageMessage::default();
    inner.url = Some(resp.url);
    inner.direct_path = Some(resp.direct_path);
    inner.mimetype = Some(mimetype.into());
    inner.caption = caption;
    inner.file_sha256 = Some(resp.file_sha256.to_vec());
    inner.file_enc_sha256 = Some(resp.file_enc_sha256.to_vec());
    inner.file_length = Some(resp.file_length);
    inner.media_key = Some(resp.media_key.to_vec());
    inner.media_key_timestamp = Some(resp.media_key_timestamp);
    inner.context_info = context_info
        .map(MessageField::some)
        .unwrap_or_else(MessageField::none);

    let mut msg = wa::Message::default();
    msg.image_message = MessageField::some(inner);
    Ok(msg)
}

/// Upload & bangun `wa::Message` untuk video (MP4).
pub async fn build_video_message(
    client: &Client,
    bytes: Vec<u8>,
    mimetype: impl Into<String>,
    caption: Option<String>,
    gif_playback: bool,
    context_info: Option<wa::ContextInfo>,
) -> EngineResult<wa::Message> {
    let resp = client
        .upload(bytes, MediaType::Video, UploadOptions::default())
        .await
        .map_err(|e| EngineError::Media(e.to_string()))?;

    let mut inner = wa::message::VideoMessage::default();
    inner.url = Some(resp.url);
    inner.direct_path = Some(resp.direct_path);
    inner.mimetype = Some(mimetype.into());
    inner.caption = caption;
    inner.gif_playback = Some(gif_playback);
    inner.file_sha256 = Some(resp.file_sha256.to_vec());
    inner.file_enc_sha256 = Some(resp.file_enc_sha256.to_vec());
    inner.file_length = Some(resp.file_length);
    inner.media_key = Some(resp.media_key.to_vec());
    inner.media_key_timestamp = Some(resp.media_key_timestamp);
    inner.streaming_sidecar = resp.streaming_sidecar;
    inner.context_info = context_info
        .map(MessageField::some)
        .unwrap_or_else(MessageField::none);

    let mut msg = wa::Message::default();
    msg.video_message = MessageField::some(inner);
    Ok(msg)
}

/// Upload & bangun `wa::Message` untuk audio / voice note (`ptt = true`).
pub async fn build_audio_message(
    client: &Client,
    bytes: Vec<u8>,
    mimetype: impl Into<String>,
    ptt: bool,
    context_info: Option<wa::ContextInfo>,
) -> EngineResult<wa::Message> {
    let resp = client
        .upload(bytes, MediaType::Audio, UploadOptions::default())
        .await
        .map_err(|e| EngineError::Media(e.to_string()))?;

    let mut inner = wa::message::AudioMessage::default();
    inner.url = Some(resp.url);
    inner.direct_path = Some(resp.direct_path);
    inner.mimetype = Some(mimetype.into());
    inner.ptt = Some(ptt);
    inner.file_sha256 = Some(resp.file_sha256.to_vec());
    inner.file_enc_sha256 = Some(resp.file_enc_sha256.to_vec());
    inner.file_length = Some(resp.file_length);
    inner.media_key = Some(resp.media_key.to_vec());
    inner.media_key_timestamp = Some(resp.media_key_timestamp);
    inner.streaming_sidecar = resp.streaming_sidecar;
    inner.context_info = context_info
        .map(MessageField::some)
        .unwrap_or_else(MessageField::none);

    let mut msg = wa::Message::default();
    msg.audio_message = MessageField::some(inner);
    Ok(msg)
}

/// Upload & bangun `wa::Message` untuk stiker WebP.
pub async fn build_sticker_message(
    client: &Client,
    bytes: Vec<u8>,
    is_animated: bool,
    context_info: Option<wa::ContextInfo>,
) -> EngineResult<wa::Message> {
    let resp = client
        .upload(bytes, MediaType::Sticker, UploadOptions::default())
        .await
        .map_err(|e| EngineError::Media(e.to_string()))?;

    let mut inner = wa::message::StickerMessage::default();
    inner.url = Some(resp.url);
    inner.direct_path = Some(resp.direct_path);
    inner.mimetype = Some("image/webp".to_string());
    inner.is_animated = Some(is_animated);
    inner.file_sha256 = Some(resp.file_sha256.to_vec());
    inner.file_enc_sha256 = Some(resp.file_enc_sha256.to_vec());
    inner.file_length = Some(resp.file_length);
    inner.media_key = Some(resp.media_key.to_vec());
    inner.media_key_timestamp = Some(resp.media_key_timestamp);
    inner.context_info = context_info
        .map(MessageField::some)
        .unwrap_or_else(MessageField::none);

    let mut msg = wa::Message::default();
    msg.sticker_message = MessageField::some(inner);
    Ok(msg)
}

/// Upload & bangun `wa::Message` untuk dokumen/file.
pub async fn build_document_message(
    client: &Client,
    bytes: Vec<u8>,
    mimetype: impl Into<String>,
    filename: impl Into<String>,
    caption: Option<String>,
    context_info: Option<wa::ContextInfo>,
) -> EngineResult<wa::Message> {
    let resp = client
        .upload(bytes, MediaType::Document, UploadOptions::default())
        .await
        .map_err(|e| EngineError::Media(e.to_string()))?;

    let fname = filename.into();
    let mut inner = wa::message::DocumentMessage::default();
    inner.url = Some(resp.url);
    inner.direct_path = Some(resp.direct_path);
    inner.mimetype = Some(mimetype.into());
    inner.title = Some(fname.clone());
    inner.file_name = Some(fname);
    inner.caption = caption;
    inner.file_sha256 = Some(resp.file_sha256.to_vec());
    inner.file_enc_sha256 = Some(resp.file_enc_sha256.to_vec());
    inner.file_length = Some(resp.file_length);
    inner.media_key = Some(resp.media_key.to_vec());
    inner.media_key_timestamp = Some(resp.media_key_timestamp);
    inner.context_info = context_info
        .map(MessageField::some)
        .unwrap_or_else(MessageField::none);

    let mut msg = wa::Message::default();
    msg.document_message = MessageField::some(inner);
    Ok(msg)
}
