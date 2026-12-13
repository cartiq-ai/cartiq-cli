//! End-to-end: the real `cartiq` binary against a mock HTTP server on a local socket.

use serde_json::{json, Value};
use std::io::{Read, Write};
use std::net::TcpListener;
use std::process::{Command, Output};
use std::sync::{Arc, Mutex};
use std::thread;

/// One canned answer: the path it answers (without the query), status, extra headers, body.
struct Route {
    path: &'static str,
    status: u16,
    headers: Vec<(&'static str, &'static str)>,
    body: String,
}

fn route(path: &'static str, status: u16, body: Value) -> Route {
    Route { path, status, headers: Vec::new(), body: body.to_string() }
}

/// A minimal HTTP/1.1 server answering canned routes and recording each request's head.
struct MockServer {
    url: String,
    requests: Arc<Mutex<Vec<String>>>,
}

impl MockServer {
    fn start(routes: Vec<Route>) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
        let url = format!("http://{}", listener.local_addr().expect("addr"));
        let requests = Arc::new(Mutex::new(Vec::new()));
        let seen = Arc::clone(&requests);
        thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut socket) = stream else { continue };
                let mut head = Vec::new();
                let mut byte = [0u8; 1];
                while !head.ends_with(b"\r\n\r\n") {
                    match socket.read(&mut byte) {
                        Ok(1) => head.push(byte[0]),
                        _ => break,
                    }
                }
                let head = String::from_utf8_lossy(&head).to_string();
                let target = head.split_whitespace().nth(1).unwrap_or("").to_string();
                let path = target.split('?').next().unwrap_or("").to_string();
                seen.lock().unwrap().push(head);
                let (status, headers, body) = match routes.iter().find(|r| r.path == path) {
                    Some(r) => (r.status, r.headers.clone(), r.body.clone()),
                    None => {
                        (404, Vec::new(), r#"{"code":"unknown_tool","error":"no route"}"#.into())
                    }
                };
                let mut extra = String::new();
                for (name, value) in headers {
                    extra.push_str(&format!("{name}: {value}\r\n"));
                }
                let _ = write!(
                    socket,
                    "HTTP/1.1 {status} X\r\ncontent-type: application/json\r\n\
                     x-request-id: req-abc-123\r\n{extra}content-length: {}\r\n\
                     connection: close\r\n\r\n{body}",
                    body.len()
                );
            }
        });
        MockServer { url, requests }
    }

    fn requests(&self) -> Vec<String> {
        self.requests.lock().unwrap().clone()
    }
}

/// A command for the binary with no inherited CartIQ configuration or proxy. (Not
/// `env_clear`: Windows needs its system variables to open a socket.)
fn cartiq() -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_cartiq"));
    for name in [
        "CARTIQ_API_KEY",
        "CARTIQ_MARKET",
        "CARTIQ_API_URL",
        "HTTP_PROXY",
        "http_proxy",
        "HTTPS_PROXY",
        "https_proxy",
        "ALL_PROXY",
        "all_proxy",
    ] {
        command.env_remove(name);
    }
    command
}

fn run(server: &MockServer, args: &[&str]) -> Output {
    cartiq()
        .env("CARTIQ_API_KEY", "ctq_test_key")
        .env("CARTIQ_API_URL", &server.url)
        .args(args)
        .output()
        .expect("run cartiq")
}

fn stdout(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).to_string()
}

fn stderr(o: &Output) -> String {
    String::from_utf8_lossy(&o.stderr).to_string()
}

fn search_body() -> Value {
    json!({
        "hits": [
            {
                "sku_id": "sku-boot-1", "title": "Trail boot, red", "brand": "Acme",
                "price_minor": 12950, "in_stock": true, "score": 3.2,
                "facets": ["color=red"], "category": "boots",
            },
            {
                "sku_id": "sku-boot-2", "title": "Hiking boot", "brand": null,
                "price_minor": null, "in_stock": null, "score": 2.1, "facets": [],
            },
        ],
        "total": 42, "examined": 200, "exhaustive": false,
        "facet_coverage": [["color", 0.75]],
        "rejected_filters": ["mood=happy"],
        "price_currency": "SGD",
    })
}

#[test]
fn search_prints_a_table_and_sends_the_key_and_query() {
    let server = MockServer::start(vec![route("/markets/jp/v1/search", 200, search_body())]);
    let out = run(
        &server,
        &[
            "--market",
            "jp",
            "search",
            "red boots",
            "--facets",
            "color=red",
            "--facets",
            "size=10",
            "--in-stock",
            "--limit",
            "5",
        ],
    );
    assert!(out.status.success(), "{}", stderr(&out));
    let text = stdout(&out);
    assert!(text.lines().next().unwrap().starts_with("SKU"), "{text}");
    assert!(text.contains("Trail boot, red") && text.contains("SGD 129.50"), "{text}");
    assert!(text.contains("in stock"), "{text}");
    assert!(text.contains("2 shown of 42 matching (200 examined)"), "{text}");
    assert!(text.contains("Rejected filters (not applied): mood=happy"), "{text}");
    assert!(text.contains("Facet coverage: color 75%"), "{text}");

    let head = server.requests()[0].to_ascii_lowercase();
    assert!(head.starts_with("get /markets/jp/v1/search?"), "{head}");
    for part in
        ["q=red+boots", "facets=color%3dred", "facets=size%3d10", "in_stock=true", "limit=5"]
    {
        assert!(head.contains(part), "{part} missing: {head}");
    }
    assert!(head.contains("authorization: bearer ctq_test_key"), "{head}");
    assert!(head.contains("user-agent: cartiq-cli/"), "{head}");
}

