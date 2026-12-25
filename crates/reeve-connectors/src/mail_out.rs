//! One way to hand a plain-text mail to a mail server on this computer, and what came of it in
//! words a program can act on (T-CN-751). It is a thin door over [`crate::smtp_wire`]: only a
//! server on this computer is spoken to, and anything else is refused before a socket opens.
//!
//! Nothing here says that a mail arrived: `Taken` means the server took it.

use crate::smtp_wire::{LoopbackSmtp, SmtpAnswer, SmtpError, SmtpRequest, SmtpTransport};

pub use crate::smtp_wire::{EmailAddress, EmailMessage};

/// What came of handing a mail to the server.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Handed {
    /// The server took it.
    Taken,
    /// Nothing reached the server's mail step: safe to try again later.
    TryLater,
    /// The server may have it, and did not say: never try again by itself.
    MayBeOut,
    /// The server said no for good, or it is not a server on this computer.
    Refused,
}

/// Hands `mail` to the server at `server` (`smtp://127.0.0.1:<port>`), with no login.
pub fn hand_over(server: &str, mail: &EmailMessage) -> Handed {
    let Ok(data) = mail.to_data() else {
        return Handed::Refused;
    };
    let request = SmtpRequest {
        server: server.to_string(),
        from: mail.from.clone(),
        to: mail.to.clone(),
        data,
        login: None,
    };
    match LoopbackSmtp.send_mail(&request) {
        Ok(SmtpAnswer::Accepted) => Handed::Taken,
        Err(SmtpError::NotSent) | Ok(SmtpAnswer::Refused { permanent: false }) => Handed::TryLater,
        Ok(SmtpAnswer::Refused { permanent: true } | SmtpAnswer::AuthRejected)
        | Err(SmtpError::LiveCallRefused) => Handed::Refused,
        Err(SmtpError::Unknown) => Handed::MayBeOut,
    }
}
