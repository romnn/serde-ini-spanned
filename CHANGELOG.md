# Changelog

## Unreleased

- **Breaking: every section inherits the options under `[DEFAULT]`**, as in configparser. They are
  the `defaults()` of the configuration, together with options before the first section, and
  `DEFAULT` is no longer listed as a section. `get`, the typed getters and indexing now find an
  inherited option, while `get_mut` and `remove_option` still reach only what the section sets
  itself.
- **Breaking: a section lists an option it overrides once**, with its own value. `iter`, `keys` and
  `options` used to list the default as well. They return `impl Iterator` now, and the types `Keys`
  and `OwnedKeys` are gone.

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
