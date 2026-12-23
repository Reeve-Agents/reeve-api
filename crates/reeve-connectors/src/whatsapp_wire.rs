//! Wire shapes of the official WhatsApp Cloud API (T-CN-929, F-CN-02, SEQ-CN-02, KEP-20).
//!
//! Pure functions: they build a request body, read an answer, and read an incoming webhook body.
//! No socket, no secret, no clock. The shapes follow Meta's public developer documentation as
//! summarised in `docs/06-design/rnd/findings/connector-prerequisites.md`; nothing here was
//! checked against a live account `[AWAITING DATA: live check by Hans with a real test number]`.
//!
//! Only **template messages** are built. A free-text message is not offered, because a business
//! may start a conversation only with an approved template. Prices and the IDR rate card stay
//! `[AWAITING DATA: WhatsApp Cloud API conversation price]`. Unofficial gateways are excluded
//! (RQ-055): there is no code path to one.

use crate::http_wire::HttpResponse;
use serde_json::{json, Value};

/// Longest template parameter text accepted here.
pub const MAX_PARAM_CHARS: usize = 1024;

/// Why a value could not be put on the wire. The text names the field, never the value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WireError {
    BadRecipient,
    BadTemplate,
    BadLanguage,
    BadParameter,
    BadEndpoint,
}

impl WireError {
    pub fn code(self) -> &'static str {
        match self {
            WireError::BadRecipient => "bad_recipient_number",
            WireError::BadTemplate => "bad_template_name",
            WireError::BadLanguage => "bad_language_code",
            WireError::BadParameter => "bad_template_parameter",
            WireError::BadEndpoint => "bad_endpoint",
        }
    }
}

/// One approved-template message to one number.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TemplateMessage {
    /// Phone number in any common format; it is reduced to digits (`+62 812-0000-0001` becomes
    /// `628120000001`).
    pub to: String,
    pub template_name: String,
    pub language_code: String,
    pub body_parameters: Vec<String>,
}

/// Reduce a phone number to its digits. 8 to 15 digits, nothing else allowed except `+`, spaces,
/// `-` and brackets.
pub fn digits_only(number: &str) -> Result<String, WireError> {
    let mut out = String::new();
    for c in number.chars() {
        match c {
            '0'..='9' => out.push(c),
            '+' | ' ' | '-' | '(' | ')' => {}
            _ => return Err(WireError::BadRecipient),
        }
    }
    if (8..=15).contains(&out.len()) {
        Ok(out)
    } else {
        Err(WireError::BadRecipient)
    }
}

fn plain_name(s: &str, max: usize) -> bool {
    !s.is_empty()
        && s.len() <= max
        && s.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
}

fn plain_language(s: &str) -> bool {
    (2..=10).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_alphabetic() || b == b'_')
}

/// A template parameter may not hold a line break, a tab, or four spaces in a row (Meta's
/// published rule for template parameters), and may not be empty or too long.
pub fn check_parameter(p: &str) -> Result<(), WireError> {
    if p.trim().is_empty()
        || p.chars().count() > MAX_PARAM_CHARS
        || p.contains(['\n', '\r', '\t', '\0'])
        || p.contains("    ")
    {
        return Err(WireError::BadParameter);
    }
    Ok(())
}

/// The JSON body for `POST /{phone_number_id}/messages`.
pub fn template_payload(msg: &TemplateMessage) -> Result<String, WireError> {
    let to = digits_only(&msg.to)?;
    if !plain_name(&msg.template_name, 512) {
        return Err(WireError::BadTemplate);
    }
    if !plain_language(&msg.language_code) {
        return Err(WireError::BadLanguage);
    }
    for p in &msg.body_parameters {
        check_parameter(p)?;
    }
    let mut template = json!({
        "name": msg.template_name,
        "language": { "code": msg.language_code },
    });
    if !msg.body_parameters.is_empty() {
        let params: Vec<Value> = msg
            .body_parameters
            .iter()
            .map(|p| json!({ "type": "text", "text": p }))
            .collect();
        template["components"] = json!([{ "type": "body", "parameters": params }]);
    }
    Ok(json!({
        "messaging_product": "whatsapp",
        "recipient_type": "individual",
        "to": to,
        "type": "template",
        "template": template,
    })
    .to_string())
}

