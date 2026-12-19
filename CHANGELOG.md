# Changelog

## Unreleased

- **Breaking: diagnostics are codespan-reporting 0.13 types.** `Error::to_diagnostics` and the
  diagnostics `from_str` and `from_reader` collect now come from codespan-reporting 0.13.
- **The crate lives in `crates/serde-ini-spanned`.** A `path` dependency on a checkout now points
  there instead of at the repository root.
- **indexmap's `serde` feature is no longer enabled.** A project that serializes an `IndexMap` it
  collected from parsed entries enables `serde` on its own indexmap dependency.
