//! The HTTP side: one authenticated GET per command.

use std::time::Duration;

/// Longer than the API's own request deadline, so the API's `timeout` refusal arrives as an
/// answer rather than being cut off here first.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(30);

/// An answer from the API, whatever its status.
#[derive(Debug)]
pub struct Answer {
    pub status: u16,
    pub request_id: Option<String>,
    pub retry_after: Option<String>,
    pub body: String,
}

impl Answer {
    pub fn is_success(&self) -> bool {
        (200..300).contains(&self.status)
    }
}

pub struct Client {
    http: reqwest::blocking::Client,
    base: String,
    key: Option<String>,
}

impl Client {
    pub fn new(base: &str, key: Option<String>) -> Result<Self, String> {
        let http = reqwest::blocking::Client::builder()
            .timeout(REQUEST_TIMEOUT)
            .user_agent(concat!("cartiq-cli/", env!("CARGO_PKG_VERSION")))
            .build()
            .map_err(|e| format!("could not build the HTTP client: {e}"))?;
        Ok(Client { http, base: base.to_string(), key })
    }

    /// GET `path` with `query`. `Err` is a transport failure: no answer was received.
    pub fn get(&self, path: &str, query: &[(String, String)]) -> Result<Answer, String> {
        let url = format!("{}{path}", self.base);
        let mut request = self.http.get(&url).query(query);
        if let Some(key) = &self.key {
            request = request.bearer_auth(key);
        }
        let response = request.send().map_err(|e| describe_transport_error(&self.base, &e))?;
        let header = |name: &str| {
            response
                .headers()
                .get(name)
                .and_then(|v| v.to_str().ok())
                .map(|v| v.trim().to_string())
                .filter(|v| !v.is_empty())
        };
        let status = response.status().as_u16();
        let request_id = header("x-request-id");
        let retry_after = header("retry-after");
        let body =
            response.text().map_err(|e| format!("could not read the answer from {url}: {e}"))?;
        Ok(Answer { status, request_id, retry_after, body })
    }
}

fn describe_transport_error(base: &str, error: &reqwest::Error) -> String {
    let what = if error.is_timeout() {
        "timed out waiting for".to_string()
    } else if error.is_connect() {
        "could not connect to".to_string()
    } else {
        "could not reach".to_string()
    };
    // reqwest's own message repeats the URL; its source carries the cause.
    let cause = std::error::Error::source(error).map(|s| format!(": {s}")).unwrap_or_default();
    format!("{what} {base}{cause}")
}

/// Check an API origin: `https`, or plain `http` to a loopback address only, because the key
/// is sent with every request.
pub fn check_base(url: &str) -> Result<String, String> {
    let base = url.trim().trim_end_matches('/').to_string();
    if base.starts_with("https://") {
        return Ok(base);
    }
    if let Some(rest) = base.strip_prefix("http://") {
        let host = rest.split(['/', '?']).next().unwrap_or("");
        let host = match host.strip_prefix('[') {
            Some(v6) => v6.split(']').next().unwrap_or(""),
            None => host.rsplit_once(':').map_or(host, |(h, _)| h),
        };
        let loopback = host.eq_ignore_ascii_case("localhost")
            || host.parse::<std::net::IpAddr>().is_ok_and(|ip| ip.is_loopback());
        if loopback && !rest.split(['/', '?', '#']).next().unwrap_or("").contains('@') {
            return Ok(base);
        }
    }
    Err(format!(
        "--api-url must be https (the API key is sent with every request); got {base:?}. \
         Plain http is accepted only for a local server on a loopback address."
    ))
}

/// Check a market id: two lowercase ASCII letters.
pub fn check_market(market: &str) -> Result<String, String> {
    let market = market.trim().to_ascii_lowercase();
    if market.len() == 2 && market.bytes().all(|b| b.is_ascii_lowercase()) {
        Ok(market)
    } else {
        Err(format!("--market must be a two-letter market id such as `sg`; got {market:?}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_key_goes_only_to_https_or_a_loopback_server() {
        assert_eq!(check_base("https://serve.cartiq.net/").unwrap(), "https://serve.cartiq.net");
        assert!(check_base("http://127.0.0.1:8080").is_ok());
        assert!(check_base("http://localhost:8080/").is_ok());
        assert!(check_base("http://[::1]:8080").is_ok());
        assert!(check_base("http://example.com").is_err());
        assert!(check_base("http://localhost.example.com").is_err());
        assert!(check_base("http://127.0.0.1.example.com").is_err());
        assert!(check_base("http://127.example.com:8080").is_err());
        assert!(check_base("http://localhost@example.com").is_err());
        assert!(check_base("http://127.0.0.1@example.com").is_err());
        assert!(check_base("http://127.0.0.2:9000/").is_ok());
        assert!(check_base("http://LOCALHOST:8080").is_ok());
        assert!(check_base("ftp://example.com").is_err());
    }

    #[test]
    fn a_market_is_two_letters() {
        assert_eq!(check_market("SG").unwrap(), "sg");
        assert!(check_market("sgp").is_err());
        assert!(check_market("s1").is_err());
    }
}
