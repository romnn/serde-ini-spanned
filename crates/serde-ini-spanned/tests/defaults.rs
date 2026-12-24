//! How sections inherit the options under `[DEFAULT]`.

use color_eyre::eyre;
use serde_ini_spanned::{DerefInner, Options, Spanned, Value, from_str};
use similar_asserts::assert_eq as sim_assert_eq;

const SOURCE: &str = indoc::indoc! {"
    retries = 3

    [server]
    port = 80
    timeout = 30

    [client]
    port = 81

    [DEFAULT]
    TIMEOUT = 5
"};

fn parse(source: &str) -> eyre::Result<Value> {
    Ok(from_str(source, Options::default(), 0, &mut vec![])?)
}

/// Every way to read an option of a section finds the default that the section does not set itself.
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

    let client = config
        .section("client")
        .ok_or_else(|| eyre::eyre!("no section"))?;
    let timeout = client
        .get_int("timeout")?
        .ok_or_else(|| eyre::eyre!("no option"))?;
    sim_assert_eq!(timeout.inner, 5);
    sim_assert_eq!(&SOURCE[timeout.span], "5");
    sim_assert_eq!(&SOURCE[client["timeout"].span.clone()], "5");
    let key_span = client
        .key_span("timeout")
        .ok_or_else(|| eyre::eyre!("no option"))?;
    sim_assert_eq!(&SOURCE[key_span.clone()], "TIMEOUT");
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
        [("port", "80"), ("timeout", "30"), ("retries", "3")]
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

/// The default that a later assignment replaces has the name and the value of the later one.
#[test]
fn duplicate_defaults_take_the_last_assignment() -> eyre::Result<()> {
    let source = indoc::indoc! {"
        timeout = 5
        [server]
        [DEFAULT]
        TIMEOUT = 9
    "};
    let config = parse(source)?;
    let server = config
        .section("server")
        .ok_or_else(|| eyre::eyre!("no section"))?;
    let (key, value) = server
        .get_key_value("timeout")
        .ok_or_else(|| eyre::eyre!("no option"))?;
    sim_assert_eq!(&source[key.span.clone()], "TIMEOUT");
    sim_assert_eq!(&source[value.span.clone()], "9");
    Ok(())
}

/// In strict mode, a duplicate is rejected together with the lines that continue its value.
#[test]
fn a_rejected_duplicate_leaves_the_first_value_alone() -> eyre::Result<()> {
    let source = indoc::indoc! {"
        banner = old
        [server]
        [DEFAULT]
        banner = new
          second line
    "};
    let options = Options {
        strict: true,
        ..Options::default()
    };
    let config = from_str(source, options, 0, &mut vec![])?;
    let banner = config
        .get("server", "banner")
        .ok_or_else(|| eyre::eyre!("no option"))?;
    sim_assert_eq!(banner.as_ref(), "old");
    sim_assert_eq!(&source[banner.span.clone()], "old");
    Ok(())
}

/// A section that is built in code has lowercase names too, so it overrides the defaults.
#[test]
fn a_replaced_section_overrides_defaults() -> eyre::Result<()> {
    let mut config = parse(SOURCE)?;
    let option = |text: &str| Spanned::dummy(text.to_string());
    config.replace_section(option("client"), [(option("Timeout"), option("60"))].into());
    sim_assert_eq!(config.get("client", "timeout").deref_inner(), Some("60"));
    Ok(())
}
