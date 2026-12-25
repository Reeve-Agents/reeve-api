//! The mock chat (T-CN-951): what the business and its customers wrote to each other, in a file
//! the app shows. The practice page (T-CN-953) is the same with one reader and a file of its own.
//! Nothing here reaches a real phone or a real website.
//!
//! It stands for the outside world, so it has a file of its own (`mock-chat.jsonl`) that is
//! written at the moment of sending, before the receipt that says "sent". A program that ends
//! between the two finds the message here and its own receipt open, as it would with a real chat.

use crate::api::From;
use crate::parts::{OWNER, PAGE};
use crate::plan::{Both, PAGE_CHANNEL};
use reeve_control::dispatch::{Connector, Outgoing, SendFailure, MOCK_CHANNEL};
use serde::{Deserialize, Serialize};
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

pub const FILE: &str = "mock-chat.jsonl";
pub const PAGE_FILE: &str = "mock-page.jsonl";

/// By which way messages to customers travel. It is part of what the owner approves and of what is
/// counted (T-WF-961, [`crate::channel`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Channel {
    /// In the versions, the scopes and the receipts. Small letters, digits and `-`.
    pub id: &'static str,
    /// For the owner, inside a sentence.
    pub name: Both,
}

impl Channel {
    pub fn practice() -> Channel {
        Channel {
            id: MOCK_CHANNEL,
            name: Both::new("the practice chat", "obrolan latihan"),
        }
    }
}

/// One message, by one side.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Said {
    /// The key of a message of the business, or the id the customer's page gave.
    pub id: String,
    pub from: From,
    /// The customer's code.
    pub alias: String,
    pub text: String,
    pub at: u64,
}

#[derive(Debug)]
pub struct MockChat {
    path: PathBuf,
    channel: &'static str,
    said: Vec<Said>,
    /// The length of the file when it holds exactly `said`.
    length: u64,
    /// The time for the next message that is sent.
    pub now: u64,
}

impl MockChat {
    /// Reads the chat back. A line that was cut off was never confirmed to anyone and is dropped.
    /// A line in the middle that cannot be read is an error: something changed the file.
    pub fn open(folder: &Path) -> io::Result<MockChat> {
        MockChat::open_as(folder, MOCK_CHANNEL)
    }

    /// The same chat, reached by another way.
    pub fn open_as(folder: &Path, channel: &'static str) -> io::Result<MockChat> {
        MockChat::read(folder.join(FILE), channel)
    }

    /// The practice page.
    pub fn open_page(folder: &Path) -> io::Result<MockChat> {
        MockChat::read(folder.join(PAGE_FILE), PAGE_CHANNEL)
    }

