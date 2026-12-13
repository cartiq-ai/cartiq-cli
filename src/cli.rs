//! The command line: global options and one subcommand per API tool.
//!
//! Each tool's arguments are a struct whose field names are the API's parameter names, so the
//! query string is the struct serialized (see [`Tool::query`]). `tests/spec.rs` checks every
//! tool and parameter in `spec/openapi.json` against these definitions, so a tool added to the
//! API without a subcommand here fails the build's tests.

use clap::{Args, Parser, Subcommand};
use serde::Serialize;
use serde_json::Value;

pub const DEFAULT_API_URL: &str = "https://serve.cartiq.net";
pub const DEFAULT_MARKET: &str = "sg";

/// CartIQ from the command line: grounded commerce search, prices and market intelligence.
///
/// Get an API key at https://www.cartiq.net and set CARTIQ_API_KEY.
#[derive(Debug, Parser)]
#[command(name = "cartiq", version, about, long_about = None, after_help = AFTER_HELP)]
pub struct Cli {
    /// Market to query, as its two-letter id (sg, jp, us, ...).
    #[arg(long, global = true, help_heading = "Global options", env = "CARTIQ_MARKET", default_value = DEFAULT_MARKET)]
    pub market: String,

    /// API key, sent as `Authorization: Bearer <key>`.
    #[arg(
        long,
        global = true,
        help_heading = "Global options",
        env = "CARTIQ_API_KEY",
        hide_env_values = true
    )]
    pub api_key: Option<String>,

    /// API origin. Must be https, except for a local server on a loopback address.
    #[arg(long, global = true, help_heading = "Global options", env = "CARTIQ_API_URL", default_value = DEFAULT_API_URL)]
    pub api_url: String,

    /// Print the API's raw JSON instead of a human-readable summary.
    #[arg(long, global = true, help_heading = "Global options")]
    pub json: bool,

    #[command(subcommand)]
    pub tool: Tool,
}

const AFTER_HELP: &str = "\
Examples:
  cartiq search \"running shoes\" --facets color=red --limit 5
  cartiq resolve \"Nike Air Zoom Pegasus 41 mens 10.5\"
  cartiq offers <sku_id>
  cartiq price-history <sku_id> --days 60
  cartiq --json describe

Exit codes: 0 ok, 1 error, 2 usage, 3 invalid request, 4 key or access refused,
5 rate limit or quota, 6 service unavailable (retry later), 7 network error.";

/// One subcommand per tool the API publishes at `GET /markets/{market}/v1/<tool>`.
#[derive(Debug, Subcommand)]
pub enum Tool {
    /// Search the resolved catalog, with hard facet filters and verified prices.
    Search(Search),
    /// The query grammar: hard and soft facets, filterable columns, and the tools this market serves.
    Describe(NoArgs),
    /// Paste a messy merchant title and get the canonical product it is.
    Resolve(Resolve),
    /// Look up a product by barcode (EAN-13, UPC-A, UPC-E, GTIN-14 or ISBN-10).
    Lookup(Lookup),
    /// Products carrying one tag (category, facet or brand), with no query text.
    Browse(Browse),
    /// Read one product by its SKU id.
    Product(SkuOnly),
    /// Align several products on the facet vocabulary and show where they differ.
    Compare(Compare),
    /// Current offers for one SKU: price, shipping, stock and freshness.
    Offers(Offers),
    /// A SKU's dated daily prices over the last N days.
    #[command(alias = "price_history")]
    PriceHistory(PriceHistory),
    /// Supply in each market cell: SKUs, brands, merchants, prices and concentration.
    #[command(alias = "market_map")]
    MarketMap(Category),
    /// Ranked market gaps, each with its evidence.
    Gaps(Category),
    /// Where one SKU sits in its market.
    Position(SkuOnly),
    /// Products that compete with this one.
    Alternatives(Alternatives),
    /// Why a listing did or did not resolve to a canonical product, with a concrete fix.
    #[command(alias = "why_not")]
    WhyNot(WhyNot),
    /// How supply and demand moved between published epochs.
    Trend(Category),
    /// Markets people ask for and nobody serves.
    Whitespace(Category),
    /// The facet values a brand's peers carry and it does not, per category.
    #[command(alias = "brand_brief")]
    BrandBrief(BrandBrief),
    /// What merchants with deeply overlapping catalogs carry and a merchant does not.
    #[command(alias = "assortment_gap")]
    AssortmentGap(AssortmentGap),
}