/// `{api_base}/{api_version}/{phone_number_id}/messages`. `api_version` is passed in by the
/// caller `[AWAITING DATA: current Graph API version]`; none is built in.
pub fn messages_url(
    api_base: &str,
    api_version: &str,
    phone_number_id: &str,
) -> Result<String, WireError> {
    let plain = |s: &str| {
        !s.is_empty()
            && s.bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_'))
    };
    let base = api_base.trim_end_matches('/');
    if base.is_empty()
        || base.contains(['?', '#', '\r', '\n', ' ', '@'])
        || !plain(api_version)
        || !plain(phone_number_id)
    {
        return Err(WireError::BadEndpoint);
    }
    Ok(format!("{base}/{api_version}/{phone_number_id}/messages"))
}

/// What the provider said to one send.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SendReply {
    /// Accepted, with the provider's message id.
    Accepted { message_id: String },
    /// The provider refused it. Nothing was sent. `error_code` is Meta's numeric code if any.
    Rejected {
        status: u16,
        error_code: Option<i64>,
    },
    /// Too many messages. Nothing was sent. Try again later.
    RateLimited,
    /// A server error or an answer that is not readable. It may or may not have been sent.
    Unknown,
}

/// Meta error code for "rate limit hit" in the public error table
/// `[AWAITING DATA: full error code table, checked live]`.
const CODE_RATE_LIMIT: i64 = 130_429;

/// Read the answer to a send. The provider's free text (`message`, `details`) is never copied
/// out; only the numeric code and the message id are.
pub fn parse_send_reply(resp: &HttpResponse) -> SendReply {
    let parsed: Option<Value> = serde_json::from_str(&resp.body).ok();
    let error_code = parsed
        .as_ref()
        .and_then(|v| v.get("error"))
        .and_then(|e| e.get("code"))
        .and_then(Value::as_i64);
    match resp.status {
        200..=299 => {
            let id = parsed
                .as_ref()
                .and_then(|v| v.get("messages"))
                .and_then(|m| m.get(0))
                .and_then(|m| m.get("id"))
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty() && s.len() <= 256 && s.is_ascii());
            match id {
                Some(id) => SendReply::Accepted {
                    message_id: id.to_string(),
                },
                None => SendReply::Unknown,
            }
        }
        429 => SendReply::RateLimited,
        400..=499 if error_code == Some(CODE_RATE_LIMIT) => SendReply::RateLimited,
        400..=499 => SendReply::Rejected {
            status: resp.status,
            error_code,
        },
        _ => SendReply::Unknown,
    }
}

/// One text message that arrived through the webhook.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InboundText {
    /// Provider message id (for example `wamid.…`).
    pub message_id: String,
    /// Sender number as the provider gives it (digits).
    pub from: String,
    /// Unix seconds, as the provider gives it.
    pub timestamp: u64,
    pub text: String,
}

/// Read the text messages in one webhook body. Anything that is not a plain text message
/// (status updates, images) is skipped and counted. A body that is not the expected
/// shape is an error, never a partial guess.
pub fn parse_webhook(body: &str) -> Result<(Vec<InboundText>, usize), WireError> {
    let v: Value = serde_json::from_str(body).map_err(|_| WireError::BadEndpoint)?;
    if v.get("object").and_then(Value::as_str) != Some("whatsapp_business_account") {
        return Err(WireError::BadEndpoint);
    }
    let mut out = Vec::new();
    let mut skipped = 0usize;
    for entry in v
        .get("entry")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        for change in entry
            .get("changes")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            let Some(value) = change.get("value") else {
                continue;
            };
            for m in value
                .get("messages")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
            {
                // A tapped button or list row is the customer's answer too: its label is the text.
                let label = |at: &str| m.pointer(at).and_then(Value::as_str);
                let text = match m.get("type").and_then(Value::as_str) {
                    Some("text") => label("/text/body"),
                    Some("button") => label("/button/text"),
                    Some("interactive") => label("/interactive/button_reply/title")
                        .or_else(|| label("/interactive/list_reply/title")),
                    _ => None,
                };
                let parsed = (|| {
                    Some(InboundText {
                        message_id: m.get("id")?.as_str()?.to_string(),
                        from: m.get("from")?.as_str()?.to_string(),
                        timestamp: m.get("timestamp")?.as_str()?.parse().ok()?,
                        text: text?.to_string(),
                    })
                })();
                match parsed {
                    Some(t) => out.push(t),
                    None => skipped += 1,
                }
            }
        }
    }
    Ok((out, skipped))
}