    fn read(path: PathBuf, channel: &'static str) -> io::Result<MockChat> {
        let bytes = match fs::read(&path) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == io::ErrorKind::NotFound => Vec::new(),
            Err(e) => return Err(e),
        };
        let whole = bytes.iter().rposition(|b| *b == b'\n').map_or(0, |i| i + 1);
        let said = bytes[..whole]
            .split(|b| *b == b'\n')
            .filter(|line| !line.is_empty())
            .map(serde_json::from_slice)
            .collect::<Result<_, _>>()?;
        Ok(MockChat {
            path,
            channel,
            said,
            length: whole as u64,
            now: 0,
        })
    }

    pub fn said(&self) -> &[Said] {
        &self.said
    }

    pub fn has(&self, from: From, id: &str) -> bool {
        self.said.iter().any(|s| s.from == from && s.id == id)
    }

    /// The words of every line of one customer, in both directions, before they are erased.
    pub fn words_of(&self, alias: &str) -> Vec<String> {
        let own = self.said.iter().filter(|s| s.alias == alias);
        own.map(|s| s.text.clone())
            .filter(|t| !t.is_empty())
            .collect()
    }

    /// The numbers of the lines that came from this customer (`chat-{number}` is the event).
    pub fn lines_of(&self, alias: &str) -> Vec<usize> {
        let all = self.said.iter().enumerate();
        all.filter(|(_, s)| s.alias == alias && s.from == From::Customer)
            .map(|(n, _)| n)
            .collect()
    }

    /// Takes the words out of every line of one customer (T-PL-969). Each line keeps its place,
    /// its time, its side and its id: the numbers of the lines are used elsewhere. Doing it again
    /// changes nothing. Returns how many lines lost words.
    pub fn erase_words_of(&mut self, alias: &str) -> io::Result<usize> {
        let kept = self.said.iter().filter(|s| s.alias == alias);
        let lines = kept.filter(|s| !s.text.is_empty()).count();
        if lines == 0 {
            return Ok(0);
        }
        let mut said = self.said.clone();
        for line in said.iter_mut().filter(|s| s.alias == alias) {
            line.text.clear();
        }
        self.replace_all(said)?;
        Ok(lines)
    }

    /// Changes the words of every line that is not this customer's, where `edit` gives other words.
    /// Used for what others wrote about somebody who is erased. Returns how many lines changed.
    pub fn edit_others(&mut self, alias: &str, edit: &dyn Fn(&str) -> String) -> io::Result<usize> {
        let mut said = self.said.clone();
        let mut changed = 0;
        for line in said.iter_mut().filter(|s| s.alias != alias) {
            let new = edit(&line.text);
            if new != line.text {
                line.text = new;
                changed += 1;
            }
        }
        if changed > 0 {
            self.replace_all(said)?;
        }
        Ok(changed)
    }

    /// The file is written beside the old one and takes its name only when it is whole, so there
    /// is a whole file at every moment.
    fn replace_all(&mut self, said: Vec<Said>) -> io::Result<()> {
        let mut all = String::new();
        for line in &said {
            all.push_str(&serde_json::to_string(line)?);
            all.push('\n');
        }
        let mut next = self.path.clone().into_os_string();
        next.push(".erasing");
        let next = PathBuf::from(next);
        let _ = fs::remove_file(&next);
        let mut options = OpenOptions::new();
        options.create_new(true).write(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        let mut file = options.open(&next)?;
        file.write_all(all.as_bytes())?;
        file.sync_all()?;
        fs::rename(&next, &self.path)?;
        #[cfg(unix)]
        if let Some(folder) = self.path.parent() {
            fs::File::open(folder)?.sync_all()?;
        }
        self.length = all.len() as u64;
        self.said = said;
        Ok(())
    }

    /// Writes one message down. It is on the disk when this returns.
    pub fn write(&mut self, said: Said) -> io::Result<()> {
        let mut line = serde_json::to_string(&said)?;
        line.push('\n');
        let mut options = OpenOptions::new();
        options.create(true).truncate(false).write(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        let mut file = options.open(&self.path)?;
        // Cuts off what a failed write may have left.
        file.set_len(self.length)?;
        io::Seek::seek(&mut file, io::SeekFrom::End(0))?;
        file.write_all(line.as_bytes())?;
        file.sync_all()?;
        self.length += line.len() as u64;
        self.said.push(said);
        Ok(())
    }
}

impl Connector for MockChat {
    fn channel(&self) -> &str {
        self.channel
    }

    /// A post goes to the page only, everything else to the chat only. What is for the owner goes
    /// nowhere.
    fn takes(&self, alias: &str) -> bool {
        match alias {
            OWNER => false,
            PAGE => self.channel == PAGE_CHANNEL,
            _ => self.channel != PAGE_CHANNEL,
        }
    }

    fn send(&mut self, msg: &Outgoing<'_>) -> Result<(), SendFailure> {
        if !self.takes(msg.tenant_alias) {
            return Err(SendFailure::NotDelivered("another_connector".into()));
        }
        // The same key is the same message, as at a real provider: it is shown once.
        if self.has(From::Business, msg.idempotency_key) {
            return Ok(());
        }
        let said = Said {
            id: msg.idempotency_key.to_string(),
            from: From::Business,
            alias: msg.tenant_alias.to_string(),
            text: msg.text.to_string(),
            at: self.now,
        };
        self.write(said)
            .map_err(|_| SendFailure::NotDelivered("chat_not_written".into()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Whatever hands them over, a text for the owner goes nowhere, a post only to the page, and
    /// the same key is shown once (T-VF-953).
    #[test]
    fn each_connector_takes_only_its_own_and_once() {
        let folder = std::env::temp_dir().join(format!("reeve-connectors-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(&folder).unwrap();
        let send = |to: &mut MockChat, alias: &str, key: &str| {
            to.send(&Outgoing {
                idempotency_key: key,
                tenant_alias: alias,
                action_class: "outbound_message",
                text: "Hello",
            })
            .is_ok()
        };
        let mut chat = MockChat::open(&folder).unwrap();
        let mut page = MockChat::open_page(&folder).unwrap();
        assert!(!send(&mut chat, OWNER, "a") && !send(&mut page, OWNER, "a"));
        assert!(!send(&mut chat, PAGE, "b") && !send(&mut page, "K01", "c"));
        assert!(send(&mut chat, "K01", "d") && send(&mut chat, "K01", "d"));
        assert!(send(&mut page, PAGE, "e") && send(&mut page, PAGE, "e"));
        assert_eq!((chat.said().len(), page.said().len()), (1, 1));
        let _ = fs::remove_dir_all(&folder);
    }
}
