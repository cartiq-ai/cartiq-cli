# Contributing

Thanks for your interest in improving the `cartiq` CLI. Bug reports, documentation fixes and
pull requests are all welcome.

## Before you start

- For anything larger than a small fix, please open an issue first so we can agree on the
  approach.
- Security issues go to security@cartiq.net, not to the issue tracker. See
  [SECURITY.md](SECURITY.md).

## Development

The toolchain is pinned in `rust-toolchain.toml`; `rustup` installs it automatically.

```sh
cargo build
cargo fmt --all --check
cargo clippy --all-targets -- -D warnings
cargo test
```

CI runs exactly these three checks, and a pull request must pass all of them. The tests never
touch the network: `tests/cli.rs` runs the real binary against a mock HTTP server on a local
socket.

## Layout

- `src/cli.rs` — global options and one subcommand per API tool. Each tool's argument struct
  uses the API's parameter names as field names; the struct serialized is the query string.
- `src/client.rs` — the HTTP request.
- `src/errors.rs` — the API's refusal codes, hints, and exit statuses.
- `src/render.rs` — human-readable output.
- `spec/openapi.json` — a vendored copy of the API contract.
- `tests/spec.rs` — checks the CLI against `spec/openapi.json`.

## When the API changes

1. Replace `spec/openapi.json` with the new contract.
2. Run `cargo test`. `tests/spec.rs` names every tool without a subcommand, every parameter
   without a matching argument, and every error code whose status or retry guidance changed.
3. Update `src/cli.rs` and `src/errors.rs` until it passes, and the README if a command
   changed.

## Ground rules

- **`--json` is the API's body, unchanged.** Human output may summarize, but must never hide
  data silently: an unexpected shape falls back to pretty JSON.
- **Errors go to stderr** with the API's `code`, a hint, and the `x-request-id`.
- **Keep it small.** New dependencies need a good reason.

## Commits and pull requests

Keep commits focused and describe *why* a change is needed. By contributing you agree that
your contributions are licensed under the MIT License in [LICENSE](LICENSE).

## Releasing

1. Move the `## [Unreleased]` entries in [CHANGELOG.md](CHANGELOG.md) into a new `## [X.Y.Z] - YYYY-MM-DD` section, bump `version` in `Cargo.toml`, and update the links at the bottom.
2. Tag the release commit `vX.Y.Z` and push the tag (`git tag vX.Y.Z && git push origin vX.Y.Z`).
3. The `Release` workflow builds the binaries and publishes the GitHub Release with that changelog section as its notes. If the section is missing, the release job fails and nothing is published.
