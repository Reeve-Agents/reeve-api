//! T-CN-930: the SMTP wire layer, tested against a fake server on this computer. No real
//! mailbox, address or password; every value is invented.

use reeve_connectors::fake_smtp::{FakeSmtpServer, SmtpBehavior, SmtpSession};
use reeve_connectors::smtp_wire::{
    base64, dot_stuff, parse_loopback_server, EmailAddress, EmailMessage, LoopbackSmtp, MailError,
    ScriptedSmtp, SmtpAnswer, SmtpError, SmtpLogin, SmtpRequest, SmtpTransport, MAX_MAIL_BYTES,
};
use std::time::{Duration, Instant};

const FAKE_PASSWORD: &str = "CANARY-FAKE-7731-mailbox";

fn addr(s: &str) -> EmailAddress {
    EmailAddress::parse(s).unwrap()
}

fn message(body: &str) -> EmailMessage {
    EmailMessage {
        from: addr("Owner.Contoh@example.test"),
        to: addr("ani@example.test"),
        subject: "[Reeve]".into(),
        body: body.into(),
        message_id: "abc123".into(),
    }
}

fn request(server: &str, body: &str, login: bool) -> SmtpRequest {
    SmtpRequest {
        server: server.into(),
        from: addr("owner@example.test"),
        to: addr("ani@example.test"),
        data: message(body).to_data().unwrap(),
        login: login.then(|| SmtpLogin {
            username: "owner@example.test".into(),
            password: FAKE_PASSWORD.into(),
        }),
    }
}

/// The server thread files a session after the client hangs up, so wait a moment for it.
fn sessions(server: &FakeSmtpServer, n: usize) -> Vec<SmtpSession> {
    let start = Instant::now();
    while server.sessions().len() < n && start.elapsed() < Duration::from_secs(3) {
        std::thread::sleep(Duration::from_millis(10));
    }
    server.sessions()
}

#[test]
fn addresses_are_one_plain_line_and_lowercased() {
    assert_eq!(
        addr("Ani.Contoh@Example.Test").as_str(),
        "ani.contoh@example.test"
    );
    for bad in [
        "",
        "no-at-sign",
        "a@b",
        "a b@example.test",
        "a@example.test\r\nBcc: x@example.test",
        "a@example.test,b@example.test",
        "<a@example.test>",
        "\"a\"@example.test",
        "a@@example.test",
        "..a@example.test",
        "a..b@example.test",
        "a@-example.test",
        "a@example..test",
    ] {
        assert_eq!(
            EmailAddress::parse(bad),
            Err(MailError::BadAddress),
            "{bad:?}"
        );
    }
    assert_eq!(MailError::BadAddress.code(), "bad_email_address");
}

#[test]
fn message_text_has_fixed_headers_and_a_base64_body() {
    let data = message("Halo, sewa jatuh tempo.").to_data().unwrap();
    assert!(data.starts_with("From: <owner.contoh@example.test>\r\nTo: <ani@example.test>\r\n"));
    assert!(data.contains("Subject: [Reeve]\r\n"));
    assert!(data.contains("Message-ID: <abc123@reeve.invalid>\r\n"));
    assert!(data.contains("Content-Transfer-Encoding: base64\r\n\r\n"));
    assert!(!data.contains("Halo, sewa"));
    assert!(data.ends_with("\r\n"));
    let encoded = base64("Halo, sewa jatuh tempo.".as_bytes());
    assert!(data.contains(&encoded));
    assert_eq!(base64(b"Man"), "TWFu");
    assert_eq!(base64(b"Ma"), "TWE=");
    assert_eq!(base64(b"M"), "TQ==");
}

#[test]
fn a_body_cannot_add_headers_or_end_the_mail() {
    let evil = "hi\r\nBcc: attacker@example.test\r\n.\r\nQUIT\r\nRCPT TO:<attacker@example.test>";
    let data = message(evil).to_data().unwrap();
    assert!(!data.contains("Bcc"));
    assert!(!data.contains("attacker"));
    assert!(!data.contains("\r\n.\r\n"));
    // Every body line is within the 76 character limit.
    assert!(data
        .split("\r\n")
        .all(|l| l.len() <= 76 || l.starts_with("Message-ID")));
}

