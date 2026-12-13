//! The command line against the API contract in `spec/openapi.json`.
//!
//! Every tool path in the spec must have a subcommand, every query parameter must have an
//! argument of the same name that reaches the query string under that name, and the error
//! code table must match the spec's. Updating `spec/openapi.json` to a newer API version and
//! running `cargo test` says exactly what the CLI is missing.

use cartiq_cli::cli::Cli;
use cartiq_cli::errors::CODES;
use clap::{ArgAction, CommandFactory, Parser};
use serde_json::Value;
use std::collections::BTreeSet;

const TOOL_PREFIX: &str = "/markets/{jurisdiction}/v1/";
const GLOBALS: [&str; 4] = ["market", "api_key", "api_url", "json"];

fn spec() -> Value {
    let text = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/spec/openapi.json"))
        .expect("spec/openapi.json");
    serde_json::from_str(&text).expect("spec is JSON")
}

/// Each tool in the spec, with its query parameters.
fn tools(spec: &Value) -> Vec<(String, Vec<Value>)> {
    let paths = spec["paths"].as_object().expect("paths");
    let mut tools: Vec<(String, Vec<Value>)> = paths
        .iter()
        .filter_map(|(path, item)| {
            let name = path.strip_prefix(TOOL_PREFIX)?;
            let params = item["get"]["parameters"]
                .as_array()
                .expect("parameters")
                .iter()
                .filter(|p| p["in"] == "query")
                .cloned()
                .collect();
            Some((name.to_string(), params))
        })
        .collect();
    tools.sort_by(|a, b| a.0.cmp(&b.0));
    tools
}

fn subcommand<'a>(command: &'a clap::Command, tool: &str) -> Option<&'a clap::Command> {
    command.get_subcommands().find(|s| {
        s.get_name() == tool.replace('_', "-") || s.get_all_aliases().any(|alias| alias == tool)
    })
}

#[test]
fn the_spec_has_the_tools_this_test_expects() {
    // Guards the test itself: a spec with a different path layout would otherwise make every
    // check below pass vacuously.
    let names: Vec<String> = tools(&spec()).into_iter().map(|(name, _)| name).collect();
    assert_eq!(names.len(), 18, "{names:?}");
    for expected in ["search", "describe", "offers", "price_history", "assortment_gap"] {
        assert!(names.iter().any(|n| n == expected), "{expected} missing from {names:?}");
    }
}

#[test]
fn every_tool_in_the_spec_has_a_subcommand_and_no_subcommand_is_extra() {
    let spec = spec();
    let command = Cli::command();
    let tools = tools(&spec);
    for (tool, _) in &tools {
        assert!(subcommand(&command, tool).is_some(), "no subcommand for the `{tool}` tool");
    }
    let subcommands = command.get_subcommands().filter(|s| s.get_name() != "help").count();
    assert_eq!(subcommands, tools.len(), "a subcommand with no tool in the spec");
}

#[test]
fn every_parameter_has_an_argument_of_the_same_name_shape_and_requiredness() {
    let spec = spec();
    let command = Cli::command();
    for (tool, params) in tools(&spec) {
        let sub = subcommand(&command, &tool).expect("subcommand");
        let spec_names: BTreeSet<String> =
            params.iter().map(|p| p["name"].as_str().expect("name").to_string()).collect();
        let arg_names: BTreeSet<String> = sub
            .get_arguments()
            .map(|a| a.get_id().to_string())
            .filter(|id| !GLOBALS.contains(&id.as_str()) && id != "help")
            .collect();
        assert_eq!(arg_names, spec_names, "`{tool}`: arguments differ from the spec's parameters");

        for param in &params {
            let name = param["name"].as_str().expect("name");
            let arg = sub.get_arguments().find(|a| a.get_id() == name).expect("argument");
            let required = param["required"].as_bool().unwrap_or(false);
            assert_eq!(arg.is_required_set(), required, "`{tool} {name}`: required differs");
            if let Some(long) = arg.get_long() {
                assert_eq!(long, name.replace('_', "-"), "`{tool} {name}`: flag name");
            } else {
                // Positional only for a required parameter: an optional one must be a flag.
                assert!(required, "`{tool} {name}` is optional, so it must be a --flag");
            }
            let is_list = param["schema"]["type"] == "array";
            let repeatable = matches!(arg.get_action(), ArgAction::Append)
                || arg.get_num_args().is_some_and(|n| n.max_values() > 1);
            assert_eq!(repeatable, is_list, "`{tool} {name}`: list parameters are repeatable");
            if param["schema"]["type"] == "boolean" {
                assert!(matches!(arg.get_action(), ArgAction::SetTrue), "`{tool} {name}` switch");
            }
        }
    }
}

