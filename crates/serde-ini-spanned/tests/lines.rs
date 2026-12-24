//! What a line means is decided in the order of Python's configparser.

use color_eyre::eyre;
use serde_ini_spanned::{Options, ParseConfig, from_str};
use similar_asserts::assert_eq as sim_assert_eq;

/// Returns the lines in the value of the option `k` in the section `s`.
fn value(source: &str, parser_config: ParseConfig) -> eyre::Result<Vec<String>> {
    value_of("k", source, parser_config)
}

/// Returns the lines in the value of `option` in the section `s`.
fn value_of(option: &str, source: &str, parser_config: ParseConfig) -> eyre::Result<Vec<String>> {
    let options = Options {
        parser_config,
        ..Options::default()
    };
    let config = from_str(source, options, 0, &mut vec![])?;
    let value = config
        .get("s", option)
        .ok_or_else(|| eyre::eyre!("no option `{option}`"))?;
    Ok(value.inner.split('\n').map(str::to_string).collect())
}

/// A line of whitespace in a value is one blank line, however far it is indented.
#[test]
fn whitespace_line_in_a_value_is_one_blank_line() -> eyre::Result<()> {
    let source = indoc::formatdoc! {"
        [s]
        k = one
        {whitespace}
          two
        ", whitespace = "    "};
    sim_assert_eq!(value(&source, ParseConfig::default())?, ["one", "", "two"]);
    Ok(())
}

/// A line that holds only a comment adds nothing to the value around it.
#[test]
fn comment_line_in_a_value_adds_nothing() -> eyre::Result<()> {
    let source = indoc::indoc! {"
        [s]
        k = one
          # indented
        # flush left
          two
    "};
    sim_assert_eq!(value(source, ParseConfig::default())?, ["one", "two"]);

    let inline_only = ParseConfig::default()
        .with_comment_prefixes([])
        .with_inline_comment_prefixes(["#"]);
    sim_assert_eq!(value(source, inline_only)?, ["one", "two"]);
    Ok(())
}

/// An indented line continues a value, also when it looks like a section header.
#[test]
fn bracketed_line_in_a_value_is_no_section() -> eyre::Result<()> {
    let source = indoc::indoc! {"
        [s]
        k = release

          [skip ci]
        [t]
    "};
    sim_assert_eq!(
        value(source, ParseConfig::default())?,
        ["release", "", "[skip ci]"]
    );
    Ok(())
}

/// Without empty lines in values, a line without text ends the value, and an option can follow at
/// any indentation.
#[test]
fn line_without_text_ends_a_value_when_configured() -> eyre::Result<()> {
    let config = ParseConfig::default().empty_lines_in_values(false);
    for separator in ["", "# note"] {
        let source = indoc::formatdoc! {"
            [s]
            k = one
            {separator}
              l = two
        "};
        sim_assert_eq!(value(&source, config.clone())?, ["one"]);
        sim_assert_eq!(value_of("l", &source, config.clone())?, ["two"]);
    }
    Ok(())
}

/// Text after the closing bracket of a section header is ignored.
#[test]
fn text_after_a_section_header_is_ignored() -> eyre::Result<()> {
    let source = indoc::indoc! {"
        [s] ; production
        k = v
    "};
    sim_assert_eq!(value(source, ParseConfig::default())?, ["v"]);
    Ok(())
}

/// The configured order decides between delimiters that match at the same place.
#[test]
fn first_configured_delimiter_wins() -> eyre::Result<()> {
    let source = indoc::indoc! {"
        [s]
        k => v
    "};
    let arrow_first = ParseConfig::default().with_assignment_delimiters(["=>", "="]);
    sim_assert_eq!(value(source, arrow_first)?, ["v"]);
    let equals_first = ParseConfig::default().with_assignment_delimiters(["=", "=>"]);
    sim_assert_eq!(value(source, equals_first)?, ["> v"]);
    Ok(())
}