#[test]
fn subject_and_id_with_line_breaks_or_bad_size_are_refused() {
    let mut m = message("x");
    for bad in ["", "a\r\nBcc: x@example.test", "a\nb", "a\0b"] {
        m.subject = bad.into();
        assert_eq!(m.to_data(), Err(MailError::BadSubject), "{bad:?}");
    }
    m.subject = "x".repeat(201);
    assert_eq!(m.to_data(), Err(MailError::BadSubject));
    m.subject = "[Reeve]".into();
    m.message_id = "a b>".into();
    assert_eq!(m.to_data(), Err(MailError::BadSubject));
    m.message_id = "abc".into();
    m.body = "x".repeat(MAX_MAIL_BYTES);
    assert_eq!(m.to_data(), Err(MailError::TooLarge));
    assert_eq!(MailError::TooLarge.code(), "email_too_large");
}

#[test]
fn a_non_ascii_subject_becomes_an_encoded_word() {
    let mut m = message("x");
    m.subject = "[Reeve] Pengingat sewa \u{2014} Mei".into();
    let data = m.to_data().unwrap();
    assert!(data.contains("Subject: =?UTF-8?B?"));
    assert!(!data.contains("Pengingat"));
}

#[test]
fn dot_stuffing_doubles_a_leading_dot() {
    assert_eq!(dot_stuff("a\r\n.b\r\n..c\r\n"), "a\r\n..b\r\n...c\r\n");
    assert_eq!(dot_stuff(".x"), "..x");
    assert_eq!(dot_stuff("plain"), "plain");
}

#[test]
fn only_plain_smtp_to_this_computer_is_accepted() {
    for ok in [
        "smtp://127.0.0.1:2525",
        "smtp://localhost:2525",
        "smtp://[::1]:2525",
        "smtp://127.0.0.1:2525/",
    ] {
        assert!(parse_loopback_server(ok).is_ok(), "{ok}");
    }
    for bad in [
        "smtps://127.0.0.1:465",
        "smtp://mail.example.test:25",
        "smtp://192.0.2.1:25",
        "smtp://127.0.0.1",
        "smtp://user@127.0.0.1:25",
        "smtp://127.0.0.1:25/x",
        "http://127.0.0.1:25",
        "127.0.0.1:25",
        "smtp://127.0.0.1.example.test:25",
        "",
    ] {
        assert_eq!(
            parse_loopback_server(bad),
            Err(SmtpError::LiveCallRefused),
            "{bad}"
        );
    }
    assert_eq!(SmtpError::LiveCallRefused.code(), "live_call_refused");
}

#[test]
fn a_live_address_is_refused_before_any_connection() {
    let mut t = LoopbackSmtp;
    for url in [
        "smtps://mail.example.test:465",
        "smtp://mail.example.test:25",
    ] {
        assert_eq!(
            t.send_mail(&request(url, "x", true)),
            Err(SmtpError::LiveCallRefused)
        );
    }
}

#[test]
fn a_mail_round_trips_to_the_fake_server_with_login_sender_recipient_and_text() {
    let server = FakeSmtpServer::start(vec![SmtpBehavior::AcceptWithLogin {
        username: "owner@example.test".into(),
        password: FAKE_PASSWORD.into(),
    }])
    .unwrap();
    let body = "Halo.\r\n.\r\nBaris dengan titik di awal";
    let r = request(&server.url(), body, true);
    assert_eq!(LoopbackSmtp.send_mail(&r), Ok(SmtpAnswer::Accepted));

    let s = &sessions(&server, 1)[0];
    assert_eq!(s.mail_from.as_deref(), Some("owner@example.test"));
    assert_eq!(s.rcpt_to, vec!["ani@example.test".to_string()]);
    assert_eq!(
        s.auth,
        Some(("owner@example.test".into(), FAKE_PASSWORD.into()))
    );
    // The server got exactly the text that was built, with dot-stuffing removed again.
    assert_eq!(s.data.as_deref(), Some(r.data.as_str()));
    assert!(s.finished_normally);
}

