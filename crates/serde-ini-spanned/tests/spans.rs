//! Spans are byte ranges into the source, whatever text comes before them.

use codespan_reporting::{
    diagnostic::{Diagnostic, Label},
    files::SimpleFiles,
    term,
};
use color_eyre::eyre;
use serde_ini_spanned::{Error, Options, ParseConfig, Span, Value, from_str};
use similar_asserts::assert_eq as sim_assert_eq;

fn parse(source: &str, options: Options) -> Result<Value, Error> {
    from_str(source, options, 0, &mut vec![])
}

/// Returns the source text of the name, key and value of `option` in `section`.
fn option_text<'a>(
    source: &'a str,
    config: &Value,
    section: &str,
    option: &str,
) -> eyre::Result<(&'a str, &'a str, &'a str)> {
    let proxy = config
        .section(section)
        .ok_or_else(|| eyre::eyre!("no section `{section}`"))?;
    let key = proxy
        .key_span(option)
        .ok_or_else(|| eyre::eyre!("no option `{option}`"))?;
    let value = config
        .get(section, option)
        .ok_or_else(|| eyre::eyre!("no option `{option}`"))?;
    Ok((
        &source[proxy.span().clone()],
        &source[key.clone()],
        &source[value.span.clone()],
    ))
}

#[test]
fn non_ascii_before_a_value() -> eyre::Result<()> {
    let source = indoc::indoc! {"
        [section]
        clé = 8080
    "};
    let config = parse(source, Options::default())?;

    let port = config
        .get_int("section", "clé")?
        .ok_or_else(|| eyre::eyre!("no port"))?;
    sim_assert_eq!(port.inner, 8080);
    sim_assert_eq!(&source[port.span], "8080");
    sim_assert_eq!(
        option_text(source, &config, "section", "clé")?,
        ("section", "clé", "8080")
    );
    Ok(())
}

#[test]
fn non_ascii_in_section_names_keys_and_values() -> eyre::Result<()> {
    let source = indoc::indoc! {"
        [sécurité 🔒]
        naïve clé = café ☕
        日本語 = 値
        [ünïcødé]
        ключ: значение
    "};
    let config = parse(source, Options::default())?;

    sim_assert_eq!(
        option_text(source, &config, "sécurité 🔒", "naïve clé")?,
        ("sécurité 🔒", "naïve clé", "café ☕")
    );
    sim_assert_eq!(
        option_text(source, &config, "sécurité 🔒", "日本語")?,
        ("sécurité 🔒", "日本語", "値")
    );
    sim_assert_eq!(
        option_text(source, &config, "ünïcødé", "ключ")?,
        ("ünïcødé", "ключ", "значение")
    );
    Ok(())
}

#[test]
fn non_ascii_whitespace_around_keys_and_values() -> eyre::Result<()> {
    // U+3000 IDEOGRAPHIC SPACE and U+00A0 NO-BREAK SPACE are whitespace of several bytes.
    let source = indoc::indoc! {"
        [s]
        clé\u{3000}=\u{a0}valeur\u{3000}
    "};
    let config = parse(source, Options::default())?;

    sim_assert_eq!(
        option_text(source, &config, "s", "clé")?,
        ("s", "clé", "valeur")
    );
    Ok(())
}

#[test]
fn non_ascii_multiline_values() -> eyre::Result<()> {
    let source = indoc::indoc! {"
        [é]
        clé = première
          deuxième ligne

          troisième ✓

        suivante = ü
    "};
    let config = parse(source, Options::default())?;

    let value = config
        .get("é", "clé")
        .ok_or_else(|| eyre::eyre!("no value"))?;
    sim_assert_eq!(
        value.inner,
        indoc::indoc! {"
            première
            deuxième ligne

            troisième ✓"}
    );
    // The span runs from the first to the last non-blank line of the value, indentation included.
    sim_assert_eq!(
        &source[value.span.clone()],
        indoc::indoc! {"
            première
              deuxième ligne

              troisième ✓"}
    );
    sim_assert_eq!(
        option_text(source, &config, "é", "suivante")?,
        ("é", "suivante", "ü")
    );
    Ok(())
}

#[test]
fn crlf_line_endings() -> eyre::Result<()> {
    let source = indoc::indoc! {"
        [sé]\r
        clé = première\r
          deuxième\r
        \r
        \r
        autre = ü\r
    "};
    let config = parse(source, Options::default())?;

    let value = config
        .get("sé", "clé")
        .ok_or_else(|| eyre::eyre!("no value"))?;
    sim_assert_eq!(
        value.inner,
        indoc::indoc! {"
            première
            deuxième"}
    );
    sim_assert_eq!(
        &source[value.span.clone()],
        indoc::indoc! {"
            première\r
              deuxième"}
    );
    sim_assert_eq!(
        option_text(source, &config, "sé", "autre")?,
        ("sé", "autre", "ü")
    );
    Ok(())
}

#[test]
fn multi_byte_assignment_delimiters() -> eyre::Result<()> {
    let source = indoc::indoc! {"
        [s]
        clé → valeur
    "};
    let options = Options {
        parser_config: ParseConfig::default().with_assignment_delimiters(["→"]),
        ..Options::default()
    };
    let config = parse(source, options)?;

    sim_assert_eq!(
        option_text(source, &config, "s", "clé")?,
        ("s", "clé", "valeur")
    );
    Ok(())
}

#[test]
fn inline_comment_prefixes_start_a_comment_only_after_whitespace() -> eyre::Result<()> {
    // A prefix inside the delimiter is text, so the delimiter stays whole and the value is empty.
    let source = indoc::indoc! {"
        [s]
        clé ://
    "};
    let options = Options {
        parser_config: ParseConfig::default()
            .with_assignment_delimiters(["://"])
            .with_inline_comment_prefixes(["//"]),
        ..Options::default()
    };
    let config = parse(source, options)?;
    let value = config
        .get("s", "clé")
        .ok_or_else(|| eyre::eyre!("no value"))?;
    sim_assert_eq!(value.inner, "");
    sim_assert_eq!(value.span, source.len() - 1..source.len() - 1);

    // A prefix inside the value is text, and the one after whitespace starts the comment.
    let source = indoc::indoc! {"
        [s]
        lien = http://site.fr // remarque
    "};
    let options = Options {
        parser_config: ParseConfig::default().with_inline_comment_prefixes(["//"]),
        ..Options::default()
    };
    let config = parse(source, options)?;
    sim_assert_eq!(
        option_text(source, &config, "s", "lien")?,
        ("s", "lien", "http://site.fr")
    );
    Ok(())
}

#[test]
fn an_empty_inline_comment_prefix_does_not_split_a_character() -> eyre::Result<()> {
    // An empty prefix matches at every byte, including inside `é`, but a comment can only start
    // at the start of the line or after whitespace. Every line is a comment here, as in
    // configparser.
    let source = indoc::indoc! {"
        [s]
        é = 1"};
    let options = Options {
        parser_config: ParseConfig::default().with_inline_comment_prefixes([""]),
        ..Options::default()
    };
    let config = parse(source, options)?;
    sim_assert_eq!(config.section_names().count(), 0);
    Ok(())
}

#[test]
fn indentation_counts_characters() -> eyre::Result<()> {
    // The second line is indented by one character of three bytes, less than the first line's
    // two spaces, so it starts an option of its own rather than continuing the first.
    let source = indoc::indoc! {"
        [s]
          a = 1
        \u{3000}b = 2
    "};
    let config = parse(source, Options::default())?;

    sim_assert_eq!(option_text(source, &config, "s", "a")?, ("s", "a", "1"));
    sim_assert_eq!(option_text(source, &config, "s", "b")?, ("s", "b", "2"));
    Ok(())
}

#[test]
fn empty_value_at_the_end_without_a_newline() -> eyre::Result<()> {
    let source = indoc::indoc! {"
        [s]
        clé ="};
    let config = parse(source, Options::default())?;

    let value = config
        .get("s", "clé")
        .ok_or_else(|| eyre::eyre!("no value"))?;
    sim_assert_eq!(value.inner, "");
    sim_assert_eq!(value.span, source.len()..source.len());
    Ok(())
}

/// Returns the source text of every label of the diagnostics of `err`.
fn error_label_text(source: &str, err: &Error) -> Vec<String> {
    err.to_diagnostics(0)
        .iter()
        .flat_map(|diagnostic| &diagnostic.labels)
        .map(|label| source[label.range.clone()].to_string())
        .collect()
}

#[test]
fn syntax_error_spans() {
    let cases: [(&str, ParseConfig, &[&str]); 4] = [
        ("[été\n", ParseConfig::default(), &["[été"]),
        (
            indoc::indoc! {"
                [été]
                [sé]ction]
            "},
            ParseConfig::default().brackets_in_section_names(false),
            &["sé]ction"],
        ),
        (
            indoc::indoc! {"
                [été]
                clé sans valeur
            "},
            ParseConfig::default(),
            &["clé sans valeur"],
        ),
        (
            indoc::indoc! {"
                [été]
                clé # note = 1
            "},
            ParseConfig::default().with_inline_comment_prefixes(["#"]),
            &["clé"],
        ),
    ];
    for (source, parser_config, expected) in cases {
        let options = Options {
            parser_config,
            ..Options::default()
        };
        let err = parse(source, options).expect_err(source);
        sim_assert_eq!(error_label_text(source, &err), expected, "{source:?}");
    }
}

#[test]
fn empty_option_name_points_after_the_indentation() -> eyre::Result<()> {
    let source = indoc::indoc! {"
        [été]
        \u{a0}= valeur
    "};
    let err = parse(source, Options::default()).expect_err(source);
    let ranges: Vec<Span> = err
        .to_diagnostics(0)
        .iter()
        .flat_map(|diagnostic| &diagnostic.labels)
        .map(|label| label.range.clone())
        .collect();
    // The missing name is the empty range between the no-break space and the delimiter.
    let delimiter = source
        .find('=')
        .ok_or_else(|| eyre::eyre!("no delimiter"))?;
    sim_assert_eq!(ranges, vec![delimiter..delimiter]);
    Ok(())
}

/// Renders `diagnostic` as the terminal shows it, with `source` as its file 0.
fn render(source: &str, diagnostic: &Diagnostic<usize>) -> eyre::Result<String> {
    let mut files = SimpleFiles::new();
    // The first file `SimpleFiles` holds has id 0, the id the diagnostics refer to.
    files.add("config.ini", source);
    let mut buffer = term::termcolor::Buffer::no_color();
    term::emit_to_write_style(&mut buffer, &term::Config::default(), &files, diagnostic)?;
    Ok(String::from_utf8(buffer.into_inner())?)
}

#[test]
fn diagnostics_label_the_value() -> eyre::Result<()> {
    let source = indoc::indoc! {"
        [sécurité]
        clé = huit
    "};
    let config = parse(source, Options::default())?;
    let value = config
        .get("sécurité", "clé")
        .ok_or_else(|| eyre::eyre!("no value"))?;

    let diagnostic = Diagnostic::error()
        .with_message("invalid port")
        .with_labels(vec![
            Label::primary(0, value.span.clone()).with_message("not a number"),
        ]);
    sim_assert_eq!(
        render(source, &diagnostic)?,
        indoc::indoc! {"
            error: invalid port
              ┌─ config.ini:2:7
              │
            2 │ clé = huit
              │       ^^^^ not a number

        "}
    );
    Ok(())
}

#[test]
fn duplicate_option_diagnostics_label_both_keys() -> eyre::Result<()> {
    let source = indoc::indoc! {"
        [sécurité]
          clé = 1
          clé = 2
    "};
    let mut diagnostics = vec![];
    from_str(source, Options::default(), 0, &mut diagnostics)?;

    let [diagnostic] = diagnostics.as_slice() else {
        eyre::bail!("expected one diagnostic, got {diagnostics:?}");
    };
    sim_assert_eq!(
        render(source, diagnostic)?,
        indoc::indoc! {"
            warning: duplicate option `clé`
              ┌─ config.ini:3:3
              │
            2 │   clé = 1
              │   --- previous use of option `clé`
            3 │   clé = 2
              │   ^^^ another use of option `clé`

        "}
    );
    Ok(())
}

/// A line can end in `\r` alone, as in files of old Mac programs, also next to other endings.
#[test]
fn carriage_return_ends_a_line() -> eyre::Result<()> {
    let source = indoc::indoc! {"
        [sé]\r# note\rclé = un\r  deux\r\r
        autre = ü
    "};
    let config = parse(source, Options::default())?;
    sim_assert_eq!(
        option_text(source, &config, "sé", "clé")?,
        ("sé", "clé", "un\r  deux")
    );
    sim_assert_eq!(
        option_text(source, &config, "sé", "autre")?,
        ("sé", "autre", "ü")
    );
    Ok(())
}
