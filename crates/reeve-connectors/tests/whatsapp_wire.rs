//! T-CN-929: the wire pieces of the official WhatsApp Cloud API connector, tested against a fake
//! server on this computer. No real account, number or token; every value is invented.

use reeve_connectors::fake_server::{FakeHttpServer, Reply};
use reeve_connectors::http_wire::{
    parse_loopback_url, HttpRequest, HttpResponse, HttpTransport, LoopbackHttp, ScriptedHttp,
    TransportError,
};
use reeve_connectors::whatsapp_wire::{
    check_parameter, digits_only, messages_url, parse_send_reply, parse_webhook, template_payload,
    SendReply, TemplateMessage, WireError,
};
use serde_json::Value;

const FAKE_TOKEN: &str = "CANARY-FAKE-7731";

fn message(params: &[&str]) -> TemplateMessage {
    TemplateMessage {
        to: "+62 812-0000-0001".into(),
        template_name: "payment_reminder".into(),
        language_code: "id".into(),
        body_parameters: params.iter().map(|p| (*p).to_string()).collect(),
    }
}

fn reply(status: u16, body: &str) -> HttpResponse {
    HttpResponse {
        status,
        body: body.into(),
    }
}

#[test]
fn payload_is_an_approved_template_message_with_digits_only() {
    let body = template_payload(&message(&["Halo, pengingat pembayaran"])).unwrap();
    let v: Value = serde_json::from_str(&body).unwrap();
    assert_eq!(v["messaging_product"], "whatsapp");
    assert_eq!(v["recipient_type"], "individual");
    assert_eq!(v["to"], "6281200000001");
    assert_eq!(v["type"], "template");
    assert_eq!(v["template"]["name"], "payment_reminder");
    assert_eq!(v["template"]["language"]["code"], "id");
    assert_eq!(
        v["template"]["components"][0]["parameters"][0]["text"],
        "Halo, pengingat pembayaran"
    );
    // Free text is never sent as a plain text message outside a template.
    assert!(v.get("text").is_none());
}

#[test]
fn bad_number_template_language_and_parameters_are_refused() {
    assert_eq!(digits_only("12345"), Err(WireError::BadRecipient));
    assert_eq!(
        digits_only("+62 812-0000-0001; DROP"),
        Err(WireError::BadRecipient)
    );
    assert_eq!(digits_only("+62 812-0000-0001").unwrap(), "6281200000001");

    let mut m = message(&["ok"]);
    m.template_name = "Payment Reminder".into();
    assert_eq!(template_payload(&m), Err(WireError::BadTemplate));
    let mut m = message(&["ok"]);
    m.language_code = "id\"}".into();
    assert_eq!(template_payload(&m), Err(WireError::BadLanguage));

    for bad in ["two\nlines", "tab\there", "", "   ", "four    spaces"] {
        assert_eq!(
            check_parameter(bad),
            Err(WireError::BadParameter),
            "{bad:?}"
        );
    }
    assert_eq!(
        check_parameter(&"x".repeat(1025)),
        Err(WireError::BadParameter)
    );
    assert!(check_parameter("plain text, Rp1.250.000").is_ok());
}

#[test]
fn endpoint_is_built_from_plain_parts_only() {
    assert_eq!(
        messages_url("http://127.0.0.1:9/", "v-test", "pn-1").unwrap(),
        "http://127.0.0.1:9/v-test/pn-1/messages"
    );
    for (base, ver, pn) in [
        ("http://127.0.0.1:9?x=1", "v-test", "pn-1"),
        ("http://user@127.0.0.1:9", "v-test", "pn-1"),
        ("http://127.0.0.1:9", "v/../x", "pn-1"),
        ("http://127.0.0.1:9", "v-test", "pn 1"),
        ("", "v-test", "pn-1"),
    ] {
        assert_eq!(messages_url(base, ver, pn), Err(WireError::BadEndpoint));
    }
}

#[test]
fn replies_map_to_four_cases_and_provider_text_is_never_copied() {
    let ok = r#"{"messages":[{"id":"wamid.FAKE1"}]}"#;
    assert_eq!(
        parse_send_reply(&reply(200, ok)),
        SendReply::Accepted {
            message_id: "wamid.FAKE1".into()
        }
    );
    // 2xx without a message id is not a confirmed send.
    assert_eq!(parse_send_reply(&reply(200, "{}")), SendReply::Unknown);
    assert_eq!(
        parse_send_reply(&reply(200, "not json")),
        SendReply::Unknown
    );
    assert_eq!(parse_send_reply(&reply(429, "")), SendReply::RateLimited);
    assert_eq!(
        parse_send_reply(&reply(400, r#"{"error":{"code":130429,"message":"slow"}}"#)),
        SendReply::RateLimited
    );
    let rejected = parse_send_reply(&reply(
        400,
        &format!(r#"{{"error":{{"code":132000,"message":"bad {FAKE_TOKEN}"}}}}"#),
    ));
    assert_eq!(
        rejected,
        SendReply::Rejected {
            status: 400,
            error_code: Some(132000)
        }
    );
    assert!(!format!("{rejected:?}").contains(FAKE_TOKEN));
    assert_eq!(parse_send_reply(&reply(500, "")), SendReply::Unknown);
    assert_eq!(parse_send_reply(&reply(302, "")), SendReply::Unknown);
}

#[test]
fn webhook_keeps_text_messages_and_counts_the_rest() {
    let body = r#"{"object":"whatsapp_business_account","entry":[{"changes":[{"value":{"messages":[
        {"id":"wamid.A","from":"6281200000001","timestamp":"1800000100","type":"text","text":{"body":"Sudah bayar"}},
        {"id":"wamid.B","from":"628120000002","timestamp":"1800000101","type":"image"},
        {"id":"wamid.C","from":"628120000002","timestamp":"bad","type":"text","text":{"body":"x"}}
    ]}}]}]}"#;
    let (texts, skipped) = parse_webhook(body).unwrap();
    assert_eq!(texts.len(), 1);
    assert_eq!(texts[0].text, "Sudah bayar");
    assert_eq!(texts[0].from, "6281200000001");
    assert_eq!(texts[0].timestamp, 1_800_000_100);
    assert_eq!(skipped, 2);
    assert!(parse_webhook("{}").is_err());
    assert!(parse_webhook("nope").is_err());
}