impl Tool {
    /// The tool's name in the API path.
    pub fn name(&self) -> &'static str {
        match self {
            Tool::Search(_) => "search",
            Tool::Describe(_) => "describe",
            Tool::Resolve(_) => "resolve",
            Tool::Lookup(_) => "lookup",
            Tool::Browse(_) => "browse",
            Tool::Product(_) => "product",
            Tool::Compare(_) => "compare",
            Tool::Offers(_) => "offers",
            Tool::PriceHistory(_) => "price_history",
            Tool::MarketMap(_) => "market_map",
            Tool::Gaps(_) => "gaps",
            Tool::Position(_) => "position",
            Tool::Alternatives(_) => "alternatives",
            Tool::WhyNot(_) => "why_not",
            Tool::Trend(_) => "trend",
            Tool::Whitespace(_) => "whitespace",
            Tool::BrandBrief(_) => "brand_brief",
            Tool::AssortmentGap(_) => "assortment_gap",
        }
    }

    /// The tool's arguments as query-string pairs. A list repeats its parameter; an unset
    /// option or a false switch is left out, so the API applies its own default.
    pub fn query(&self) -> Vec<(String, String)> {
        let value = match self {
            Tool::Search(a) => serde_json::to_value(a),
            Tool::Describe(a) => serde_json::to_value(a),
            Tool::Resolve(a) => serde_json::to_value(a),
            Tool::Lookup(a) => serde_json::to_value(a),
            Tool::Browse(a) => serde_json::to_value(a),
            Tool::Product(a) | Tool::Position(a) => serde_json::to_value(a),
            Tool::Compare(a) => serde_json::to_value(a),
            Tool::Offers(a) => serde_json::to_value(a),
            Tool::PriceHistory(a) => serde_json::to_value(a),
            Tool::MarketMap(a) | Tool::Gaps(a) | Tool::Trend(a) | Tool::Whitespace(a) => {
                serde_json::to_value(a)
            }
            Tool::Alternatives(a) => serde_json::to_value(a),
            Tool::WhyNot(a) => serde_json::to_value(a),
            Tool::BrandBrief(a) => serde_json::to_value(a),
            Tool::AssortmentGap(a) => serde_json::to_value(a),
        };
        // Serializing plain structs of strings, numbers and lists cannot fail.
        pairs(&value.expect("arguments serialize"))
    }
}

fn pairs(value: &Value) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let Some(object) = value.as_object() else { return out };
    for (name, value) in object {
        match value {
            Value::Null | Value::Bool(false) => {}
            Value::Array(items) => {
                out.extend(items.iter().map(|item| (name.clone(), scalar(item))));
            }
            other => out.push((name.clone(), scalar(other))),
        }
    }
    out
}

