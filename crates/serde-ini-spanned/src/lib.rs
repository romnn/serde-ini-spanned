#![doc = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/", env!("CARGO_PKG_README")))]
#![forbid(unsafe_code)]

pub mod diagnostics;
pub mod lines;
pub mod parse;
pub mod spanned;
pub mod value;

pub use parse::{Config as ParseConfig, Error};
pub use spanned::{DerefInner, Span, Spanned};
pub use value::{
    InvalidValueError, Options, Section, SectionProxy, SectionProxyMut, Value, from_reader,
    from_str,
};

#[cfg(test)]
mod tests {
    use crate::{
        SectionProxy, Spanned,
        value::{Options, Value},
    };
    use codespan_reporting::{diagnostic::Diagnostic, files, term};

    static INIT: std::sync::Once = std::sync::Once::new();

    /// Initialize test
    ///
    /// This ensures `color_eyre` is setup once.
    pub fn init() {
        INIT.call_once(|| {
            color_eyre::install().ok();
        });
    }

    // this makes writing tests quick and concise but is confusing if included in the library
    impl From<&str> for Spanned<String> {
        fn from(value: &str) -> Self {
            Spanned::dummy(value.to_string())
        }
    }

    pub(crate) trait SectionProxyExt<'a> {
        fn items_vec(self) -> Vec<(&'a str, &'a str)>;
        fn keys_vec(self) -> Vec<&'a str>;
    }

    impl<'a> SectionProxyExt<'a> for SectionProxy<'a> {
        fn items_vec(self) -> Vec<(&'a str, &'a str)> {
            self.iter()
                .map(|(k, v)| (k.as_ref().as_str(), v.as_ref().as_str()))
                .collect::<Vec<_>>()
        }

        fn keys_vec(self) -> Vec<&'a str> {
            self.keys()
                .map(|k| k.as_ref().as_str())
                .collect::<Vec<&'a str>>()
        }
    }

    // this makes writing tests quick and concise but may be confusing if it was included in the library
    impl From<String> for Spanned<String> {
        fn from(value: String) -> Self {
            Spanned::dummy(value)
        }
    }

    /// Parse an INI string and print its diagnostics to stderr.
    pub(crate) fn parse(
        config: &str,
        options: Options,
    ) -> (Result<Value, super::Error>, usize, Vec<Diagnostic<usize>>) {
        let mut files = files::SimpleFiles::new();
        let file_id = files.add("config.ini".to_string(), config.to_string());
        let mut diagnostics = vec![];
        let config = crate::from_str(config, options, file_id, &mut diagnostics);
        if let Err(ref err) = config {
            diagnostics.extend(err.to_diagnostics(file_id));
        }
        // The test harness captures only what goes through `eprintln!`, not termcolor's own stderr
        // stream (https://github.com/BurntSushi/termcolor/issues/51), so render into a buffer.
        let mut buffer = term::termcolor::Buffer::ansi();
        for diagnostic in &diagnostics {
            term::emit_to_write_style(&mut buffer, &term::Config::default(), &files, diagnostic)
                .expect("emit diagnostic");
        }
        eprintln!("{}", String::from_utf8_lossy(buffer.as_slice()));
        (config, file_id, diagnostics)
    }
}
