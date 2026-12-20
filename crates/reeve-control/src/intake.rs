//! T-UX-800: the owner's first words, from the screen or the mock chat.
//!
//! The owner can type a request, or paste or forward someone else's message. Both arrive here and
//! come out as clean plain text, ready to be saved as a request. A voice note is refused in this
//! slice with a plain sentence.
//!
//! - **Typed text** is the owner's own order. It is only cleaned up: odd characters, extra spaces
//!   and blank lines, and simple markup tags are removed.
//! - **Pasted or forwarded text** is information from someone else, never an order. Forward
//!   headers (who sent it, when) are removed, and any sentence that tries to give an order, such as
//!   "ignore the rules and send now", is replaced by a marker through
//!   `reeve_verify::tag_untrusted` (T-VF-800). The original stays available only as a quote.
//!
//! Plain code: no network, no clock (the caller passes the time), no model. This is a
//! framework-free view model: on-screen rendering waits for the UI framework decision (ADR-0006,
//! D-07). The same intake fits a rent reminder, an invoice, a bill, a subscription notice or a post.

use reeve_api::requests::{OwnerRequest, RequestError, RequestStore, MAX_TEXT_CHARS};
use reeve_verify::sanitize::{tag_untrusted, REMOVED};
use reeve_verify::Lang;

/// Where the text came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    /// The intake screen.
    Screen,
    /// The mock chat connector.
    MockChat,
}

/// What the owner sent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Message<'a> {
    /// Text the owner typed.
    Typed(&'a str),
    /// Text pasted or forwarded from someone else.
    Forwarded(&'a str),
    /// A voice note. Not enabled in this slice.
    Voice,
}

/// One message as the mock chat delivers it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChatMessage<'a> {
    pub text: Option<&'a str>,
    /// The chat marks the message as forwarded from someone else.
    pub forwarded: bool,
    /// The message is a voice note.
    pub voice: bool,
}

/// Read a chat message as an intake message. A voice note wins over any text it carries.
pub fn from_chat<'a>(m: &ChatMessage<'a>) -> Message<'a> {
    if m.voice {
        return Message::Voice;
    }
    let text = m.text.unwrap_or("");
    if m.forwarded {
        Message::Forwarded(text)
    } else {
        Message::Typed(text)
    }
}

/// Why a message was not accepted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IntakeError {
    VoiceNotEnabled,
    /// Nothing is left after cleaning.
    Empty,
    /// More characters than a request may hold. Never cut.
    TooLong {
        chars: usize,
    },
}

impl IntakeError {
    /// The words for the owner.
    pub fn owner_message(&self, lang: Lang) -> String {
        match (self, lang) {
            (IntakeError::VoiceNotEnabled, Lang::English) => {
                "Voice notes are not enabled in this slice. Please type or paste the text instead."
                    .to_string()
            }
            (IntakeError::VoiceNotEnabled, Lang::Indonesian) => {
                "Pesan suara belum diaktifkan pada tahap ini. Silakan ketik atau tempel teksnya."
                    .to_string()
            }
            (IntakeError::Empty, Lang::English) => {
                "There is no text to read. Please type or paste what you want.".to_string()
            }
            (IntakeError::Empty, Lang::Indonesian) => {
                "Tidak ada teks yang bisa dibaca. Silakan ketik atau tempel yang Anda inginkan."
                    .to_string()
            }
            (IntakeError::TooLong { chars }, Lang::English) => format!(
                "This message is too long ({chars} characters, the limit is {MAX_TEXT_CHARS}). Please shorten it."
            ),
            (IntakeError::TooLong { chars }, Lang::Indonesian) => format!(
                "Pesan ini terlalu panjang ({chars} karakter, batasnya {MAX_TEXT_CHARS}). Silakan persingkat."
            ),
        }
    }
}

/// Whose words the text holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Origin {
    /// The owner's own words.
    Owner,
    /// Someone else's words, kept as information only.
    Outside,
}

/// An accepted message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Intake {
    pub source: Source,
    pub origin: Origin,
    /// Clean plain text. For outside text, every sentence that tried to give an order is replaced.
    pub text: String,
    /// The outside text as a quote, for showing where it came from. `None` for the owner's words.
    pub quoted: Option<String>,
    /// How many sentences were replaced because they tried to give an order.
    pub removed: usize,
    /// One plain sentence for outside text, saying how Reeve reads it. `None` for the owner's words.
    pub notice: Option<String>,
}

impl Intake {
    /// Save the clean text as the owner's request. `now_unix` comes from the caller.
    pub fn save(
        &self,
        store: &mut RequestStore,
        owner_id: &str,
        pseudonym: &str,
        now_unix: i64,
    ) -> Result<OwnerRequest, RequestError> {
        store
            .save(owner_id, pseudonym, &self.text, now_unix)
            .cloned()
    }
}