#[test]
fn a_wrong_login_is_auth_rejected_and_no_mail_is_taken() {
    let server = FakeSmtpServer::start(vec![SmtpBehavior::AcceptWithLogin {
        username: "owner@example.test".into(),
        password: "something-else".into(),
    }])
    .unwrap();
    let r = request(&server.url(), "x", true);
    assert_eq!(LoopbackSmtp.send_mail(&r), Ok(SmtpAnswer::AuthRejected));
    let s = &sessions(&server, 1)[0];
    assert!(s.data.is_none());
    assert!(s.rcpt_to.is_empty());
}

#[test]
fn a_server_that_wants_login_but_gets_none_refuses_the_sender() {
    let server = FakeSmtpServer::start(vec![SmtpBehavior::AcceptWithLogin {
        username: "owner@example.test".into(),
        password: FAKE_PASSWORD.into(),
    }])
    .unwrap();
    let r = request(&server.url(), "x", false);
    assert_eq!(
        LoopbackSmtp.send_mail(&r),
        Ok(SmtpAnswer::Refused { permanent: true })
    );
    assert!(sessions(&server, 1)[0].data.is_none());
}

#[test]
fn recipient_and_data_refusals_are_permanent_or_temporary_by_code() {
    let server = FakeSmtpServer::start(vec![
        SmtpBehavior::RejectRecipient(550),
        SmtpBehavior::RejectRecipient(451),
        SmtpBehavior::RejectData(552),
        SmtpBehavior::RejectData(451),
        SmtpBehavior::BadGreeting(554),
    ])
    .unwrap();
    let r = request(&server.url(), "x", false);
    let mut t = LoopbackSmtp;
    assert_eq!(t.send_mail(&r), Ok(SmtpAnswer::Refused { permanent: true }));
    assert_eq!(
        t.send_mail(&r),
        Ok(SmtpAnswer::Refused { permanent: false })
    );
    assert_eq!(t.send_mail(&r), Ok(SmtpAnswer::Refused { permanent: true }));
    assert_eq!(
        t.send_mail(&r),
        Ok(SmtpAnswer::Refused { permanent: false })
    );
    assert_eq!(
        t.send_mail(&r),
        Ok(SmtpAnswer::Refused { permanent: false })
    );
}

#[test]
fn no_answer_after_the_mail_text_is_unknown_but_before_it_is_not_sent() {
    let server = FakeSmtpServer::start(vec![SmtpBehavior::DropAfterData]).unwrap();
    let r = request(&server.url(), "x", false);
    assert_eq!(LoopbackSmtp.send_mail(&r), Err(SmtpError::Unknown));
    assert_eq!(SmtpError::Unknown.code(), "transport_unknown");

    // Nothing listens here: the mail never left.
    let dead = {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        l.local_addr().unwrap().port()
    };
    let r = request(&format!("smtp://127.0.0.1:{dead}"), "x", false);
    assert_eq!(LoopbackSmtp.send_mail(&r), Err(SmtpError::NotSent));
    assert_eq!(SmtpError::NotSent.code(), "transport_not_sent");
}

#[test]
fn a_login_never_shows_its_password_in_debug_or_in_a_test_double() {
    let r = request("smtp://127.0.0.1:9", "x", true);
    assert!(!format!("{r:?} {:?}", r.login).contains(FAKE_PASSWORD));

    let mut t = ScriptedSmtp::new(vec![Ok(SmtpAnswer::Accepted)]);
    assert_eq!(t.send_mail(&r), Ok(SmtpAnswer::Accepted));
    assert_eq!(t.send_mail(&r), Err(SmtpError::NotSent));
    assert_eq!(t.requests().len(), 2);
    assert!(!format!("{:?}", t.requests()).contains(FAKE_PASSWORD));
    assert_eq!(
        t.requests()[0].login.as_ref().unwrap().password,
        "[redacted]"
    );
}
