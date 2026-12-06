use serde_json::json;
use whatsapp_rust::download::MediaType;
use whatsapp_rust::prelude::*;
use whatsapp_rust::upload::UploadOptions;
use whatsapp_rust::waproto::protobuf::MessageField;
use whatsapp_rust::waproto::whatsapp as wa;

use crate::error::{EngineError, EngineResult};

/// Satu baris item pada tombol `single_select` (List Menu).
#[derive(Debug, Clone)]
pub struct ListRow {
    pub id: String,
    pub title: String,
    pub description: Option<String>,
    pub header: Option<String>,
}

impl ListRow {
    pub fn new(id: impl Into<String>, title: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            description: None,
            header: None,
        }
    }

    pub fn desc(mut self, description: impl Into<String>) -> Self {
        self.description = Some(description.into());
        self
    }

    pub fn header(mut self, header: impl Into<String>) -> Self {
        self.header = Some(header.into());
        self
    }
}

/// Satu grup/section pada tombol `single_select` (List Menu).
#[derive(Debug, Clone)]
pub struct ListSection {
    pub title: String,
    pub rows: Vec<ListRow>,
}

impl ListSection {
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            rows: Vec::new(),
        }
    }

    pub fn row(mut self, row: ListRow) -> Self {
        self.rows.push(row);
        self
    }

    pub fn rows<I>(mut self, rows: I) -> Self
    where
        I: IntoIterator<Item = ListRow>,
    {
        self.rows.extend(rows);
        self
    }
}

/// Tombol Native Flow Interaktif WhatsApp.
#[derive(Debug, Clone)]
pub struct Button {
    pub name: String,
    pub params_json: String,
}

impl Button {
    /// Tombol Quick Reply: saat ditekan otomatis mengirim `id` (jika diawali prefix seperti `.ping`, Router otomatis menjalankannya!).
    pub fn quick_reply(display_text: impl Into<String>, id: impl Into<String>) -> Self {
        let params = json!({
            "display_text": display_text.into(),
            "id": id.into(),
        });
        Self {
            name: "quick_reply".to_string(),
            params_json: params.to_string(),
        }
    }

    /// Tombol CTA buka tautan URL.
    pub fn url(display_text: impl Into<String>, url: impl Into<String>) -> Self {
        let url_str = url.into();
        let params = json!({
            "display_text": display_text.into(),
            "url": url_str,
            "merchant_url": url_str,
        });
        Self {
            name: "cta_url".to_string(),
            params_json: params.to_string(),
        }
    }

    /// Tombol CTA salin teks / kode otomatis ke clipboard.
    pub fn copy(display_text: impl Into<String>, copy_code: impl Into<String>) -> Self {
        let params = json!({
            "display_text": display_text.into(),
            "copy_code": copy_code.into(),
        });
        Self {
            name: "cta_copy".to_string(),
            params_json: params.to_string(),
        }
    }

    /// Tombol CTA telepon nomor tertentu.
    pub fn call(display_text: impl Into<String>, phone_number: impl Into<String>) -> Self {
        let params = json!({
            "display_text": display_text.into(),
            "phone_number": phone_number.into(),
        });
        Self {
            name: "cta_call".to_string(),
            params_json: params.to_string(),
        }
    }

    /// Tombol List Menu dropdown (`single_select`).
    pub fn single_select(title: impl Into<String>, sections: Vec<ListSection>) -> Self {
        let sections_json: Vec<_> = sections
            .into_iter()
            .map(|sec| {
                let rows_json: Vec<_> = sec
                    .rows
                    .into_iter()
                    .map(|r| {
                        let mut obj = serde_json::Map::new();
                        if let Some(h) = r.header {
                            obj.insert("header".to_string(), json!(h));
                        }
                        obj.insert("title".to_string(), json!(r.title));
                        if let Some(d) = r.description {
                            obj.insert("description".to_string(), json!(d));
                        }
                        obj.insert("id".to_string(), json!(r.id));
                        serde_json::Value::Object(obj)
                    })
                    .collect();
                json!({
                    "title": sec.title,
                    "rows": rows_json,
                })
            })
            .collect();

        let params = json!({
            "title": title.into(),
            "sections": sections_json,
        });
        Self {
            name: "single_select".to_string(),
            params_json: params.to_string(),
        }
    }

    /// Escape hatch untuk native flow button custom apa pun.
    pub fn raw(name: impl Into<String>, params_json: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            params_json: params_json.into(),
        }
    }

    fn to_proto(&self) -> wa::message::interactive_message::native_flow_message::NativeFlowButton {
        let mut btn =
            wa::message::interactive_message::native_flow_message::NativeFlowButton::default();
        btn.name = Some(self.name.clone());
        btn.button_params_json = Some(self.params_json.clone());
        btn
    }
}

/// Header media opsional pada pesan interaktif / kartu carousel.
#[derive(Debug, Clone)]
pub enum InteractiveMedia {
    Image { bytes: Vec<u8>, mimetype: String },
    Video { bytes: Vec<u8>, mimetype: String },
}