#[test]
fn json_prints_the_api_body_unchanged() {
    let body = search_body();
    let server = MockServer::start(vec![route("/markets/sg/v1/search", 200, body.clone())]);
    let out = run(&server, &["search", "boots", "--json"]);
    assert!(out.status.success());
    let printed: Value = serde_json::from_str(&stdout(&out)).expect("JSON");
    assert_eq!(printed, body);
}

#[test]
fn offers_prints_a_table() {
    let server = MockServer::start(vec![route(
        "/markets/sg/v1/offers",
        200,
        json!({
            "sku_id": "sku-1", "price_currency": "SGD", "cheapest": 1990, "unquoted": 1,
            "note": "one representative offer per SKU",
            "offers": [{
                "merchant": "shop.example.com", "url": "https://shop.example.com/p/1",
                "price_minor": 1990, "shipping_minor": 500, "delivered_minor": 2490,
                "in_stock": true, "verified_secs_ago": 7200,
            }],
        }),
    )]);
    let out = run(&server, &["offers", "sku-1"]);
    assert!(out.status.success(), "{}", stderr(&out));
    let text = stdout(&out);
    assert!(text.contains("Offers for sku-1 (SGD)"), "{text}");
    assert!(text.contains("MERCHANT") && text.contains("shop.example.com"), "{text}");
    assert!(text.contains("SGD 19.90") && text.contains("SGD 24.90"), "{text}");
    assert!(text.contains("2h ago") && text.contains("Cheapest: SGD 19.90"), "{text}");
    assert!(text.contains("1 offer(s) without a verified price left out."), "{text}");
    assert!(server.requests()[0].starts_with("GET /markets/sg/v1/offers?sku_id=sku-1 "));
}

#[test]
fn price_history_prints_one_table_per_offer() {
    let server = MockServer::start(vec![route(
        "/markets/sg/v1/price_history",
        200,
        json!({
            "sku_id": "sku-1", "price_currency": "SGD", "offers_not_read": 0,
            "window": { "from": 1_798_329_600, "to": 1_798_675_200, "days": 5 },
            "offers": [{
                "offer": "off-1", "observations": 2, "lowest_minor": 1800, "highest_minor": 2000,
                "coverage": { "window_days": 5, "known_days": 2 },
                "days": [
                    { "day": 1_798_502_400, "price_minor": 2000, "in_stock": true, "observed_at": 1_798_503_000 },
                    { "day": 1_798_588_800, "price_minor": 1800, "in_stock": false, "observed_at": 1_798_589_000 },
                ],
            }],
        }),
    )]);
    let out = run(&server, &["price-history", "sku-1", "--days", "5"]);
    assert!(out.status.success(), "{}", stderr(&out));
    let text = stdout(&out);
    assert!(text.contains("Price history for sku-1 (SGD), 2026-12-27 to 2026-12-31"), "{text}");
    assert!(text.contains("Offer off-1: 2/5 days known, low SGD 18.00, high SGD 20.00"), "{text}");
    assert!(text.contains("2026-12-29  SGD 20.00  in stock"), "{text}");
    assert!(text.contains("2026-12-30  SGD 18.00  out"), "{text}");
    let head = &server.requests()[0];
    assert!(head.starts_with("GET /markets/sg/v1/price_history?"), "{head}");
    assert!(head.contains("sku_id=sku-1") && head.contains("days=5"), "{head}");
}

#[test]
fn other_tools_print_pretty_json() {
    let body = json!({ "sku_id": "sku-1", "title": "Trail boot" });
    let server = MockServer::start(vec![route("/markets/sg/v1/product", 200, body.clone())]);
    let out = run(&server, &["product", "sku-1"]);
    assert!(out.status.success());
    assert_eq!(stdout(&out), format!("{}\n", serde_json::to_string_pretty(&body).unwrap()));
}

#[test]
fn compare_repeats_its_list_parameter() {
    let server = MockServer::start(vec![route("/markets/sg/v1/compare", 200, json!({}))]);
    let out = run(&server, &["compare", "a", "b", "c"]);
    assert!(out.status.success());
    assert!(server.requests()[0].contains("?sku_ids=a&sku_ids=b&sku_ids=c "));
}

#[test]
fn a_rate_limit_shows_retry_after_and_the_request_id() {
    let server = MockServer::start(vec![Route {
        path: "/markets/sg/v1/search",
        status: 429,
        headers: vec![("retry-after", "17")],
        body: json!({ "code": "rate_limited", "error": "rate limit exceeded" }).to_string(),
    }]);
    let out = run(&server, &["search", "boots"]);
    assert_eq!(out.status.code(), Some(5));
    assert!(out.stdout.is_empty());
    let err = stderr(&out);
    assert!(err.contains("error: rate limit exceeded (rate_limited, HTTP 429)"), "{err}");
    assert!(err.contains("retry after 17s (Retry-After)"), "{err}");
    assert!(err.contains("request id: req-abc-123"), "{err}");
}

