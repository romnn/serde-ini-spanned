# serde-ini-spanned

<p align="center">
  <a href="https://github.com/romnn/serde-ini-spanned/actions/workflows/test.yaml"
    ><img
      alt="test status"
      src="https://img.shields.io/github/actions/workflow/status/romnn/serde-ini-spanned/test.yaml?branch=main&label=test"
  /></a>
  <a href="https://deps.rs/repo/github/romnn/serde-ini-spanned"
    ><img alt="dependency status" src="https://deps.rs/repo/github/romnn/serde-ini-spanned/status.svg"
  /></a>
  <a href="https://docs.rs/serde-ini-spanned"
    ><img alt="docs.rs" src="https://img.shields.io/docsrs/serde-ini-spanned/latest?label=docs.rs"
  /></a>
  <a href="https://crates.io/crates/serde-ini-spanned"
    ><img alt="crates.io" src="https://img.shields.io/crates/v/serde-ini-spanned"
  /></a>
</p>

INI config file deserialization similar to Python's [configparser](https://docs.python.org/3/library/configparser.html) written in Rust.
Tracks detailed span information for precise error messages.

```bash
cargo add serde-ini-spanned
```

#### Usage

```rust
use serde_ini_spanned::{Options, from_str};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let ini = "[server]\nhost = example.org\nport = 8080\n";

    // Warnings, such as a duplicate option, collect here, labeled with the file id 0.
    let mut diagnostics = Vec::new();
    let config = from_str(ini, Options::default(), 0, &mut diagnostics)?;

    let port = config.get_int("server", "port")?.ok_or("no port")?;
    assert_eq!(port.inner, 8080);
    // Each value keeps the byte range it was parsed from; non-ASCII text before it
    // on its line still shifts the span (#3).
    assert_eq!(&ini[port.span], "8080");
    Ok(())
}
```