#[test]
fn live_addresses_are_refused_and_no_connection_is_opened() {
    let server = FakeHttpServer::start(vec![]).unwrap();
    let port = server.base_url().rsplit(':').next().unwrap().to_string();
    let mut http = LoopbackHttp;
    for url in [
        format!("https://127.0.0.1:{port}/x"),
        "http://graph.example.test/v1/pn/messages".to_string(),
        "http://203.0.113.5/x".to_string(),
        format!("http://user@127.0.0.1:{port}/x"),
        "ftp://127.0.0.1/x".to_string(),
        format!("http://127.0.0.1.example.test:{port}/x"),
    ] {
        let req = HttpRequest::post_json(&url, "{}".into()).with_bearer(FAKE_TOKEN);
        assert_eq!(
            http.send(&req),
            Err(TransportError::LiveCallRefused),
            "{url}"
        );
    }
    assert!(server.requests().is_empty());
    assert!(parse_loopback_url("http://localhost:8080/a").is_ok());
    assert!(parse_loopback_url("http://[::1]:8080/a").is_ok());
}

#[test]
fn loopback_transport_round_trips_and_keeps_the_token_off_debug() {
    let ok = r#"{"messages":[{"id":"wamid.FAKE2"}]}"#;
    let server = FakeHttpServer::start(vec![Reply::Status(200, ok.into())]).unwrap();
    let url = format!("{}/v-test/pn-1/messages", server.base_url());
    let req = HttpRequest::post_json(&url, "{\"a\":1}".into()).with_bearer(FAKE_TOKEN);
    assert!(!format!("{req:?}").contains(FAKE_TOKEN));
    let answer = LoopbackHttp.send(&req).unwrap();
    assert_eq!(answer.status, 200);
    assert_eq!(answer.body, ok);
    let seen = server.requests();
    assert_eq!(seen.len(), 1);
    assert_eq!(seen[0].method, "POST");
    assert_eq!(seen[0].path, "/v-test/pn-1/messages");
    assert_eq!(seen[0].body, "{\"a\":1}");
    assert_eq!(
        seen[0].header("authorization"),
        Some(format!("Bearer {FAKE_TOKEN}").as_str())
    );
}

#[test]
fn closed_socket_is_unknown_and_nothing_listening_is_not_sent() {
    let server = FakeHttpServer::start(vec![Reply::CloseWithoutAnswer]).unwrap();
    let url = format!("{}/v/pn/messages", server.base_url());
    let req = HttpRequest::post_json(&url, "{}".into());
    assert_eq!(LoopbackHttp.send(&req), Err(TransportError::Unknown));
    let dead = {
        let s = FakeHttpServer::start(vec![]).unwrap();
        s.base_url()
    };
    let req = HttpRequest::post_json(&format!("{dead}/x"), "{}".into());
    assert_eq!(LoopbackHttp.send(&req), Err(TransportError::NotSent));
}

#[test]
fn line_breaks_in_headers_are_refused_before_anything_is_written() {
    let server = FakeHttpServer::start(vec![]).unwrap();
    let url = format!("{}/x", server.base_url());
    let mut req = HttpRequest::post_json(&url, "{}".into());
    req.headers
        .push(("X-Test".into(), "a\r\nInjected: 1".into()));
    assert_eq!(LoopbackHttp.send(&req), Err(TransportError::NotSent));
    assert!(server.requests().is_empty());
}

#[test]
fn scripted_transport_answers_in_order_and_records_requests() {
    let mut t = ScriptedHttp::new(vec![Ok(reply(200, "a")), Err(TransportError::Unknown)]);
    let req = HttpRequest::post_json("http://127.0.0.1:1/x", "{}".into()).with_bearer(FAKE_TOKEN);
    assert_eq!(t.send(&req).unwrap().body, "a");
    assert_eq!(t.send(&req), Err(TransportError::Unknown));
    assert_eq!(t.send(&req), Err(TransportError::NotSent));
    assert_eq!(t.requests().len(), 3);
    assert!(!format!("{:?}", t.requests()).contains(FAKE_TOKEN));
}
