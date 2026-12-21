# Changelog

All notable changes to this project are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

cartiq has no tagged releases yet.

### Added

- `cartiq` command-line client with one command per CartIQ API tool: search, describe, resolve, lookup, browse, product, compare, offers, price history, alternatives, position, market analysis, brand brief, assortment gap and why-not.
- Compact table output for the common commands, `--json` for the raw API body, and API refusals on stderr with a hint, `Retry-After` and the request id.
- Release workflow that builds archives with SHA-256 checksums for Linux (x86_64, aarch64), macOS (Intel, Apple silicon) and Windows (x86_64).
- CI on Linux, macOS and Windows; Dependabot version updates.

### Security

- Plain-http API URLs are accepted only for localhost or a loopback IP address, parsed as an address rather than matched by prefix (#1).

[Unreleased]: https://github.com/cartiq-ai/cartiq-cli/commits/main