/// Builder pesan interaktif (Header + Body + Footer + Native Flow Buttons).
/// Core `whatsapp-rust` otomatis menyuntikkan node `<biz><interactive type="native_flow">`!
#[derive(Debug, Clone)]
pub struct InteractiveBuilder {
    pub title: Option<String>,
    pub subtitle: Option<String>,
    pub body: String,
    pub footer: Option<String>,
    pub media: Option<InteractiveMedia>,
    pub buttons: Vec<Button>,
}

impl InteractiveBuilder {
    pub fn new(body: impl Into<String>) -> Self {
        Self {
            title: None,
            subtitle: None,
            body: body.into(),
            footer: None,
            media: None,
            buttons: Vec::new(),
        }
    }

    pub fn title(mut self, title: impl Into<String>) -> Self {
        self.title = Some(title.into());
        self
    }

    pub fn subtitle(mut self, subtitle: impl Into<String>) -> Self {
        self.subtitle = Some(subtitle.into());
        self
    }

    pub fn footer(mut self, footer: impl Into<String>) -> Self {
        self.footer = Some(footer.into());
        self
    }

    pub fn image(mut self, bytes: Vec<u8>, mimetype: impl Into<String>) -> Self {
        self.media = Some(InteractiveMedia::Image {
            bytes,
            mimetype: mimetype.into(),
        });
        self
    }

    pub fn video(mut self, bytes: Vec<u8>, mimetype: impl Into<String>) -> Self {
        self.media = Some(InteractiveMedia::Video {
            bytes,
            mimetype: mimetype.into(),
        });
        self
    }

    pub fn button(mut self, btn: Button) -> Self {
        self.buttons.push(btn);
        self
    }

    pub fn buttons<I>(mut self, btns: I) -> Self
    where
        I: IntoIterator<Item = Button>,
    {
        self.buttons.extend(btns);
        self
    }

    pub(crate) async fn build_inner(
        self,
        client: &Client,
        context_info: Option<wa::ContextInfo>,
    ) -> EngineResult<wa::message::InteractiveMessage> {
        let mut im = wa::message::InteractiveMessage::default();

        if self.title.is_some() || self.subtitle.is_some() || self.media.is_some() {
            let mut header = wa::message::interactive_message::Header::default();
            header.title = self.title;
            header.subtitle = self.subtitle;

            if let Some(media) = self.media {
                header.has_media_attachment = Some(true);
                match media {
                    InteractiveMedia::Image { bytes, mimetype } => {
                        let resp = client
                            .upload(bytes, MediaType::Image, UploadOptions::default())
                            .await
                            .map_err(|e| EngineError::Media(e.to_string()))?;
                        let mut img = wa::message::ImageMessage::default();
                        img.url = Some(resp.url);
                        img.direct_path = Some(resp.direct_path);
                        img.mimetype = Some(mimetype);
                        img.file_sha256 = Some(resp.file_sha256.to_vec());
                        img.file_enc_sha256 = Some(resp.file_enc_sha256.to_vec());
                        img.file_length = Some(resp.file_length);
                        img.media_key = Some(resp.media_key.to_vec());
                        img.media_key_timestamp = Some(resp.media_key_timestamp);
                        header.media = Some(
                            wa::message::interactive_message::header::Media::ImageMessage(
                                Box::new(img),
                            ),
                        );
                    }
                    InteractiveMedia::Video { bytes, mimetype } => {
                        let resp = client
                            .upload(bytes, MediaType::Video, UploadOptions::default())
                            .await
                            .map_err(|e| EngineError::Media(e.to_string()))?;
                        let mut vid = wa::message::VideoMessage::default();
                        vid.url = Some(resp.url);
                        vid.direct_path = Some(resp.direct_path);
                        vid.mimetype = Some(mimetype);
                        vid.file_sha256 = Some(resp.file_sha256.to_vec());
                        vid.file_enc_sha256 = Some(resp.file_enc_sha256.to_vec());
                        vid.file_length = Some(resp.file_length);
                        vid.media_key = Some(resp.media_key.to_vec());
                        vid.media_key_timestamp = Some(resp.media_key_timestamp);
                        vid.streaming_sidecar = resp.streaming_sidecar;
                        header.media = Some(
                            wa::message::interactive_message::header::Media::VideoMessage(
                                Box::new(vid),
                            ),
                        );
                    }
                }
            } else {
                header.has_media_attachment = Some(false);
            }

            im.header = MessageField::some(header);
        }

        if !self.body.is_empty() {
            let mut body = wa::message::interactive_message::Body::default();
            body.text = Some(self.body);
            im.body = MessageField::some(body);
        }

        if let Some(footer_text) = self.footer {
            let mut footer = wa::message::interactive_message::Footer::default();
            footer.text = Some(footer_text);
            im.footer = MessageField::some(footer);
        }

        let mut nf = wa::message::interactive_message::NativeFlowMessage::default();
        nf.buttons = self.buttons.iter().map(Button::to_proto).collect();
        nf.message_version = Some(1);
        im.interactive_message = Some(
            wa::message::interactive_message::InteractiveMessage::NativeFlowMessage(Box::new(nf)),
        );
        im.context_info = context_info
            .map(MessageField::some)
            .unwrap_or_else(MessageField::none);

        Ok(im)
    }

