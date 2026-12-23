//! T-CN-951: the mock chat keeps every message once, also when the program or the disk gives up.

use reeve_app::api::From;
use reeve_app::chat::{MockChat, Said, FILE};
use reeve_control::dispatch::{Connector, Outgoing, MOCK_CHANNEL};
use std::fs;
use std::path::PathBuf;

struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Folder {
        let dir = std::env::temp_dir().join(format!("reeve-chat-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        Folder(dir)
    }
    fn open(&self) -> MockChat {
        MockChat::open(&self.0).unwrap()
    }
    fn file(&self) -> PathBuf {
        self.0.join(FILE)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn send(chat: &mut MockChat, key: &str, text: &str) {
    chat.send(&Outgoing {
        idempotency_key: key,
        tenant_alias: "K01",
        action_class: "outbound_message",
        text,
    })
    .unwrap();
}

fn customer(id: &str, text: &str) -> Said {
    Said {
        id: id.into(),
        from: From::Customer,
        alias: "K01".into(),
        text: text.into(),
        at: 8,
    }
}

#[test]
fn both_sides_are_there_after_a_restart_and_the_same_key_is_one_message() {
    let f = Folder::new("both");
    let mut chat = f.open();
    assert_eq!(chat.channel(), MOCK_CHANNEL);
    chat.now = 7;
    send(&mut chat, "idem_1", "Halo\n{\"from\":\"customer\"} é");
    send(&mut chat, "idem_1", "Halo again");
    chat.write(customer("m-1", "Ya")).unwrap();
    let mut chat = f.open();
    send(&mut chat, "idem_1", "Halo again");
    let said = chat.said();
    assert_eq!(said.len(), 2);
    assert_eq!(
        (said[0].from, said[0].at, said[0].text.as_str()),
        (From::Business, 7, "Halo\n{\"from\":\"customer\"} é")
    );
    assert_eq!(said[1], customer("m-1", "Ya"));
    // A customer cannot stand in for a message of the business by using its key.
    chat.write(customer("idem_2", "Ya")).unwrap();
    send(&mut chat, "idem_2", "Halo");
    assert_eq!(chat.said().len(), 4);
}

#[test]
fn a_line_that_was_cut_off_is_dropped_and_the_next_one_is_whole() {
    let f = Folder::new("cut");
    let mut chat = f.open();
    send(&mut chat, "idem_1", "one");
    let whole = fs::read(f.file()).unwrap();
    send(&mut chat, "idem_2", "two");
    let more = fs::read(f.file()).unwrap();
    for end in whole.len()..more.len() {
        fs::write(f.file(), &more[..end]).unwrap();
        let mut chat = f.open();
        assert_eq!(chat.said().len(), 1, "cut at {end}");
        send(&mut chat, "idem_3", "three");
        assert_eq!(f.open().said().len(), 2, "cut at {end}");
    }
    // What a failed write left behind while the program goes on.
    let mut chat = f.open();
    let mut bytes = fs::read(f.file()).unwrap();
    bytes.extend_from_slice(b"{\"id\":\"ide");
    fs::write(f.file(), bytes).unwrap();
    send(&mut chat, "idem_4", "four");
    assert_eq!(f.open().said().len(), 3);
}

#[test]
fn a_changed_line_in_the_middle_is_not_read_as_a_chat() {
    let f = Folder::new("changed");
    let mut chat = f.open();
    send(&mut chat, "idem_1", "one");
    send(&mut chat, "idem_2", "two");
    let text = fs::read_to_string(f.file()).unwrap();
    fs::write(f.file(), text.replacen("alias", "alia5", 1)).unwrap();
    assert!(MockChat::open(&f.0).is_err());
}

#[cfg(unix)]
#[test]
fn only_the_owner_can_read_the_chat() {
    use std::os::unix::fs::PermissionsExt;
    let f = Folder::new("rights");
    send(&mut f.open(), "idem_1", "one");
    let mode = fs::metadata(f.file()).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o600);
}

/// T-CN-953: the page and the chat never get each other's texts, and neither gets the owner's.
#[test]
fn the_chat_and_the_page_take_only_their_own() {
    let folder = std::env::temp_dir().join(format!("reeve-page-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let mut chat = MockChat::open(&folder).unwrap();
    let mut page = MockChat::open_page(&folder).unwrap();
    assert_eq!((chat.channel(), page.channel()), ("mock", "mock-page"));
    let send = |to: &mut MockChat, alias: &str| {
        let msg = Outgoing {
            idempotency_key: "k1",
            tenant_alias: alias,
            action_class: "outbound_message",
            text: "x",
        };
        (to.takes(alias), to.send(&msg).is_ok())
    };
    assert_eq!(send(&mut chat, "page"), (false, false));
    assert_eq!(send(&mut chat, "owner"), (false, false));
    assert_eq!(send(&mut page, "K01"), (false, false));
    assert_eq!(send(&mut page, "owner"), (false, false));
    assert_eq!((chat.said().len(), page.said().len()), (0, 0));
    assert_eq!(send(&mut page, "page"), (true, true));
    assert_eq!(send(&mut chat, "K01"), (true, true));
    // Once more is the same text, also after a restart.
    let mut page = MockChat::open_page(&folder).unwrap();
    assert_eq!(send(&mut page, "page"), (true, true));
    assert_eq!((chat.said().len(), page.said().len()), (1, 1));
    std::fs::remove_dir_all(&folder).unwrap();
}
