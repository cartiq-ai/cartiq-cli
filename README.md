# cartiq

[![CI](https://github.com/cartiq-ai/cartiq-cli/actions/workflows/ci.yml/badge.svg)](https://github.com/cartiq-ai/cartiq-cli/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

The command-line client for the [CartIQ](https://www.cartiq.net) commerce API: search
resolved product catalogs, resolve messy titles and barcodes to canonical products, check
offers and price history, and run market intelligence, from your terminal or a script.

```console
$ cartiq search "trail running shoes" --facets color=red --in-stock --limit 3
SKU         TITLE                          BRAND  PRICE      STOCK
sku-8f2c1a  Trail running shoe, red, men   Acme   SGD 129.50  in stock
sku-1d07b3  Lightweight trail shoe, red    Zenit  SGD 98.00   in stock
sku-c45e90  Waterproof trail runner, red   Acme   SGD 149.00  in stock

3 shown of 41 matching (200 examined); ordering is not exhaustive
Facet coverage: color 96%
```

## Install

### Prebuilt binaries

Download the archive for your platform from the
[latest release](https://github.com/cartiq-ai/cartiq-cli/releases/latest) (Linux x86_64/aarch64,
macOS Intel/Apple silicon, Windows x86_64), unpack it, and put `cartiq` on your `PATH`. Each
archive has a `.sha256` checksum beside it.

```sh
# example: macOS on Apple silicon
VERSION=v0.1.0
curl -LO https://github.com/cartiq-ai/cartiq-cli/releases/download/$VERSION/cartiq-$VERSION-aarch64-apple-darwin.tar.gz
tar xzf cartiq-$VERSION-aarch64-apple-darwin.tar.gz
install cartiq-$VERSION-aarch64-apple-darwin/cartiq /usr/local/bin/
```

### From source

With a Rust toolchain ([rustup](https://rustup.rs)):

```sh
cargo install --git https://github.com/cartiq-ai/cartiq-cli
```

## Configure

Get an API key at **https://www.cartiq.net**, then:

```sh
export CARTIQ_API_KEY=your-key
export CARTIQ_MARKET=sg        # optional; default sg
```

| flag | environment | default | meaning |
|---|---|---|---|
| `--api-key` | `CARTIQ_API_KEY` | | your API key, sent as `Authorization: Bearer <key>` |
| `--market` | `CARTIQ_MARKET` | `sg` | the market, as its two-letter id (`sg`, `jp`, `us`, ...) |
| `--api-url` | `CARTIQ_API_URL` | `https://serve.cartiq.net` | the API origin; must be `https` (plain `http` only for a loopback address) |
| `--json` | | off | print the API's raw JSON instead of a summary |

Flags override environment variables. Prefer the environment variable for the key: a
command-line argument is kept in shell history.

## Commands

One command per API tool. Every tool is `GET /markets/{market}/v1/<tool>`; the flags are the
tool's parameters (`--max-price-minor` is `max_price_minor`), and list parameters are
repeatable. Run `cartiq <command> --help` for each one's parameters and bounds.

| command | what it does |
|---|---|
| `search <q>` | search the catalog; `--facets`, `--filters`, `--max-price-minor`, `--in-stock`, `--rerank-by`, `--limit`, `--currency` |
| `describe` | the query grammar: hard and soft facets, filterable columns, which tools this market serves |
| `resolve <q>` | a messy merchant title to the canonical product |
| `lookup <gtin>` | a barcode (EAN-13, UPC-A, UPC-E, GTIN-14, ISBN-10) to the product |
| `browse <tag>` | products carrying one tag: `category:<slug>`, `facet:<k>=<v>`, `brand:<name>` |
| `product <sku_id>` | one product by SKU id |
| `compare <sku_id> <sku_id>...` | align products on facets and show where they differ |
| `offers <sku_id>` | current offers: price, shipping, delivered cost, stock, freshness |
| `price-history <sku_id>` | dated daily prices; `--days` (1-90) |
| `alternatives <sku_id>` | products that compete with this one |
| `position <sku_id>` | where a SKU sits in its market |
| `market-map`, `gaps`, `trend`, `whitespace` | market-level analysis; `--category`, `--limit` |
| `brand-brief <brand>` | facet values a brand's peers carry and it does not |
| `assortment-gap <merchant>` | what overlapping merchants carry and this one does not |
| `why-not --merchant <domain> --url <url>` | why a listing did or did not resolve, with a fix |

Commands with underscores in the API name also accept that spelling (`price_history`).

## Examples

```sh
# What can I filter on in this market?
cartiq describe

# Search with hard facet filters and a price ceiling (minor units: 15000 = 150.00)
cartiq search "running shoes" --facets color=red --facets size=10 --max-price-minor 15000

# Re-rank the candidates by price, cheapest first
cartiq search "usb-c charger" --rerank-by price_minor --limit 20

# Resolve a messy title, then read its offers and 60 days of prices
cartiq resolve "ACME TrailRunner 2 mens trail shoe sz 10 blk"
cartiq offers sku-8f2c1a
cartiq price-history sku-8f2c1a --days 60

# Scan a barcode
cartiq lookup 4006381333931

# Compare three products
cartiq compare sku-8f2c1a sku-1d07b3 sku-c45e90

# Market intelligence in another market, as JSON for a script
cartiq --market jp --json gaps --category running-shoes --limit 10 | jq '.'
```

## Output

By default `search`, `browse`, `offers`, `price-history` and `describe` print a compact table
or summary; every other command prints the API's answer as pretty JSON. With `--json`, the
API's body is printed unchanged, which is what scripts should use.

Prices in the API are integers in minor units of the answer's `price_currency`; the tables
show them in major units (`SGD 129.50`).

## Errors and exit codes

Every API refusal is `{"code", "error"}`. The CLI prints it on stderr with a hint and the
`x-request-id` (quote it when reporting a problem). When the API says to wait for
`Retry-After`, the wait is shown:

```console
$ cartiq search boots
error: rate limit exceeded (rate_limited, HTTP 429)
hint: retry after 17s (Retry-After)
request id: 7c1e2f0a9b
```

With `--json`, the refusal body is also printed on stdout so a script can read `code`.

| exit | meaning |
|---|---|
| 0 | success |
| 1 | other error |
| 2 | usage error (bad flags, bad `--market` or `--api-url`) |
| 3 | invalid request (`invalid_argument`, `unknown_parameter`, `not_in_epoch`, ...) |
| 4 | key or access refused (`missing_key`, `invalid_key`, `out_of_scope`, ...) |
| 5 | rate limit or quota (`rate_limited`, `quota_exhausted`, ...) |
| 6 | service unavailable; retry later (`jurisdiction_not_ready`, `capability_unavailable`, `timeout`, 5xx) |
| 7 | network error: the API could not be reached |

## Use with AI agents

To give an AI agent these tools directly, see the MCP server,
[cartiq-ai/cartiq-mcp](https://github.com/cartiq-ai/cartiq-mcp).

## Development

See [CONTRIBUTING.md](CONTRIBUTING.md). The API contract is vendored at
[`spec/openapi.json`](spec/openapi.json), and `cargo test` checks that every tool and
parameter in it has a command and flag here.

## Security

Please report vulnerabilities to security@cartiq.net. See [SECURITY.md](SECURITY.md).

## License

[MIT](LICENSE) © 2026 CartIQ
