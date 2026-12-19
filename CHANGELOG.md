# Changelog

## Unreleased

- **Spans are byte ranges into the source for any UTF-8 input.** Multi-byte text before a section
  name, option name or value, multi-byte whitespace around them, CRLF line endings after a
  multi-line value and multi-byte delimiters or comment prefixes no longer shift a span, so
  `&source[span]` is the parsed text and diagnostics label it.
- **An assignment delimiter inside an inline comment no longer panics.** With `#` as an inline
  comment prefix, `name # note = 1` is a line without an assignment, reported as a syntax error.
- **Breaking: diagnostics are codespan-reporting 0.13 types.** `Error::to_diagnostics` and the
  diagnostics `from_str` and `from_reader` collect now come from codespan-reporting 0.13.
- **The crate lives in `crates/serde-ini-spanned`.** A `path` dependency on a checkout now points
  there instead of at the repository root.
- **indexmap's `serde` feature is no longer enabled.** A project that serializes an `IndexMap` it
  collected from parsed entries enables `serde` on its own indexmap dependency.
