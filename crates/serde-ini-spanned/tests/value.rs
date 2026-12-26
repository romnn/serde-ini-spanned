//! Names, lines and lookups of a parsed configuration.

use codespan_reporting::diagnostic::{Diagnostic, LabelStyle, Severity};
use color_eyre::eyre::{self, OptionExt as _};
use serde_ini_spanned::{Options, Section, Span, Spanned, Value, from_str};
use similar_asserts::assert_eq as sim_assert_eq;

fn parse(source: &str) -> eyre::Result<Value> {
    Ok(from_str(source, Options::default(), 0, &mut vec![])?)
}

/// Returns the source text of each label, the primary ones first.
fn label_text<'a>(source: &'a str, diagnostic: &Diagnostic<usize>) -> Vec<&'a str> {
    let mut labels: Vec<_> = diagnostic.labels.iter().collect();
    labels.sort_by_key(|label| label.style != LabelStyle::Primary);
    let text = labels.into_iter();
    text.map(|label| &source[label.range.clone()]).collect()
}

/// A byte order mark belongs to no line, and the spans after it count its bytes.
#[test]
fn byte_order_mark_is_skipped() -> eyre::Result<()> {
    let source = "\u{feff}[tool:lint]\nstrict = yes\n\n[docs]\ntheme = plain\n";
    let config = parse(source)?;
    sim_assert_eq!(
        config.section_names().collect::<Vec<_>>(),
        ["tool:lint", "docs"]
    );
    sim_assert_eq!(config.get("docs", "strict"), None);
    let strict = config.get("tool:lint", "strict").ok_or_eyre("no option")?;
    sim_assert_eq!(&source[strict.span.clone()], "yes");

    // Anywhere else it is text.
    let source = "[s]\nk = a\n\u{feff}l = b\n";
    let config = parse(source)?;
    sim_assert_eq!(config.options("s").collect::<Vec<_>>(), ["k", "\u{feff}l"]);
    sim_assert_eq!(parse("\u{feff}")?, Value::default());
    Ok(())
}