fn scalar(value: &Value) -> String {
    match value {
        Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

// ---------------------------------------------------------------------------
// Arguments, one struct per parameter list. Field names are the API's parameter names.
// ---------------------------------------------------------------------------

#[derive(Debug, Args, Serialize)]
pub struct NoArgs {}

#[derive(Debug, Args, Serialize)]
pub struct Search {
    /// Free text over the canonical product descriptor (at most 48 terms).
    pub q: String,
    /// Optional; must equal the market being queried.
    #[arg(long)]
    pub region: Option<String>,
    /// Exact price ceiling, in minor units (cents) of the response's currency.
    #[arg(long)]
    pub max_price_minor: Option<u64>,
    /// Only offers observed in stock.
    #[arg(long)]
    pub in_stock: bool,
    /// Refuse prices not verified within this many seconds.
    #[arg(long)]
    pub max_price_age_secs: Option<u64>,
    /// `key=value` over hard facets (see `describe`). Repeatable.
    #[arg(long, value_name = "KEY=VALUE", alias = "facet")]
    pub facets: Vec<String>,
    /// `field OP value` over filterable columns (>=, <=, >, <, =). Repeatable.
    #[arg(long, value_name = "FILTER", alias = "filter")]
    pub filters: Vec<String>,
    /// Reorder the candidate pool by a column; `-field` descends.
    #[arg(long, value_name = "FIELD", allow_hyphen_values = true)]
    pub rerank_by: Option<String>,
    /// Maximum hits (1-100; the API's default is 10).
    #[arg(long)]
    pub limit: Option<u32>,
    /// The market's reference currency (default) or its native one, e.g. SGD in sg.
    #[arg(long)]
    pub currency: Option<String>,
}

#[derive(Debug, Args, Serialize)]
pub struct Resolve {
    /// A messy merchant title or a pasted product name.
    pub q: String,
    /// Optional; must equal the market being queried.
    #[arg(long)]
    pub region: Option<String>,
}

#[derive(Debug, Args, Serialize)]
pub struct Lookup {
    /// A barcode as scanned or typed: EAN-13, UPC-A, UPC-E, GTIN-14 or ISBN-10.
    pub gtin: String,
}

#[derive(Debug, Args, Serialize)]
pub struct Browse {
    /// One tag: `category:<slug>`, `facet:<key>=<value>` or `brand:<name>`.
    pub tag: String,
    /// Only offers observed in stock.
    #[arg(long)]
    pub in_stock: bool,
    /// Exact price ceiling, in minor units of the response's currency.
    #[arg(long)]
    pub max_price_minor: Option<u64>,
    /// Maximum hits (1-50; the API's default is 20).
    #[arg(long)]
    pub limit: Option<u32>,
    /// The market's reference currency (default) or its native one.
    #[arg(long)]
    pub currency: Option<String>,
}

#[derive(Debug, Args, Serialize)]
pub struct SkuOnly {
    /// The resolved SKU id.
    pub sku_id: String,
}

#[derive(Debug, Args, Serialize)]
pub struct Compare {
    /// Two or more resolved SKU ids to compare.
    #[arg(required = true, num_args = 2..)]
    pub sku_ids: Vec<String>,
}

#[derive(Debug, Args, Serialize)]
pub struct Offers {
    /// The resolved SKU id.
    pub sku_id: String,
    /// The market's reference currency (default) or its native one.
    #[arg(long)]
    pub currency: Option<String>,
}

#[derive(Debug, Args, Serialize)]
pub struct PriceHistory {
    /// The resolved SKU id.
    pub sku_id: String,
    /// Trailing days of history, including today (1-90; the API's default is 30).
    #[arg(long)]
    pub days: Option<u32>,
    /// The market's reference currency (default) or its native one.
    #[arg(long)]
    pub currency: Option<String>,
}

/// The arguments of the market-level tools: market_map, gaps, trend and whitespace.
#[derive(Debug, Args, Serialize)]
pub struct Category {
    /// Category leaf slug; omit for every category in the market.
    #[arg(long)]
    pub category: Option<String>,
    /// Optional; must equal the market being queried.
    #[arg(long)]
    pub region: Option<String>,
    /// Maximum rows (1-500; the API's default is 50 for market-map, 25 otherwise).
    #[arg(long)]
    pub limit: Option<u32>,
}

#[derive(Debug, Args, Serialize)]
pub struct Alternatives {
    /// The resolved SKU id.
    pub sku_id: String,
    /// Maximum rows (1-200; the API's default is 20).
    #[arg(long)]
    pub limit: Option<u32>,
    /// The market's reference currency (default) or its native one.
    #[arg(long)]
    pub currency: Option<String>,
}

#[derive(Debug, Args, Serialize)]
pub struct WhyNot {
    /// Your merchant domain, exactly as verified with CartIQ.
    #[arg(long)]
    pub merchant: String,
    /// The product page URL as your storefront publishes it.
    #[arg(long)]
    pub url: String,
}

#[derive(Debug, Args, Serialize)]
pub struct BrandBrief {
    /// The brand as the catalog names it; case is ignored.
    pub brand: String,
    /// Maximum rows (1-20; the API's default is 20).
    #[arg(long)]
    pub limit: Option<u32>,
}

#[derive(Debug, Args, Serialize)]
pub struct AssortmentGap {
    /// Merchant host, e.g. example.com.
    pub merchant: String,
    /// How deep a merchant's overlap must be to count as core (1-1000).
    #[arg(long)]
    pub min_core: Option<u32>,
    /// Maximum rows (1-500).
    #[arg(long)]
    pub limit: Option<u32>,
}