#[test]
fn every_parameter_reaches_the_query_string_under_its_own_name() {
    let spec = spec();
    let command = Cli::command();
    for (tool, params) in tools(&spec) {
        let sub = subcommand(&command, &tool).expect("subcommand");
        let mut argv = vec!["cartiq".to_string(), sub.get_name().to_string()];
        let mut expected = Vec::new();
        for param in &params {
            let name = param["name"].as_str().expect("name");
            let schema = &param["schema"];
            let arg = sub.get_arguments().find(|a| a.get_id() == name).expect("argument");
            let flag = arg.get_long().map(|l| format!("--{l}"));
            let values: Vec<String> = match schema["type"].as_str() {
                Some("array") => vec![format!("{name}-a"), format!("{name}-b")],
                Some("integer") => vec![schema["minimum"].as_u64().unwrap_or(1).max(1).to_string()],
                Some("boolean") => vec!["true".into()],
                _ => vec![format!("{name}-value")],
            };
            match (&flag, schema["type"].as_str()) {
                (Some(flag), Some("boolean")) => argv.push(flag.clone()),
                (Some(flag), _) => {
                    for v in &values {
                        argv.push(flag.clone());
                        argv.push(v.clone());
                    }
                }
                (None, _) => argv.extend(values.iter().cloned()),
            }
            expected.extend(values.into_iter().map(|v| (name.to_string(), v)));
        }
        let cli = Cli::try_parse_from(&argv).unwrap_or_else(|e| panic!("{argv:?}: {e}"));
        assert_eq!(cli.tool.name(), tool, "{argv:?}");
        let mut query = cli.tool.query();
        query.sort();
        expected.sort();
        assert_eq!(query, expected, "`{tool}`: query string from {argv:?}");
    }
}

#[test]
fn an_option_left_unset_is_left_out_of_the_query() {
    let cli = Cli::try_parse_from(["cartiq", "search", "boots"]).expect("parse");
    assert_eq!(cli.tool.query(), vec![("q".to_string(), "boots".to_string())]);
    let cli = Cli::try_parse_from(["cartiq", "price_history", "sku-1"]).expect("alias");
    assert_eq!(cli.tool.name(), "price_history");
}

#[test]
fn the_error_code_table_matches_the_spec() {
    let spec = spec();
    let codes = spec["components"]["schemas"]["Error"]["properties"]["code"]["oneOf"]
        .as_array()
        .expect("error codes");
    let from_spec: BTreeSet<(String, u16, String)> = codes
        .iter()
        .map(|c| {
            (
                c["const"].as_str().expect("const").to_string(),
                c["x-status"].as_u64().expect("x-status") as u16,
                c["x-retry"].as_str().expect("x-retry").to_string(),
            )
        })
        .collect();
    let ours: BTreeSet<(String, u16, String)> =
        CODES.iter().map(|(c, s, r)| (c.to_string(), *s, r.as_str().to_string())).collect();
    assert_eq!(ours, from_spec);
}

#[test]
fn the_vendored_spec_names_only_the_production_server() {
    let spec = spec();
    let servers: Vec<&str> = spec["servers"]
        .as_array()
        .expect("servers")
        .iter()
        .filter_map(|s| s["url"].as_str())
        .collect();
    assert_eq!(servers, [cartiq_cli::cli::DEFAULT_API_URL]);
}