/// The options of a repeated section are merged, and the repetition is reported at both headers.
#[test]
fn repeated_section_is_reported() -> eyre::Result<()> {
    let source = indoc::indoc! {"
        [DEFAULT]
        region = north

        [staging]
        host = a.example.org

        [DEFAULT]
        retries = 3

        [staging]
        port = 8080
    "};
    for (strict, severity) in [(false, Severity::Warning), (true, Severity::Error)] {
        let options = Options {
            strict,
            ..Options::default()
        };
        let mut diagnostics = vec![];
        let config = from_str(source, options, 0, &mut diagnostics)?;
        let section = config.section("staging").ok_or_eyre("no section")?;
        sim_assert_eq!(
            section.keys().collect::<Vec<_>>(),
            ["host", "port", "region", "retries"]
        );

        let [diagnostic] = diagnostics.as_slice() else {
            eyre::bail!("expected one diagnostic: {diagnostics:?}");
        };
        sim_assert_eq!(diagnostic.severity, severity);
        sim_assert_eq!(diagnostic.message, "duplicate section `staging`");
        sim_assert_eq!(label_text(source, diagnostic), ["staging", "staging"]);
        let mut headers = diagnostic.labels.iter().map(|label| label.range.start);
        sim_assert_eq!(headers.next(), source.rfind("staging"));
        sim_assert_eq!(headers.next(), source.find("staging"));
    }
    Ok(())
}

/// Each line of a value has a span of its own, without its indentation, ending and comments.
#[test]
fn lines_of_a_value_have_spans() -> eyre::Result<()> {
    let source =
        "\n[lint]\npaths =\r\n    src\r\n    # generated\r\n\r\n\ttests\r\n\r\nstrict = yes\n";
    let config = parse(source)?;
    let line_text = |value: &Spanned<String>| -> Vec<&str> {
        let spans = config.line_spans(value).iter();
        spans.map(|span| &source[span.clone()]).collect()
    };

    let paths = config.get("lint", "paths").ok_or_eyre("no paths")?;
    sim_assert_eq!(line_text(paths), ["", "src", "", "tests"]);
    sim_assert_eq!(line_text(paths).join("\n"), paths.inner);
    let strict = config.get("lint", "strict").ok_or_eyre("no strict")?;
    sim_assert_eq!(line_text(strict), ["yes"]);

    // A value that does not come from the source has no lines.
    sim_assert_eq!(line_text(&Spanned::dummy("a\nb".to_string())), [""; 0]);
    Ok(())
}

/// The error of a typed getter names the option and labels its value.
#[test]
fn typed_getters_say_which_value_is_wrong() -> eyre::Result<()> {
    let source = "[server]\nPort = 80a\n";
    let config = parse(source)?;

    let Err(err) = config.get_int("server", "port") else {
        eyre::bail!("80a is no integer");
    };
    sim_assert_eq!(err.to_string(), "invalid value of option `port`");
    sim_assert_eq!(&source[err.span.clone()], "80a");
    let diagnostic = err.to_diagnostics(0);
    sim_assert_eq!(label_text(source, &diagnostic), ["80a"]);
    sim_assert_eq!(
        diagnostic
            .labels
            .first()
            .map(|label| label.message.as_str()),
        Some("invalid digit found in string")
    );

    let float = config.get_float("server", "port").map_err(|err| err.span);
    sim_assert_eq!(float.map(|_| ()), Err(err.span.clone()));
    let boolean = config.get_bool("server", "port").map_err(|err| err.span);
    sim_assert_eq!(boolean.map(|_| ()), Err(err.span));
    sim_assert_eq!(config.get_int("server", "missing")?, None);
    Ok(())
}

/// A lookup borrows the configuration alone, neither the option name nor a proxy.
#[test]
fn lookups_borrow_only_the_configuration() -> eyre::Result<()> {
    fn key_span<'a>(config: &'a Value, option: &str) -> Option<&'a Span> {
        config.section("server")?.key_span(option)
    }

    let source = "[server]\nport_1 = 80\n";
    let mut config = parse(source)?;
    let port = config.get("server", &format!("port_{}", 1));
    sim_assert_eq!(port.map(|port| port.inner.as_str()), Some("80"));
    let name = key_span(&config, &format!("PORT_{}", 1)).ok_or_eyre("no option")?;
    sim_assert_eq!(&source[name.clone()], "port_1");
    let server = config.section("server").ok_or_eyre("no section")?;
    let keys = { server }.keys_by_ref();
    sim_assert_eq!(keys.collect::<Vec<_>>(), ["port_1"]);

    let port = config.get_mut("server", &format!("port_{}", 1));
    port.ok_or_eyre("no option")?.inner = "81".to_string();
    sim_assert_eq!(
        config.get_int("server", "port_1")?,
        Some(Spanned::dummy(81))
    );
    Ok(())
}

/// The key of a section is its only name, whatever replaces its options.
#[test]
fn section_has_one_name() -> eyre::Result<()> {
    let source = "[server]\nport = 80\n[client]\nport = 81\n[server]\nhost = a\n";
    let mut config = parse(source)?;
    let first_header = Span { start: 1, end: 7 };
    let names = |config: &Value| -> Vec<(String, Span)> {
        let names = config.section_names();
        names
            .map(|name| (name.inner.clone(), name.span.clone()))
            .collect()
    };
    let server = config.section("server").ok_or_eyre("no server")?;
    sim_assert_eq!(server.span(), &first_header);

    // The options of another section do not bring its name along.
    let client = config.section("client").ok_or_eyre("no client")?;
    let client = client.section.clone();
    let mut server = config.section_mut("server").ok_or_eyre("no server")?;
    server.replace_with(client.clone());
    let server = config.section("server").ok_or_eyre("no server")?;
    sim_assert_eq!(server.name, "server");
    sim_assert_eq!(server.span(), &first_header);
    sim_assert_eq!(names(&config)[0], ("server".to_string(), first_header));

    // A section that is replaced under a name gets the span of that name and keeps its place.
    let name = Spanned::new(100..106, "server".to_string());
    sim_assert_eq!(config.replace_section(name, Section::default()), client);
    let server = config.section("server").ok_or_eyre("no server")?;
    sim_assert_eq!(
        server.span(),
        &Span {
            start: 100,
            end: 106
        }
    );
    sim_assert_eq!(names(&config)[0], ("server".to_string(), 100..106));
    Ok(())
}
