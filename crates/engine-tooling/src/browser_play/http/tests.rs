//! Synthetic wire requests exercise admission without opening sockets or a GPU.
use super::*;

const CLIENT: &str = "12345670123456701234567012345670";

fn admission() -> Admission {
    Admission {
        host: "127.0.0.1:30219".into(),
        origin: "http://127.0.0.1:30219".into(),
        bearer: "Bearer test-only".into(),
    }
}

fn post(path: &str, body: &str) -> String {
    format!(
        "POST {path} HTTP/1.1\r\nHost: 127.0.0.1:30219\r\nOrigin: http://127.0.0.1:30219\r\n\
        Authorization: Bearer test-only\r\nX-Farwake-Client: {CLIENT}\r\n\
        Content-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
        body.len()
    )
}

#[test]
fn both_read_and_control_require_exact_authority_origin_and_capability() {
    for request in [
        post("/v1/status", "{}"),
        post("/v1/frame", r#"{"epoch":1,"after":0}"#),
        post("/v1/control", r#"{"epoch":1,"action":"stop"}"#),
        post(
            "/v1/input",
            r#"{"epoch":1,"sequence":1,"focused":true,"events":[{"type":"down","token":"Key:Right"}],"pointer":[320,180]}"#,
        ),
    ] {
        assert!(matches!(
            admission().parse(request.as_bytes()),
            Ok(Some(Request::Private(CLIENT, _)))
        ));
        for (name, value) in [
            ("Host", "127.0.0.1:30219"),
            ("Origin", "http://127.0.0.1:30219"),
            ("Authorization", "Bearer test-only"),
            ("X-Farwake-Client", CLIENT),
        ] {
            let field = format!("{name}: {value}\r\n");
            for replacement in ["".to_owned(), format!("{name}: other\r\n")] {
                let invalid = request.replace(&field, &replacement);
                assert!(
                    matches!(admission().parse(invalid.as_bytes()), Err(DENIED)),
                    "{name}"
                );
            }
            let duplicate = request.replace(
                &field,
                &format!("{field}{}: {value}\r\n", name.to_lowercase()),
            );
            assert!(matches!(admission().parse(duplicate.as_bytes()), Err(BAD)));
        }
    }
}

#[test]
fn waits_for_one_exact_body_and_rejects_conflicting_framing() {
    let request = post("/v1/status", "{}");
    for split in 0..request.len() {
        assert!(matches!(
            admission().parse(&request.as_bytes()[..split]),
            Ok(None)
        ));
    }
    for field in [
        "Content-Length: 2\r\nContent-Length: 1",
        "Content-Length: 2\r\nTransfer-Encoding: chunked",
        "Content-Length: 2\r\nContent-Encoding: gzip",
        "Content-Length: 2\nExpect: 100-continue",
        "Content-Length: +2",
        "Content-Length: 1",
        "No-Length: 2",
    ] {
        let invalid = request.replace("Content-Length: 2", field);
        assert!(
            matches!(admission().parse(invalid.as_bytes()), Err(BAD)),
            "{field}"
        );
    }
    let large = request.replace("Content-Length: 2", "Content-Length: 4097");
    assert!(matches!(
        admission().parse(large.as_bytes()),
        Err(TOO_LARGE)
    ));
    let head = request.replace(
        "Content-Type:",
        &format!("X-Fill: {}\r\nContent-Type:", "a".repeat(MAX_HEAD)),
    );
    assert!(matches!(admission().parse(head.as_bytes()), Err(TOO_LARGE)));
}

#[test]
fn unknown_actions_and_untyped_or_extra_data_never_reach_the_game() {
    for (path, body) in [
        ("/v1/control", r#"{"epoch":1,"action":"load_file"}"#),
        (
            "/v1/control",
            r#"{"epoch":1,"action":"reload","path":"elsewhere"}"#,
        ),
        ("/v1/control", r#"{"epoch":1,"epoch":2,"action":"play"}"#),
        ("/v1/frame", r#"{"epoch":1}"#),
        ("/v1/status", "[]"),
        ("/v1/input", r#"{"epoch":1,"action":"move_right"}"#),
        (
            "/v1/input",
            r#"{"epoch":1,"sequence":1,"focused":true,"events":[{"type":"down","token":"move_right"}]}"#,
        ),
        (
            "/v1/input",
            r#"{"epoch":1,"sequence":1,"focused":true,"events":[{"type":"down","token":"Mouse:Left"}]}"#,
        ),
        (
            "/v1/input",
            r#"{"epoch":1,"sequence":1,"focused":true,"events":[{"type":"wheel","delta":[0,1],"pointer":[-1,0]}]}"#,
        ),
        ("/v1/status?debug", "{}"),
    ] {
        assert!(matches!(
            admission().parse(post(path, body).as_bytes()),
            Err(BAD)
        ));
    }
}

#[test]
fn get_serves_only_embedded_assets_and_denies_embedding() {
    let request = b"GET / HTTP/1.1\r\nHost: 127.0.0.1:30219\r\n\r\n";
    assert!(matches!(
        admission().parse(request),
        Ok(Some(Request::Static("/")))
    ));
    let foreign = b"GET / HTTP/1.1\r\nHost: 127.0.0.1:30219\r\nOrigin: null\r\n\r\n";
    assert!(matches!(admission().parse(foreign), Err(DENIED)));
    for path in ["/", "/play.js", "/play.css"] {
        let reply = asset(path);
        let headers = std::str::from_utf8(&reply.headers).unwrap();
        assert!(headers.starts_with("HTTP/1.1 200"));
        assert!(headers.contains("frame-ancestors 'none'"));
        assert!(headers.contains("Cache-Control: no-store"));
        assert!(headers.contains("Referrer-Policy: same-origin"));
        assert!(!headers.contains("Access-Control-Allow"));
        assert!(!reply.body.is_empty());
    }
    for path in ["/project.json", "/v1/frame", "/play.js.map", "/?data"] {
        assert!(asset(path).headers.starts_with(b"HTTP/1.1 404"));
    }
}
