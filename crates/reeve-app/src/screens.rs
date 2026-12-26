//! The files of the screens (T-UX-950). They are built into the program. A new file needs its line
//! in [`FILES`]: nothing else in the folder can be asked for.

use crate::web::Reply;
use std::path::PathBuf;

const HTML: &str = "text/html; charset=utf-8";
const JS: &str = "text/javascript; charset=utf-8";
const CSS: &str = "text/css; charset=utf-8";

/// Address, file in `apps/owner/app`, kind, content.
const FILES: [(&str, &str, &str, &str); 27] = [
    (
        "/promises.js",
        "promises.js",
        JS,
        include_str!("../../../apps/owner/app/promises.js"),
    ),
    (
        "/desk.js",
        "desk.js",
        JS,
        include_str!("../../../apps/owner/app/desk.js"),
    ),
    (
        "/pay.js",
        "pay.js",
        JS,
        include_str!("../../../apps/owner/app/pay.js"),
    ),
    (
        "/hand.js",
        "hand.js",
        JS,
        include_str!("../../../apps/owner/app/hand.js"),
    ),
    (
        "/lock.js",
        "lock.js",
        JS,
        include_str!("../../../apps/owner/app/lock.js"),
    ),
    (
        "/restore.js",
        "restore.js",
        JS,
        include_str!("../../../apps/owner/app/restore.js"),
    ),
    (
        "/bills.js",
        "bills.js",
        JS,
        include_str!("../../../apps/owner/app/bills.js"),
    ),
    (
        "/file.js",
        "file.js",
        JS,
        include_str!("../../../apps/owner/app/file.js"),
    ),
    (
        "/month.js",
        "month.js",
        JS,
        include_str!("../../../apps/owner/app/month.js"),
    ),
    (
        "/backup.js",
        "backup.js",
        JS,
        include_str!("../../../apps/owner/app/backup.js"),
    ),
    (
        "/consent.js",
        "consent.js",
        JS,
        include_str!("../../../apps/owner/app/consent.js"),
    ),
    (
        "/several.js",
        "several.js",
        JS,
        include_str!("../../../apps/owner/app/several.js"),
    ),
    (
        "/",
        "index.html",
        HTML,
        include_str!("../../../apps/owner/app/index.html"),
    ),
    (
        "/app.js",
        "app.js",
        JS,
        include_str!("../../../apps/owner/app/app.js"),
    ),
    (
        "/app.css",
        "app.css",
        CSS,
        include_str!("../../../apps/owner/app/app.css"),
    ),
    (
        "/ui.js",
        "ui.js",
        JS,
        include_str!("../../../apps/owner/app/ui.js"),
    ),
    (
        "/words.js",
        "words.js",
        JS,
        include_str!("../../../apps/owner/app/words.js"),
    ),
    (
        "/inbox.js",
        "inbox.js",
        JS,
        include_str!("../../../apps/owner/app/inbox.js"),
    ),
    (
        "/setup.js",
        "setup.js",
        JS,
        include_str!("../../../apps/owner/app/setup.js"),
    ),
    (
        "/today.js",
        "today.js",
        JS,
        include_str!("../../../apps/owner/app/today.js"),
    ),
    (
        "/tell.js",
        "tell.js",
        JS,
        include_str!("../../../apps/owner/app/tell.js"),
    ),
    (
        "/people.js",
        "people.js",
        JS,
        include_str!("../../../apps/owner/app/people.js"),
    ),
    (
        "/chat.js",
        "chat.js",
        JS,
        include_str!("../../../apps/owner/app/chat.js"),
    ),
    (
        "/lists.js",
        "lists.js",
        JS,
        include_str!("../../../apps/owner/app/lists.js"),
    ),
    (
        "/page.js",
        "page.js",
        JS,
        include_str!("../../../apps/owner/app/page.js"),
    ),
    (
        "/answers.js",
        "answers.js",
        JS,
        include_str!("../../../apps/owner/app/answers.js"),
    ),
    (
        "/receipts.js",
        "receipts.js",
        JS,
        include_str!("../../../apps/owner/app/receipts.js"),
    ),
];

/// Where the screens come from.
#[derive(Debug, Clone, Default)]
pub struct Screens {
    /// For building screens: read the same files from this folder at each call, so a change shows
    /// after a reload.
    pub from: Option<PathBuf>,
}

impl Screens {
    pub fn get(&self, path: &str) -> Option<Reply> {
        let (_, name, kind, built_in) = FILES.iter().find(|(address, ..)| *address == path)?;
        let body = match &self.from {
            Some(folder) => std::fs::read(folder.join(name)).ok()?,
            None => built_in.as_bytes().to_vec(),
        };
        Some(Reply {
            status: 200,
            kind,
            body,
        })
    }
}
