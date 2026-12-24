//! How sections inherit the options under `[DEFAULT]`.

use color_eyre::eyre;
use serde_ini_spanned::{DerefInner, Options, Spanned, Value, from_str};
use similar_asserts::assert_eq as sim_assert_eq;

const SOURCE: &str = indoc::indoc! {"
    retries = 3

    [server]
    port = 80
    timeout = 30

    [DEFAULT]
    timeout = 5

    [client]
    port = 81
"};

fn parse(source: &str) -> eyre::Result<Value> {
    Ok(from_str(source, Options::default(), 0, &mut vec![])?)
}

/// A section reads the defaults it does not set itself, wherever `[DEFAULT]` is in the file.
#[test]
fn sections_inherit_defaults() -> eyre::Result<()> {
    let config = parse(SOURCE)?;
    sim_assert_eq!(
        config.section_names().collect::<Vec<_>>(),
        ["server", "client"]
    );
    sim_assert_eq!(config.get("server", "timeout").deref_inner(), Some("30"));
    sim_assert_eq!(config.get("client", "Timeout").deref_inner(), Some("5"));
    sim_assert_eq!(config.get("client", "retries").deref_inner(), Some("3"));
    sim_assert_eq!(config.get("missing", "timeout"), None);

    // The typed getters, indexing and spans read the same option.
    let client = config
        .section("client")
        .ok_or_else(|| eyre::eyre!("no section"))?;
    sim_assert_eq!(client.get_int("timeout")?.map(Spanned::into_inner), Some(5));
    sim_assert_eq!(client["timeout"].as_ref(), "5");
    sim_assert_eq!(&SOURCE[client["timeout"].span.clone()], "5");
    let key_span = client
        .key_span("timeout")
        .ok_or_else(|| eyre::eyre!("no option"))?;
    sim_assert_eq!(&SOURCE[key_span.clone()], "timeout");
    Ok(())
}

/// An option that a section sets itself is listed once, with the value of the section.
#[test]
fn listed_options_are_the_ones_a_lookup_finds() -> eyre::Result<()> {
    let config = parse(SOURCE)?;
    let server = config
        .section("server")
        .ok_or_else(|| eyre::eyre!("no section"))?;
    sim_assert_eq!(
        server
            .iter()
            .map(|(key, value)| (key.as_ref().as_str(), value.as_ref().as_str()))
            .collect::<Vec<_>>(),
        [("retries", "3"), ("port", "80"), ("timeout", "30")]
    );
    sim_assert_eq!(
        config.options("server").collect::<Vec<_>>(),
        ["port", "timeout", "retries"]
    );
    Ok(())
}

/// A change to a section leaves the defaults and the other sections alone.
#[test]
fn changing_a_section_keeps_the_defaults() -> eyre::Result<()> {
    let mut config = parse(SOURCE)?;
    sim_assert_eq!(config.get_mut("client", "timeout"), None);
    sim_assert_eq!(config.remove_option("client", "timeout"), None);
    sim_assert_eq!(config.get("client", "timeout").deref_inner(), Some("5"));

    // Without its own value, the section inherits the default.
    sim_assert_eq!(
        config.remove_option("server", "timeout").as_deref(),
        Some("30")
    );
    sim_assert_eq!(config.get("server", "timeout").deref_inner(), Some("5"));
    Ok(())
}
