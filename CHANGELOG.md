# Changelog

## Unreleased

- **Breaking: the errors of `get_int`, `get_float` and `get_bool` say which value is wrong.** They are
  an `InvalidValueError` with the name of the option, the span of its value and the former error as
  `source`, and `to_diagnostics` labels the value.
- **Breaking: a section has its name only as its key in `Value`.** `Section::name`, `with_name` and
  `span` are gone, and `SectionProxy` has the `name`. `pop` returns the name with the section, and
  `replace_with` keeps the name. The span of a section that appears twice is its first header.
- **Breaking: no lookup borrows the option name,** so `config.get("server", &format!("port_{i}"))`
  compiles. What a `SectionProxy` returns lives as long as the configuration, and `get_owned` is gone,
  since `get` does the same.
- **`Value::line_spans` returns the span of each line of a value,** so a diagnostic can label one item
  of a list over several lines.
- **A section that appears twice is reported,** like an option that does: as a warning, or an error in
  strict mode. Its options are still merged.
- **A byte order mark at the start of the input is skipped.** It used to hide the first section header.
- **The crate builds as a Rust library only,** without a shared library that nothing could use.

## v0.2.0

- **Breaking: every section inherits the options under `[DEFAULT]`**, as in configparser. `get`, the
  typed getters and indexing find an inherited option, while `get_mut` and `remove_option` reach only
  what the section sets itself. `DEFAULT` is no section anymore: read and change its options with
  `defaults()` and `defaults_mut()`, since `get("DEFAULT", ..)` finds nothing.
- **Breaking: `iter`, `keys` and `options` list an option once**, also when the section overrides a
  default, and all list the options of the section first. They return `impl Iterator`, and the types
  `Keys` and `OwnedKeys` are gone.
- **Breaking: every option name in a `Section` is lowercase**, also in one built from a list, so
  `lowercase_keys` is gone. `SectionProxyMut::section_mut` returns the `Section` instead of its map,
  which let other names in.
- **The name of a duplicate option has the span of the assignment that its value is from.** It used to
  have the span of the first one.
- **In strict mode, the lines that continue a rejected duplicate are dropped with it.** They used to be
  added to the first value, whose span then ran over everything in between.

## v0.1.0

- **Spans are byte ranges into the source for any UTF-8 input.** Multi-byte text before a section
  name, option name or value, multi-byte whitespace around them, CRLF line endings after a
  multi-line value and multi-byte delimiters or comment prefixes no longer shift a span, so
  diagnostics label the right text. A span is the contiguous source range a name or value was read
  from: for a single-line value `&source[span]` is its text, and a multi-line value's span runs from
  its first to its last non-blank line, keeping the line endings and continuation indentation that
  its text drops.
- **An inline comment prefix starts a comment only at the start of a line or after whitespace**, as
  in configparser. With `#` as an inline comment prefix, `a = 3#4` keeps `3#4` as its value and a
  prefix inside a delimiter or a URL stays text. `name # note = 1` is a line without an assignment,
  reported as a syntax error instead of a panic.
- **A line is classified in the order of configparser.** Inside a multi-line value, an indented
  `[skip ci]` is text instead of a section header, a whitespace-only line is one blank line instead
  of two, and a line that holds only an inline comment adds nothing.
- **Text after a section header is ignored**, as in configparser: `[server] ; production` is the
  section `server` instead of a syntax error. `[]` has no name, so it is no section header anymore.
- **The configured order decides between delimiters that start at the same place.** With
  `["=>", "="]`, `key => value` reads as `value` instead of `> value`.
- **A carriage return alone ends a line**, as in a file that Python opens as text.
- **Parsing prints nothing.** Debug lines such as `=> section: name` used to go to stdout.
- **Breaking: diagnostics are codespan-reporting 0.13 types.** `Error::to_diagnostics` and the
  diagnostics `from_str` and `from_reader` collect now come from codespan-reporting 0.13.
- **The crate lives in `crates/serde-ini-spanned`.** A `path` dependency on a checkout now points
  there instead of at the repository root.
- **indexmap's `serde` feature is no longer enabled.** A project that serializes an `IndexMap` it
  collected from parsed entries enables `serde` on its own indexmap dependency.