#[test]
fn refusals_map_to_distinct_exit_codes() {
    let cases = [
        ("invalid_argument", 400, 3),
        ("not_in_epoch", 404, 3),
        ("invalid_key", 401, 4),
        ("out_of_scope", 403, 4),
        ("quota_exhausted", 429, 5),
        ("jurisdiction_not_ready", 503, 6),
        ("capability_unavailable", 503, 6),
        ("internal", 500, 6),
    ];
    for (code, status, exit) in cases {
        let server = MockServer::start(vec![route(
            "/markets/sg/v1/gaps",
            status,
            json!({ "code": code, "error": format!("refused: {code}") }),
        )]);
        let out = run(&server, &["gaps"]);
        assert_eq!(out.status.code(), Some(exit), "{code}: {}", stderr(&out));
        assert!(stderr(&out).contains(&format!("({code}, HTTP {status})")), "{}", stderr(&out));
    }
}

#[test]
fn json_mode_also_prints_the_refusal_body_on_stdout() {
    let body = json!({ "code": "jurisdiction_not_ready", "error": "market loading" });
    let server = MockServer::start(vec![route("/markets/sg/v1/trend", 503, body.clone())]);
    let out = run(&server, &["--json", "trend"]);
    assert_eq!(out.status.code(), Some(6));
    assert_eq!(serde_json::from_str::<Value>(&stdout(&out)).unwrap(), body);
    assert!(stderr(&out).contains("retry with backoff"), "{}", stderr(&out));
}

#[test]
fn without_a_key_no_authorization_is_sent_and_the_hint_says_where_to_get_one() {
    let server = MockServer::start(vec![route(
        "/markets/sg/v1/describe",
        401,
        json!({ "code": "missing_key", "error": "an API key is required" }),
    )]);
    let out = cartiq().env("CARTIQ_API_URL", &server.url).arg("describe").output().expect("run");
    assert_eq!(out.status.code(), Some(4));
    let err = stderr(&out);
    assert!(err.contains("CARTIQ_API_KEY") && err.contains("https://www.cartiq.net"), "{err}");
    assert!(!server.requests()[0].to_ascii_lowercase().contains("authorization:"));
}

#[test]
fn a_body_that_is_not_the_apis_is_named_as_such() {
    let server = MockServer::start(vec![Route {
        path: "/markets/sg/v1/search",
        status: 502,
        headers: vec![],
        body: "<html>bad gateway</html>".into(),
    }]);
    let out = run(&server, &["search", "boots"]);
    assert_eq!(out.status.code(), Some(6));
    assert!(stderr(&out).contains("not a CartIQ API error"), "{}", stderr(&out));
}

#[test]
fn an_unreachable_api_is_a_network_error() {
    // Bind and drop, so the port is very likely closed.
    let port = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let out = cartiq()
        .env("CARTIQ_API_KEY", "k")
        .args(["--api-url", &format!("http://127.0.0.1:{port}"), "describe"])
        .output()
        .expect("run");
    assert_eq!(out.status.code(), Some(7), "{}", stderr(&out));
    assert!(stderr(&out).contains("127.0.0.1"), "{}", stderr(&out));
}

#[test]
fn plain_http_to_a_remote_host_and_a_bad_market_are_refused_before_sending() {
    let out = cartiq()
        .env("CARTIQ_API_KEY", "k")
        .args(["--api-url", "http://api.example.com", "describe"])
        .output()
        .expect("run");
    assert_eq!(out.status.code(), Some(2));
    assert!(stderr(&out).contains("must be https"), "{}", stderr(&out));

    let out = cartiq().args(["--market", "sgp", "describe"]).output().expect("run");
    assert_eq!(out.status.code(), Some(2));
    assert!(stderr(&out).contains("two-letter"), "{}", stderr(&out));
}

#[test]
fn describe_prints_a_summary() {
    let server = MockServer::start(vec![route(
        "/markets/sg/v1/describe",
        200,
        json!({
            "version": 7,
            "tools": [
                { "name": "search", "description": "Search.", "capability": "search", "params": [], "input_schema": {} },
                { "name": "gaps", "description": "Gaps.", "capability": "intelligence", "params": [], "input_schema": {} },
            ],
            "unavailable": ["gaps"],
            "hard_facets": ["color"], "soft_facets": ["style"],
            "filterable": ["price_minor"], "sortable": ["price_minor"],
            "filters": [], "notes": ["Prices are in minor units."],
        }),
    )]);
    let out = run(&server, &["describe"]);
    assert!(out.status.success());
    let text = stdout(&out);
    assert!(text.contains("gaps    intelligence  unavailable"), "{text}");
    assert!(text.contains("Hard facets (enforced): color"), "{text}");
    assert!(text.contains("- Prices are in minor units."), "{text}");
}