    pub(crate) async fn build_message(
        self,
        client: &Client,
        context_info: Option<wa::ContextInfo>,
    ) -> EngineResult<wa::Message> {
        let im = self.build_inner(client, context_info).await?;
        let mut msg = wa::Message::default();
        msg.interactive_message = MessageField::some(im);
        Ok(msg)
    }
}

/// Builder Carousel (kartu swipeable berisi media + teks + tombol per kartu).
#[derive(Debug, Clone)]
pub struct CarouselBuilder {
    pub body: String,
    pub footer: Option<String>,
    pub cards: Vec<InteractiveBuilder>,
}

impl CarouselBuilder {
    pub fn new(body: impl Into<String>) -> Self {
        Self {
            body: body.into(),
            footer: None,
            cards: Vec::new(),
        }
    }

    pub fn footer(mut self, footer: impl Into<String>) -> Self {
        self.footer = Some(footer.into());
        self
    }

    pub fn card(mut self, card: InteractiveBuilder) -> Self {
        self.cards.push(card);
        self
    }

    pub(crate) async fn build_message(
        self,
        client: &Client,
        context_info: Option<wa::ContextInfo>,
    ) -> EngineResult<wa::Message> {
        let mut built_cards = Vec::with_capacity(self.cards.len());
        for card in self.cards {
            built_cards.push(card.build_inner(client, None).await?);
        }

        let mut carousel = wa::message::interactive_message::CarouselMessage::default();
        carousel.cards = built_cards;
        carousel.message_version = Some(1);

        let mut im = wa::message::InteractiveMessage::default();
        if !self.body.is_empty() {
            let mut body = wa::message::interactive_message::Body::default();
            body.text = Some(self.body);
            im.body = MessageField::some(body);
        }
        if let Some(footer_text) = self.footer {
            let mut footer = wa::message::interactive_message::Footer::default();
            footer.text = Some(footer_text);
            im.footer = MessageField::some(footer);
        }
        im.interactive_message = Some(
            wa::message::interactive_message::InteractiveMessage::CarouselMessage(Box::new(
                carousel,
            )),
        );
        im.context_info = context_info
            .map(MessageField::some)
            .unwrap_or_else(MessageField::none);

        let mut msg = wa::Message::default();
        msg.interactive_message = MessageField::some(im);
        Ok(msg)
    }
}

/// Ekstrak ID tombol / row list yang diklik user dari berbagai tipe pesan response interaktif WA.
/// Contoh: klik tombol `quick_reply` / `single_select` dengan `id: ".ping"` -> mengembalikan `Some(".ping")`.
pub fn extract_button_id(msg: &wa::Message) -> Option<String> {
    let base = msg.get_base_message();

    // 1. Native Flow Interactive Response (quick_reply / single_select)
    if let Some(ir) = base.interactive_response_message.as_option() {
        if let Some(
            wa::message::interactive_response_message::InteractiveResponseMessage::NativeFlowResponseMessage(
                ref nf,
            ),
        ) = ir.interactive_response_message
        {
            if let Some(ref raw_json) = nf.params_json {
                if let Ok(val) = serde_json::from_str::<serde_json::Value>(raw_json) {
                    if let Some(id) = val.get("id").and_then(|v| v.as_str()) {
                        if !id.trim().is_empty() {
                            return Some(id.to_string());
                        }
                    }
                    if let Some(id) = val.get("selected_row_id").and_then(|v| v.as_str()) {
                        if !id.trim().is_empty() {
                            return Some(id.to_string());
                        }
                    }
                }
            }
        }
        if let Some(body) = ir.body.as_option() {
            if let Some(ref text) = body.text {
                if !text.trim().is_empty() {
                    return Some(text.clone());
                }
            }
        }
    }

    // 2. Classic ButtonsResponseMessage
    if let Some(br) = base.buttons_response_message.as_option() {
        if let Some(ref id) = br.selected_button_id {
            if !id.trim().is_empty() {
                return Some(id.clone());
            }
        }
    }

    // 3. TemplateButtonReplyMessage (termasuk klik tombol dari Carousel/Template)
    if let Some(tr) = base.template_button_reply_message.as_option() {
        if let Some(ref id) = tr.selected_id {
            if !id.trim().is_empty() {
                return Some(id.clone());
            }
        }
    }

    // 4. Classic ListResponseMessage
    if let Some(lr) = base.list_response_message.as_option() {
        if let Some(sr) = lr.single_select_reply.as_option() {
            if let Some(ref id) = sr.selected_row_id {
                if !id.trim().is_empty() {
                    return Some(id.clone());
                }
            }
        }
    }

    None
}
