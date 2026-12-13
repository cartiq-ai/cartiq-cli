//! `cartiq` — a command-line client for the CartIQ commerce API.
//!
//! Every tool is `GET /markets/{market}/v1/<tool>` with the API key as a bearer token. This
//! crate is the binary's implementation; it is a library only so the tests can reach the
//! command definitions.

pub mod cli;
pub mod client;
pub mod errors;
pub mod render;

use cli::Cli;
use errors::exit;
use serde_json::Value;
use std::io::Write;

/// Run one parsed command line and return the process exit status.
pub fn run(cli: Cli) -> u8 {
    let market = match client::check_market(&cli.market) {
        Ok(m) => m,
        Err(e) => return fail(&e, exit::USAGE),
    };
    let base = match client::check_base(&cli.api_url) {
        Ok(b) => b,
        Err(e) => return fail(&e, exit::USAGE),
    };
    let key = cli.api_key.map(|k| k.trim().to_string()).filter(|k| !k.is_empty());
    let client = match client::Client::new(&base, key) {
        Ok(c) => c,
        Err(e) => return fail(&e, exit::FAILURE),
    };

    let tool = cli.tool.name();
    let path = format!("/markets/{market}/v1/{tool}");
    let answer = match client.get(&path, &cli.tool.query()) {
        Ok(a) => a,
        Err(e) => return fail(&e, exit::NETWORK),
    };

    if answer.is_success() {
        let out = if cli.json {
            render::ensure_newline(&answer.body)
        } else {
            render::human(tool, &answer.body)
        };
        print_stdout(&out);
        return exit::OK;
    }
    refusal(&answer, &base, cli.json)
}

/// Report a non-2xx answer on stderr (and, with `--json`, the API's body on stdout).
fn refusal(answer: &client::Answer, base: &str, json: bool) -> u8 {
    let parsed: Option<(String, String)> = serde_json::from_str::<Value>(&answer.body)
        .ok()
        .and_then(|v| Some((v.get("code")?.as_str()?.to_string(), text_of(&v["error"]))));
    let mut err = String::new();
    let code = match &parsed {
        Some((code, message)) => {
            err.push_str(&format!("error: {message} ({code}, HTTP {})\n", answer.status));
            if let Some(hint) = errors::hint(code, answer.retry_after.as_deref()) {
                err.push_str(&format!("hint: {hint}\n"));
            } else if let Some(secs) = &answer.retry_after {
                err.push_str(&format!("hint: retry after {secs}s (Retry-After)\n"));
            }
            Some(code.as_str())
        }
        None => {
            err.push_str(&format!(
                "error: {base} answered HTTP {} with a body that is not a CartIQ API error\n",
                answer.status
            ));
            None
        }
    };
    if let Some(id) = &answer.request_id {
        err.push_str(&format!("request id: {id} (quote it when reporting a problem)\n"));
    }
    if json && parsed.is_some() {
        print_stdout(&render::ensure_newline(&answer.body));
    }
    let _ = std::io::stderr().write_all(err.as_bytes());
    errors::exit_status(code, answer.status)
}

fn text_of(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Null => "the API refused the request".into(),
        other => other.to_string(),
    }
}

fn fail(message: &str, status: u8) -> u8 {
    eprintln!("error: {message}");
    status
}

/// Write to stdout, ignoring a closed pipe (`cartiq ... | head`).
fn print_stdout(text: &str) {
    let mut out = std::io::stdout().lock();
    let _ = out.write_all(text.as_bytes()).and_then(|()| out.flush());
}