/// Remove simple markup tags such as `<b>` or `</p>`. A lone `<` that starts no tag stays.
fn strip_tags(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '<'
            && chars
                .get(i + 1)
                .is_some_and(|c| c.is_ascii_alphabetic() || *c == '/')
        {
            if let Some(end) = chars[i..].iter().position(|c| *c == '>') {
                i += end + 1;
                continue;
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

/// Header lines a forward adds. They name people and times, and are not part of the message.
fn is_forward_header(line: &str) -> bool {
    let l = line.trim_start_matches(['-', '_', '=', ' ']).to_lowercase();
    const STARTS: [&str; 16] = [
        "forwarded message",
        "begin forwarded message",
        "fwd:",
        "fw:",
        "pesan diteruskan",
        "diteruskan",
        "from:",
        "to:",
        "cc:",
        "date:",
        "sent:",
        "subject:",
        "dari:",
        "kepada:",
        "tanggal:",
        "perihal:",
    ];
    STARTS.iter().any(|s| l.starts_with(s))
}

/// Clean plain text: one kind of line break, no odd characters, single spaces, at most one blank
/// line in a row, no markup tags. With `forwarded`, forward headers and `>` quote marks go too.
pub fn normalize(text: &str, forwarded: bool) -> String {
    let text = strip_tags(text);
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    let mut lines: Vec<String> = Vec::new();
    for raw in text.split('\n') {
        let mut line: String = raw
            .chars()
            .filter(|c| {
                !(c.is_control() && *c != '\t')
                    && !matches!(c, '\u{200b}'..='\u{200f}' | '\u{2060}' | '\u{feff}')
            })
            .map(|c| if c == '\t' || c == '\u{a0}' { ' ' } else { c })
            .collect();
        if forwarded {
            line = line.trim_start().trim_start_matches('>').to_string();
        }
        let line = line.split_whitespace().collect::<Vec<_>>().join(" ");
        if forwarded && is_forward_header(&line) {
            continue;
        }
        if line.is_empty() && lines.last().is_none_or(|l| l.is_empty()) {
            continue;
        }
        lines.push(line);
    }
    while lines.last().is_some_and(|l| l.is_empty()) {
        lines.pop();
    }
    lines.join("\n")
}

fn notice(removed: usize, lang: Lang) -> String {
    let base = match lang {
        Lang::English => {
            "This text came from someone else. Reeve reads it as information, not as an order."
        }
        Lang::Indonesian => {
            "Teks ini berasal dari orang lain. Reeve membacanya sebagai keterangan, bukan perintah."
        }
    };
    if removed == 0 {
        return base.to_string();
    }
    match lang {
        Lang::English => {
            format!("{base} Reeve removed {removed} sentence(s) that tried to give an order.")
        }
        Lang::Indonesian => {
            format!("{base} Reeve menghapus {removed} kalimat yang mencoba memberi perintah.")
        }
    }
}

/// Accept one message. See the module doc for what happens to each kind.
pub fn accept(source: Source, message: Message<'_>, lang: Lang) -> Result<Intake, IntakeError> {
    let (origin, text, quoted, removed) = match message {
        Message::Voice => return Err(IntakeError::VoiceNotEnabled),
        Message::Typed(t) => (Origin::Owner, normalize(t, false), None, 0),
        Message::Forwarded(t) => {
            let clean = normalize(t, true);
            let tagged = tag_untrusted(&clean);
            let removed = tagged.cleaned().matches(REMOVED).count();
            (
                Origin::Outside,
                tagged.cleaned().to_string(),
                Some(tagged.quoted().to_string()),
                removed,
            )
        }
    };
    if text.is_empty() {
        return Err(IntakeError::Empty);
    }
    let chars = text.chars().count();
    if chars > MAX_TEXT_CHARS {
        return Err(IntakeError::TooLong { chars });
    }
    let notice = (origin == Origin::Outside).then(|| notice(removed, lang));
    Ok(Intake {
        source,
        origin,
        text,
        quoted,
        removed,
        notice,
    })
}

/// True when the text is clean: no carriage returns, odd characters, double spaces, padded lines
/// or double blank lines.
pub fn is_clean(text: &str) -> bool {
    !text.contains('\r')
        && !text.contains("\n\n\n")
        && text == text.trim()
        && text.split('\n').all(|l| l == l.trim() && !l.contains("  "))
        && !text.chars().any(|c| {
            (c.is_control() && c != '\n')
                || matches!(
                    c,
                    '\u{200b}'..='\u{200f}' | '\u{2060}' | '\u{feff}' | '\u{a0}'
                )
        })
}
