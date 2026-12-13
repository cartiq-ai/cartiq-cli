//! The API's refusal codes, what to tell the user about each, and the exit status for each.
//!
//! The table mirrors the `Error` schema in `spec/openapi.json` (each code's `x-status` and
//! `x-retry`); `tests/spec.rs` fails if the two disagree.

/// What the API says to do next after a refusal (`x-retry` in the spec).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Retry {
    /// Retrying the same request will not help.
    Never,
    /// Wait for the `Retry-After` header, then retry.
    AfterHeader,
    /// A transient failure: retry with backoff.
    Backoff,
    /// The market does not serve this yet; retry after its next data publication.
    AfterPublication,
}

impl Retry {
    pub fn as_str(self) -> &'static str {
        match self {
            Retry::Never => "never",
            Retry::AfterHeader => "after_header",
            Retry::Backoff => "backoff",
            Retry::AfterPublication => "after_publication",
        }
    }
}

/// Process exit statuses. `2` is clap's own status for a usage error.
pub mod exit {
    pub const OK: u8 = 0;
    pub const FAILURE: u8 = 1;
    pub const USAGE: u8 = 2;
    pub const INVALID_REQUEST: u8 = 3;
    pub const ACCESS: u8 = 4;
    pub const RATE_LIMITED: u8 = 5;
    pub const UNAVAILABLE: u8 = 6;
    pub const NETWORK: u8 = 7;
}

/// Every refusal code: its HTTP status and its retry guidance.
pub const CODES: &[(&str, u16, Retry)] = &[
    ("invalid_argument", 400, Retry::Never),
    ("invalid_gtin", 400, Retry::Never),
    ("unknown_parameter", 400, Retry::Never),
    ("repeated_parameter", 400, Retry::Never),
    ("region_mismatch", 400, Retry::Never),
    ("unknown_category", 400, Retry::Never),
    ("unknown_tool", 404, Retry::Never),
    ("not_in_epoch", 404, Retry::Never),
    ("capability_unavailable", 503, Retry::AfterPublication),
    ("jurisdiction_not_configured", 404, Retry::Never),
    ("jurisdiction_not_ready", 503, Retry::Backoff),
    ("draining", 503, Retry::Backoff),
    ("select_jurisdiction", 400, Retry::Never),
    ("missing_key", 401, Retry::Never),
    ("invalid_key", 401, Retry::Never),
    ("rate_limited", 429, Retry::AfterHeader),
    ("quota_exhausted", 429, Retry::Never),
    ("quota_unavailable", 503, Retry::AfterHeader),
    ("out_of_scope", 403, Retry::Never),
    ("app_budget_exhausted", 429, Retry::AfterHeader),
    ("origin_not_allowed", 403, Retry::Never),
    ("timeout", 504, Retry::Backoff),
    ("unavailable", 503, Retry::Backoff),
    ("internal", 500, Retry::Backoff),
];

/// The retry guidance for a code, when the code is one the spec names.
pub fn retry_of(code: &str) -> Option<Retry> {
    CODES.iter().find(|(c, _, _)| *c == code).map(|(_, _, r)| *r)
}

/// The exit status for a refusal: by its code's class when known, otherwise by HTTP status.
pub fn exit_status(code: Option<&str>, status: u16) -> u8 {
    let status = code
        .and_then(|c| CODES.iter().find(|(known, _, _)| *known == c))
        .map(|(_, s, _)| *s)
        .unwrap_or(status);
    match code {
        Some("quota_unavailable") => return exit::RATE_LIMITED,
        Some("capability_unavailable") => return exit::UNAVAILABLE,
        _ => {}
    }
    match status {
        401 | 403 => exit::ACCESS,
        429 => exit::RATE_LIMITED,
        400..=499 => exit::INVALID_REQUEST,
        500..=599 => exit::UNAVAILABLE,
        _ => exit::FAILURE,
    }
}

/// A line of advice for a refusal, beyond the API's own message.
pub fn hint(code: &str, retry_after: Option<&str>) -> Option<String> {
    let specific = match code {
        "missing_key" => {
            Some("set CARTIQ_API_KEY or pass --api-key; get a key at https://www.cartiq.net".into())
        }
        "invalid_key" => Some(
            "check the key in CARTIQ_API_KEY or --api-key; a newly created key may not be live yet"
                .into(),
        ),
        "quota_exhausted" => {
            Some("the monthly quota is used up; retrying will not help until it renews".into())
        }
        "jurisdiction_not_configured" | "select_jurisdiction" => {
            Some("check --market (or CARTIQ_MARKET)".into())
        }
        "unknown_tool" => {
            Some("this market does not publish that tool; see `cartiq describe`".into())
        }
        "unknown_category" => Some("use a category leaf slug from this market's taxonomy".into()),
        _ => None,
    };
    if specific.is_some() {
        return specific;
    }
    match retry_of(code)? {
        Retry::Never => None,
        Retry::AfterHeader => Some(match retry_after {
            Some(secs) => format!("retry after {secs}s (Retry-After)"),
            None => "retry later".into(),
        }),
        Retry::Backoff => Some("temporary; retry with backoff".into()),
        Retry::AfterPublication => Some(
            "this market does not serve this tool yet; try again after its next data publication"
                .into(),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exit_statuses_follow_the_class_of_the_refusal() {
        assert_eq!(exit_status(Some("invalid_argument"), 400), exit::INVALID_REQUEST);
        assert_eq!(exit_status(Some("not_in_epoch"), 404), exit::INVALID_REQUEST);
        assert_eq!(exit_status(Some("missing_key"), 401), exit::ACCESS);
        assert_eq!(exit_status(Some("out_of_scope"), 403), exit::ACCESS);
        assert_eq!(exit_status(Some("rate_limited"), 429), exit::RATE_LIMITED);
        assert_eq!(exit_status(Some("quota_unavailable"), 503), exit::RATE_LIMITED);
        assert_eq!(exit_status(Some("jurisdiction_not_ready"), 503), exit::UNAVAILABLE);
        assert_eq!(exit_status(Some("capability_unavailable"), 503), exit::UNAVAILABLE);
        assert_eq!(exit_status(None, 502), exit::UNAVAILABLE);
        assert_eq!(exit_status(Some("a_future_code"), 418), exit::INVALID_REQUEST);
        assert_eq!(exit_status(None, 302), exit::FAILURE);
    }

    #[test]
    fn hints_name_the_next_step() {
        assert!(hint("missing_key", None).unwrap().contains("CARTIQ_API_KEY"));
        assert_eq!(hint("rate_limited", Some("12")).unwrap(), "retry after 12s (Retry-After)");
        assert_eq!(hint("rate_limited", None).unwrap(), "retry later");
        assert!(hint("timeout", None).unwrap().contains("backoff"));
        assert_eq!(hint("invalid_argument", None), None);
        assert_eq!(hint("a_future_code", None), None);
    }
}
