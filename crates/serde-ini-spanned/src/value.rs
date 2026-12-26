//! The parsed configuration, its sections, and the functions that parse it.

use crate::diagnostics::DiagnosticExt;
use crate::spanned::{Span, Spanned};
use crate::{
    Error, ParseConfig,
    parse::{Item, Parse, ParseState, Parser},
};
use codespan_reporting::diagnostic::{Diagnostic, Label};
use indexmap::{Equivalent, IndexMap, map::MutableKeys as _};
use std::hash::Hash;

/// A value that is not one of the boolean words [`convert_to_boolean`] accepts.
#[derive(thiserror::Error, Debug)]
#[error("invalid boolean: {0:?}")]
pub struct InvalidBooleanError(
    /// The rejected value, lowercased.
    pub String,
);

/// Return a boolean value translating from other types if necessary.
///
/// Adopted from <https://github.com/python/cpython/blob/main/Lib/configparser.py#L634>
///
/// # Errors
/// When the given value is not a valid boolean.
pub fn convert_to_boolean(value: &str) -> Result<bool, InvalidBooleanError> {
    let value = value.to_ascii_lowercase();
    match value.as_str() {
        "1" | "yes" | "true" | "on" => Ok(true),
        "0" | "no" | "false" | "off" => Ok(false),
        _ => Err(InvalidBooleanError(value)),
    }
}

/// The value of an option that is not of the type a getter was asked for.
#[derive(thiserror::Error, Debug, Clone, PartialEq, Eq)]
#[error("invalid value of option `{option}`")]
pub struct InvalidValueError<E> {
    /// The name of the option.
    pub option: String,
    /// The span of the value.
    pub span: Span,
    /// Why the value does not convert.
    pub source: E,
}

impl<E: std::fmt::Display> InvalidValueError<E> {
    /// Converts the error into a diagnostic that labels the value in the file `file_id`.
    pub fn to_diagnostics<F>(&self, file_id: F) -> Diagnostic<F> {
        Diagnostic::error()
            .with_message(format!("invalid value of option `{}`", self.option))
            .with_labels(vec![
                Label::primary(file_id, self.span.clone()).with_message(self.source.to_string()),
            ])
    }
}

/// Converts the value of an option, if there is one, with `convert`.
fn convert_option<T, E>(
    option: Option<(&Spanned<String>, &Spanned<String>)>,
    convert: impl FnOnce(&str) -> Result<T, E>,
) -> Result<Option<Spanned<T>>, InvalidValueError<E>> {
    let Some((name, value)) = option else {
        return Ok(None);
    };
    match convert(value) {
        Ok(converted) => Ok(Some(Spanned::new(value.span.clone(), converted))),
        Err(source) => Err(InvalidValueError {
            option: name.inner.clone(),
            span: value.span.clone(),
            source,
        }),
    }
}

/// Resets every span to empty, so debug output carries no source positions.
pub trait ClearSpans {
    /// Resets every span in place.
    fn clear_spans(&mut self);

    /// Returns the value with every span reset.
    #[must_use]
    fn cleared_spans(mut self) -> Self
    where
        Self: Sized,
    {
        self.clear_spans();
        self
    }
}

/// The options of a section in insertion order, keyed by lowercase option name.
pub type RawSection = IndexMap<Spanned<String>, Spanned<String>>;

/// The options of a section, whose name is its key in [`Value`].
///
/// Option names are lowercased when set and when looked up, as in configparser.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Section {
    inner: RawSection,
}

/// Inserts `value` under `key` and returns the value it replaces.
///
/// The entry keeps its place in the order and gets `key` with its span, where [`IndexMap::insert`]
/// alone would keep the old key.
fn insert_spanned<V>(
    map: &mut IndexMap<Spanned<String>, V>,
    key: Spanned<String>,
    value: V,
) -> Option<V> {
    if let Some((_, stored_key, stored_value)) = map.get_full_mut2(&key) {
        *stored_key = key;
        return Some(std::mem::replace(stored_value, value));
    }
    map.insert(key, value)
}

impl ClearSpans for Section {
    fn clear_spans(&mut self) {
        self.inner = self
            .inner
            .drain(..)
            .map(|(k, v)| {
                (
                    Spanned::dummy(k.into_inner()),
                    Spanned::dummy(v.into_inner()),
                )
            })
            .collect();
    }
}

struct DisplayRepr<T>(T);

impl<T> std::fmt::Debug for DisplayRepr<T>
where
    T: std::fmt::Display,
{
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        std::fmt::Display::fmt(&self.0, f)
    }
}

impl<T> std::fmt::Display for DisplayRepr<T>
where
    T: std::fmt::Display,
{
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        std::fmt::Display::fmt(&self.0, f)
    }
}

impl std::fmt::Display for Section {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_map()
            .entries(self.inner.iter().map(|(k, v)| (k.as_ref(), v.as_ref())))
            .finish()
    }
}

impl Section {
    /// Returns whether the section has no options.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.inner.is_empty()
    }

    /// Removes the options in `range` of the insertion order and iterates over them.
    pub fn drain<R>(
        &mut self,
        range: R,
    ) -> indexmap::map::Drain<'_, Spanned<String>, Spanned<String>>
    where
        R: std::ops::RangeBounds<usize>,
    {
        self.inner.drain(range)
    }

    /// Iterates over the options in insertion order.
    #[must_use]
    pub fn iter(
        &self,
    ) -> indexmap::map::Iter<'_, Spanned<std::string::String>, Spanned<std::string::String>> {
        self.inner.iter()
    }

    /// Iterates over the option names in insertion order, like [`Self::keys`].
    #[must_use]
    pub fn options(&self) -> indexmap::map::Keys<'_, Spanned<String>, Spanned<String>> {
        self.keys()
    }

    /// Iterates over the option names in insertion order.
    #[must_use]
    pub fn keys(&self) -> indexmap::map::Keys<'_, Spanned<String>, Spanned<String>> {
        self.inner.keys()
    }

    /// Sets option `key`, lowercasing its name, and returns the value it replaces.
    ///
    /// The option keeps its place in the order, and its name gets the span of `key`.
    pub fn set(
        &mut self,
        mut key: Spanned<String>,
        value: Spanned<String>,
    ) -> Option<Spanned<String>> {
        key.inner = key.inner.to_lowercase();
        insert_spanned(&mut self.inner, key, value)
    }

    /// Returns the value of option `key` for modification, matched case-insensitively.
    pub fn get_mut<Q>(&mut self, key: &Q) -> Option<&mut Spanned<String>>
    where
        Q: ?Sized + Hash + Equivalent<Spanned<String>> + Lowercase,
    {
        let key = key.lowercase();
        self.inner.get_mut(&key)
    }

    /// Returns the stored name and the value of option `key`, matched case-insensitively.
    pub fn get_key_value<Q>(&self, key: &Q) -> Option<(&Spanned<String>, &Spanned<String>)>
    where
        Q: ?Sized + Hash + Equivalent<Spanned<String>> + Lowercase,
    {
        let key = key.lowercase();
        self.inner.get_key_value(&key)
    }

    /// Returns the value of option `key`, matched case-insensitively.
    pub fn get<Q>(&self, key: &Q) -> Option<&Spanned<String>>
    where
        Q: ?Sized + Hash + Equivalent<Spanned<String>> + Lowercase,
    {
        let key = key.lowercase();
        self.inner.get(&key)
    }

    /// Returns whether option `key` is set, matched case-insensitively.
    pub fn has_option<Q>(&self, key: &Q) -> bool
    where
        Q: ?Sized + Hash + Equivalent<Spanned<String>> + Lowercase,
    {
        let key = key.lowercase();
        self.inner.contains_key(&key)
    }

    /// Removes option `key`, matched case-insensitively, and returns its value.
    ///
    /// The remaining options keep their order.
    pub fn remove_option<Q>(&mut self, key: &Q) -> Option<Spanned<String>>
    where
        Q: ?Sized + Hash + Equivalent<Spanned<String>> + Lowercase,
    {
        let key = key.lowercase();
        self.inner.shift_remove(&key)
    }

    /// Get integer value.
    ///
    /// # Errors
    /// Errors if the value is not a valid integer.
    pub fn get_int(
        &self,
        key: &str,
    ) -> Result<Option<Spanned<i32>>, InvalidValueError<std::num::ParseIntError>> {
        convert_option(self.get_key_value(key), str::parse)
    }

    /// Get floating point value.
    ///
    /// # Errors
    /// Errors if the value is not a valid float.
    pub fn get_float(
        &self,
        key: &str,
    ) -> Result<Option<Spanned<f64>>, InvalidValueError<std::num::ParseFloatError>> {
        convert_option(self.get_key_value(key), str::parse)
    }

    /// Get boolean value.
    ///
    /// # Errors
    /// Errors if the value is not a valid boolean.
    pub fn get_bool(
        &self,
        key: &str,
    ) -> Result<Option<Spanned<bool>>, InvalidValueError<InvalidBooleanError>> {
        convert_option(self.get_key_value(key), convert_to_boolean)
    }
}

/// Panics when the option is missing; [`Section::get_mut`] returns `None` instead.
impl std::ops::IndexMut<&str> for Section {
    fn index_mut(&mut self, index: &str) -> &mut Self::Output {
        #[expect(
            clippy::indexing_slicing,
            reason = "`Index` can only report a missing option by panicking, as `HashMap` does"
        )]
        let value = &mut self.inner[&index.lowercase()];
        value
    }
}

/// Panics when the option is missing; [`Section::get`] returns `None` instead.
impl std::ops::Index<&str> for Section {
    type Output = Spanned<String>;

    fn index(&self, index: &str) -> &Self::Output {
        #[expect(
            clippy::indexing_slicing,
            reason = "`Index` can only report a missing option by panicking, as `HashMap` does"
        )]
        let value = &self.inner[&index.lowercase()];
        value
    }
}

impl From<Vec<(Spanned<String>, Spanned<String>)>> for Section {
    fn from(value: Vec<(Spanned<String>, Spanned<String>)>) -> Self {
        value.into_iter().collect()
    }
}

impl<const N: usize> From<[(Spanned<String>, Spanned<String>); N]> for Section {
    fn from(value: [(Spanned<String>, Spanned<String>); N]) -> Self {
        value.into_iter().collect()
    }
}

impl FromIterator<(Spanned<String>, Spanned<String>)> for Section {
    fn from_iter<T: IntoIterator<Item = (Spanned<String>, Spanned<String>)>>(iter: T) -> Self {
        let mut section = Self::default();
        for (key, value) in iter {
            section.set(key, value);
        }
        section
    }
}

impl IntoIterator for Section {
    type Item = (Spanned<String>, Spanned<String>);
    type IntoIter = indexmap::map::IntoIter<Spanned<String>, Spanned<String>>;

    fn into_iter(self) -> Self::IntoIter {
        self.inner.into_iter()
    }
}

impl<'a> IntoIterator for &'a Section {
    type Item = (&'a Spanned<String>, &'a Spanned<String>);
    type IntoIter = indexmap::map::Iter<'a, Spanned<String>, Spanned<String>>;

    fn into_iter(self) -> Self::IntoIter {
        self.inner.iter()
    }
}

/// The sections of a configuration in the order they first appear, keyed by name.
pub type Sections = IndexMap<Spanned<String>, Section>;

/// A parsed INI configuration.
///
/// Options under `[DEFAULT]` or before the first section header are its [defaults](Self::defaults).
/// Every section inherits the defaults it does not set itself: [`Self::get`] and [`SectionProxy`]
/// read them as options of the section.
///
/// A change to a section never changes the defaults.
///
/// Equality compares the sections and the defaults, not where they were in the source.
#[derive(Debug, Clone, Default)]
pub struct Value {
    sections: Sections,
    defaults: Section,
    /// The span of each line that values were parsed from, in the order of the source.
    line_spans: Vec<Span>,
}

impl PartialEq for Value {
    fn eq(&self, other: &Self) -> bool {
        self.sections == other.sections && self.defaults == other.defaults
    }
}

impl Eq for Value {}

impl std::fmt::Display for Value {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_map()
            .entries(
                self.sections
                    .iter()
                    .map(|(k, v)| (k.as_ref(), DisplayRepr(v))),
            )
            .entries(
                self.defaults
                    .iter()
                    .map(|(k, v)| (k.as_ref(), DisplayRepr(v))),
            )
            .finish()
    }
}

impl ClearSpans for Value {
    fn clear_spans(&mut self) {
        self.sections = self
            .sections
            .drain(..)
            .map(|(k, v)| (Spanned::dummy(k.into_inner()), v.cleared_spans()))
            .collect();
        self.defaults.clear_spans();
        self.line_spans.clear();
    }
}

/// Returns the stored name and the value of option `key` in `section`, or in `defaults` when the
/// section does not set it.
fn find_option<'a, Q>(
    section: &'a Section,
    defaults: &'a Section,
    key: &Q,
) -> Option<(&'a Spanned<String>, &'a Spanned<String>)>
where
    Q: ?Sized + Hash + Equivalent<Spanned<String>> + Lowercase,
{
    section
        .get_key_value(key)
        .or_else(|| defaults.get_key_value(key))
}

/// Iterates over the options that [`find_option`] finds, those of `section` first.
fn all_options<'a>(
    section: &'a Section,
    defaults: &'a Section,
) -> impl Iterator<Item = (&'a Spanned<String>, &'a Spanned<String>)> {
    let inherited = defaults.iter().filter(|(key, _)| !section.has_option(*key));
    section.iter().chain(inherited)
}

/// A shared view of a section and the options it inherits from the defaults of its configuration.
#[derive(Clone, Copy, PartialEq)]
pub struct SectionProxy<'a> {
    /// The section name, spanning the name between the brackets of its header.
    pub name: &'a Spanned<String>,
    /// The section, without the options it inherits.
    pub section: &'a Section,
    defaults: &'a Section,
}

impl AsRef<Section> for SectionProxy<'_> {
    fn as_ref(&self) -> &Section {
        self.section
    }
}

impl std::fmt::Debug for SectionProxy<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        std::fmt::Debug::fmt(&self.section, f)
    }
}

impl PartialEq<RawSection> for SectionProxy<'_> {
    fn eq(&self, other: &RawSection) -> bool {
        std::cmp::PartialEq::eq(&self.section.inner, other)
    }
}

impl<'a> PartialEq<RawSection> for &'a SectionProxy<'a> {
    fn eq(&self, other: &RawSection) -> bool {
        std::cmp::PartialEq::eq(&self.section.inner, other)
    }
}

/// Panics when the option is missing; [`SectionProxy::get`] returns `None` instead.
impl std::ops::Index<&str> for SectionProxy<'_> {
    type Output = Spanned<String>;

    fn index(&self, index: &str) -> &Self::Output {
        self.get_by_ref(index)
            .unwrap_or_else(|| &self.section[index])
    }
}

/// A mutable view of a section and the options it inherits from the defaults of its configuration.
///
/// Reading falls back on the defaults, and every change applies to the section alone.
pub struct SectionProxyMut<'a> {
    /// The section name, spanning the name between the brackets of its header.
    pub name: &'a Spanned<String>,
    section: &'a mut Section,
    defaults: &'a Section,
}

impl std::fmt::Debug for SectionProxyMut<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        std::fmt::Debug::fmt(&self.section, f)
    }
}

impl PartialEq<RawSection> for SectionProxyMut<'_> {
    fn eq(&self, other: &RawSection) -> bool {
        std::cmp::PartialEq::eq(&self.section.inner, other)
    }
}

impl<'a> PartialEq<RawSection> for &'a SectionProxyMut<'a> {
    fn eq(&self, other: &RawSection) -> bool {
        std::cmp::PartialEq::eq(&self.section.inner, other)
    }
}

/// Panics when the option is missing; [`SectionProxyMut::get_by_ref`] returns `None` instead.
impl std::ops::Index<&str> for SectionProxyMut<'_> {
    type Output = Spanned<String>;

    fn index(&self, index: &str) -> &Self::Output {
        self.get_by_ref(index)
            .unwrap_or_else(|| &self.section[index])
    }
}

/// Panics when the section does not set the option itself; [`SectionProxyMut::get_mut`] returns
/// `None` instead.
impl std::ops::IndexMut<&str> for SectionProxyMut<'_> {
    fn index_mut(&mut self, index: &str) -> &mut Self::Output {
        &mut self.section[index]
    }
}

impl<'a> SectionProxyMut<'a> {
    /// Returns the section for modification, without the options it inherits.
    pub fn section_mut(&mut self) -> &mut Section {
        self.section
    }

    /// Replaces the options of the section, which keeps its name.
    pub fn replace_with(&mut self, section: Section) {
        *self.section = section;
    }

    /// Removes the options in `range` of the insertion order and iterates over them.
    pub fn drain<R>(
        &mut self,
        range: R,
    ) -> indexmap::map::Drain<'_, Spanned<String>, Spanned<String>>
    where
        R: std::ops::RangeBounds<usize>,
    {
        self.section.drain(range)
    }

    /// Sets option `key`, lowercasing its name, and returns the value it replaces.
    pub fn set(&mut self, key: Spanned<String>, value: Spanned<String>) -> Option<Spanned<String>> {
        self.section.set(key, value)
    }

    /// Returns the value of option `key` in the section for modification, matched
    /// case-insensitively.
    ///
    /// Returns `None` for an inherited option, which [`Value::defaults_mut`] changes.
    pub fn get_mut<Q>(&mut self, key: &Q) -> Option<&mut Spanned<String>>
    where
        Q: ?Sized + Hash + Equivalent<Spanned<String>> + Lowercase,
    {
        self.section.get_mut(key)
    }

    /// Like [`Self::get_mut`], but consumes the proxy, so the reference lives as long as the
    /// configuration borrow.
    pub fn get_mut_owned<Q>(self, key: &Q) -> Option<&'a mut Spanned<String>>
    where
        Q: ?Sized + Hash + Equivalent<Spanned<String>> + Lowercase,
    {
        self.section.get_mut(key)
    }

    /// Removes option `key` from the section, matched case-insensitively, and returns its value.
    ///
    /// The remaining options keep their order.
    /// The section then inherits the option if the defaults have it.
    pub fn remove_option<Q>(&mut self, key: &Q) -> Option<Spanned<String>>
    where
        Q: ?Sized + Hash + Equivalent<Spanned<String>> + Lowercase,
    {
        self.section.remove_option(key)
    }
}

/// Converts an option name to the lowercase form that sections store.
pub trait Lowercase {
    /// Returns the name in lowercase.
    fn lowercase(&self) -> String;
}

impl Lowercase for &str {
    fn lowercase(&self) -> String {
        self.to_lowercase()
    }
}

impl Lowercase for str {
    fn lowercase(&self) -> String {
        self.to_lowercase()
    }
}

impl Lowercase for String {
    fn lowercase(&self) -> String {
        self.to_lowercase()
    }
}

impl Lowercase for Spanned<String> {
    fn lowercase(&self) -> String {
        self.as_ref().to_lowercase()
    }
}

impl Lowercase for &Spanned<String> {
    fn lowercase(&self) -> String {
        self.as_ref().to_lowercase()
    }
}

/// A section without options.
pub static EMPTY_SECTION: std::sync::LazyLock<Section> = std::sync::LazyLock::new(Section::default);

/// Implements the lookups of a proxy, whose results live for `$borrowed` when they borrow the proxy.
macro_rules! impl_section_proxy {
    ($name:ident, $borrowed:lifetime) => {
        impl<'a> $name<'a> {
            /// Returns the span of the section name.
            #[must_use]
            pub fn span(&self) -> &$borrowed Span {
                &self.name.span
            }

            /// Returns the options of the section, without those it inherits.
            #[must_use]
            pub fn section(&self) -> &$borrowed RawSection {
                &self.section.inner
            }

            /// Like [`Self::keys`], but borrows the proxy instead of consuming it.
            #[deprecated(since = "0.1.0", note = "use `keys_by_ref`")]
            pub fn options_by_ref(&self) -> impl Iterator<Item = &$borrowed Spanned<String>> + use<$borrowed> {
                self.keys_by_ref()
            }

            /// Iterates over the option names, like [`Self::keys`].
            pub fn options(self) -> impl Iterator<Item = &'a Spanned<String>> {
                self.keys()
            }

            /// Iterates over the options the section sets, then over those it inherits.
            pub fn iter(self) -> impl Iterator<Item = (&'a Spanned<String>, &'a Spanned<String>)> {
                all_options(self.section, self.defaults)
            }

            /// Iterates over the option names, in the order of [`Self::iter`].
            pub fn keys(self) -> impl Iterator<Item = &'a Spanned<String>> {
                all_options(self.section, self.defaults).map(|(key, _)| key)
            }

            /// Like [`Self::keys`], but borrows the proxy instead of consuming it.
            pub fn keys_by_ref(&self) -> impl Iterator<Item = &$borrowed Spanned<String>> + use<$borrowed> {
                all_options(self.section, self.defaults).map(|(key, _)| key)
            }

            /// Returns the value of option `key`, set or inherited, matched case-insensitively.
            pub fn get<Q>(self, key: &Q) -> Option<&'a Spanned<String>>
            where
                Q: ?Sized + Hash + Equivalent<Spanned<String>> + Lowercase,
            {
                find_option(self.section, self.defaults, key).map(|(_, value)| value)
            }

            /// Like [`Self::get`], but borrows the proxy instead of consuming it.
            pub fn get_by_ref<Q>(&self, key: &Q) -> Option<&$borrowed Spanned<String>>
            where
                Q: ?Sized + Hash + Equivalent<Spanned<String>> + Lowercase,
            {
                self.get_key_value(key).map(|(_, value)| value)
            }

            /// Returns the stored name and the value of option `key`, set or inherited, matched
            /// case-insensitively.
            pub fn get_key_value<Q>(
                &self,
                key: &Q,
            ) -> Option<(&$borrowed Spanned<String>, &$borrowed Spanned<String>)>
            where
                Q: ?Sized + Hash + Equivalent<Spanned<String>> + Lowercase,
            {
                find_option(self.section, self.defaults, key)
            }

            /// Returns the span of the name of option `key`, set or inherited, matched
            /// case-insensitively.
            pub fn key_span<Q>(&self, key: &Q) -> Option<&$borrowed Span>
            where
                Q: ?Sized + Hash + Equivalent<Spanned<String>> + Lowercase,
            {
                self.get_key_value(key).map(|(name, _)| &name.span)
            }

            /// Returns whether option `key` is set or inherited, matched case-insensitively.
            pub fn has_option<Q>(&self, key: &Q) -> bool
            where
                Q: ?Sized + Hash + Equivalent<Spanned<String>> + Lowercase,
            {
                self.get_key_value(key).is_some()
            }

            /// Get integer value.
            ///
            /// # Errors
            /// Errors if the value is not a valid integer.
            pub fn get_int(
                self,
                key: &str,
            ) -> Result<Option<Spanned<i32>>, InvalidValueError<std::num::ParseIntError>> {
                convert_option(self.get_key_value(key), str::parse)
            }

            /// Get floating point value.
            ///
            /// # Errors
            /// Errors if the value is not a valid float.
            pub fn get_float(
                self,
                key: &str,
            ) -> Result<Option<Spanned<f64>>, InvalidValueError<std::num::ParseFloatError>> {
                convert_option(self.get_key_value(key), str::parse)
            }

            /// Get boolean value.
            ///
            /// # Errors
            /// Errors if the value is not a valid boolean.
            pub fn get_bool(
                self,
                key: &str,
            ) -> Result<Option<Spanned<bool>>, InvalidValueError<InvalidBooleanError>> {
                convert_option(self.get_key_value(key), convert_to_boolean)
            }
        }
    };
}

impl_section_proxy!(SectionProxy, 'a);
impl_section_proxy!(SectionProxyMut, '_);

impl std::fmt::Display for SectionProxy<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Section({})", self.name.as_ref())
    }
}

/// The named section does not exist.
#[derive(thiserror::Error, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[error("missing section: {0:?}")]
pub struct NoSectionError(
    /// The name of the missing section.
    pub String,
);

impl Value {
    /// Check if the value is empty.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.sections.is_empty() && self.defaults.is_empty()
    }

    /// Adds a section or replaces the one with the same name, like [`Self::add_section`].
    ///
    /// # Returns
    /// The old section if present, an empty section otherwise.
    pub fn replace_section(&mut self, key: Spanned<String>, section: Section) -> Section {
        self.add_section(key, section).unwrap_or_default()
    }

    /// Create a new configuration value from initial default values.
    #[must_use]
    pub fn with_defaults(defaults: Section) -> Self {
        Self {
            defaults,
            ..Self::default()
        }
    }

    /// Adds a section and returns the one it replaces.
    ///
    /// A replaced section keeps its place in the order, and its name gets the span of `name`.
    pub fn add_section(
        &mut self,
        name: Spanned<String>,
        section: impl Into<Section>,
    ) -> Option<Section> {
        insert_spanned(&mut self.sections, name, section.into())
    }

    /// Remove a section by name.
    pub fn remove_section(&mut self, name: &str) -> Option<Section> {
        self.sections.shift_remove(name)
    }

    /// Remove an option from a section by name.
    pub fn remove_option(&mut self, section: &str, option: &str) -> Option<Spanned<String>> {
        self.section_mut(section)
            .and_then(|mut section| section.remove_option(option))
    }

    /// Get a reference to the default values of the configuration.
    #[must_use]
    pub fn defaults(&self) -> &Section {
        &self.defaults
    }

    /// Get a mutable reference to the default values of the configuration.
    pub fn defaults_mut(&mut self) -> &mut Section {
        &mut self.defaults
    }

    /// Checks if a section exists.
    #[must_use]
    pub fn has_section(&self, section: &str) -> bool {
        self.section(section).is_some()
    }

    /// Iterator over all section names
    pub fn section_names(&self) -> impl Iterator<Item = &Spanned<String>> {
        self.sections.keys()
    }

    /// Clear all sections.
    pub fn clear(&mut self) {
        self.sections.clear();
    }

    /// Removes the first section and returns it with its name.
    ///
    /// The default section is never returned because it cannot be removed.
    pub fn pop(&mut self) -> Option<(Spanned<String>, Section)> {
        self.sections.shift_remove_index(0)
    }

    /// Get reference to section by name.
    #[must_use]
    pub fn section<'a>(&'a self, name: &str) -> Option<SectionProxy<'a>> {
        let (name, section) = self.sections.get_key_value(name)?;
        Some(SectionProxy {
            name,
            section,
            defaults: &self.defaults,
        })
    }

    /// Get mutable reference to section by name.
    pub fn section_mut(&mut self, name: &str) -> Option<SectionProxyMut<'_>> {
        let (_, name, section) = self.sections.get_full_mut(name)?;
        Some(SectionProxyMut {
            name,
            section,
            defaults: &self.defaults,
        })
    }

    /// Returns whether `section` sets or inherits `option`, matched case-insensitively.
    ///
    /// Returns `false` when the section does not exist.
    #[must_use]
    pub fn has_option(&self, section: &str, option: &str) -> bool {
        self.section(section)
            .is_some_and(|section| section.has_option(option))
    }

    /// Iterates over the option names of `section`, like [`SectionProxy::keys`].
    ///
    /// Yields nothing when the section does not exist.
    pub fn options<'a>(
        &'a self,
        section: &str,
    ) -> impl Iterator<Item = &'a Spanned<String>> + use<'a> {
        self.section(section)
            .into_iter()
            .flat_map(SectionProxy::options)
    }

    /// Set a value.
    ///
    /// # Errors
    /// When no section with the given name exists.
    pub fn set(
        &mut self,
        section: &str,
        option: Spanned<String>,
        value: Spanned<String>,
    ) -> Result<Option<Spanned<String>>, NoSectionError> {
        let mut section = self
            .section_mut(section)
            .ok_or(NoSectionError(section.to_string()))?;
        Ok(section.set(option, value))
    }

    /// Returns the value of `option`, which `section` sets or inherits, matched case-insensitively.
    #[must_use]
    pub fn get<'a>(&'a self, section: &str, option: &str) -> Option<&'a Spanned<String>> {
        self.section(section)
            .and_then(|section| section.get(option))
    }

    /// Returns the span of each line that `value`, a value of this configuration, was parsed from.
    ///
    /// The text of such a line is `&source[span]`, and the parsed text of the value is these lines,
    /// joined with `\n`.
    /// A blank line has an empty span.
    /// A value that was not parsed has no lines, and one that was edited still has the lines of its
    /// span.
    ///
    /// # Examples
    ///
    /// ```
    /// # use serde_ini_spanned::{Options, from_str};
    /// let source = "[lint]\npaths =\n    src\n    # generated\n    tests\n";
    /// let config = from_str(source, Options::default(), 0, &mut vec![])?;
    /// let paths = config.get("lint", "paths").ok_or("no paths")?;
    /// let lines: Vec<&str> = config
    ///     .line_spans(paths)
    ///     .iter()
    ///     .map(|span| &source[span.clone()])
    ///     .collect();
    /// assert_eq!(lines, ["", "src", "tests"]);
    /// # Ok::<_, Box<dyn std::error::Error>>(())
    /// ```
    #[must_use]
    pub fn line_spans(&self, value: &Spanned<String>) -> &[Span] {
        let lines = &self.line_spans;
        let start = lines.partition_point(|line| line.start < value.span.start);
        let end = lines.partition_point(|line| line.end <= value.span.end);
        lines.get(start..end).unwrap_or_default()
    }

    /// Returns the value of `option` in `section` for modification, matched case-insensitively.
    ///
    /// Returns `None` for an inherited option, which [`Value::defaults_mut`] changes.
    pub fn get_mut<'a>(
        &'a mut self,
        section: &str,
        option: &str,
    ) -> Option<&'a mut Spanned<String>> {
        self.section_mut(section)
            .and_then(move |section| section.get_mut_owned(option))
    }

    /// Get integer value.
    ///
    /// # Errors
    /// Errors if the value is not a valid integer.
    pub fn get_int(
        &self,
        section: &str,
        option: &str,
    ) -> Result<Option<Spanned<i32>>, InvalidValueError<std::num::ParseIntError>> {
        self.section(section)
            .map_or(Ok(None), |section| section.get_int(option))
    }

    /// Get floating point value.
    ///
    /// # Errors
    /// Errors if the value is not a valid float.
    pub fn get_float(
        &self,
        section: &str,
        option: &str,
    ) -> Result<Option<Spanned<f64>>, InvalidValueError<std::num::ParseFloatError>> {
        self.section(section)
            .map_or(Ok(None), |section| section.get_float(option))
    }

    /// Get boolean value.
    ///
    /// # Errors
    /// Errors if the value is not a valid boolean.
    pub fn get_bool(
        &self,
        section: &str,
        option: &str,
    ) -> Result<Option<Spanned<bool>>, InvalidValueError<InvalidBooleanError>> {
        self.section(section)
            .map_or(Ok(None), |section| section.get_bool(option))
    }
}

/// The header of the options that every other section inherits, as in configparser.
const DEFAULT_SECTION: &str = "DEFAULT";

/// Returns the section that the parser is in, which is the defaults when it has no name.
fn get_section<'a>(
    current_section: Option<&Spanned<String>>,
    out: &'a mut Value,
) -> &'a mut Section {
    match current_section {
        Some(name) => out.sections.entry(name.clone()).or_default(),
        None => &mut out.defaults,
    }
}

fn finalize_continuation_value(current_option: Option<&Spanned<String>>, section: &mut Section) {
    if let Some(current_value) = current_option.as_ref().and_then(|op| section.get_mut(*op)) {
        // Only the text drops the blank lines after a value; its span already ends at the last
        // non-blank line.
        let trimmed_len = current_value.inner.trim_end().len();
        current_value.inner.truncate(trimmed_len);
    }
}

/// Returns the diagnostic for a section or an option, as `kind` says, whose name the source has twice.
fn duplicate<F>(
    kind: &str,
    name: &Spanned<String>,
    previous: &Spanned<String>,
    strict: bool,
    file_id: F,
) -> Diagnostic<F>
where
    F: Copy + PartialEq,
{
    Diagnostic::warning_or_error(strict)
        .with_message(format!("duplicate {kind} `{name}`"))
        .with_labels(vec![
            Label::primary(file_id, name.span.clone())
                .with_message(format!("another use of {kind} `{name}`")),
            Label::secondary(file_id, previous.span.clone())
                .with_message(format!("previous use of {kind} `{name}`")),
        ])
}

/// Parse a `serde_ini_spanned::Value` from a buffered reader.
///
/// # Errors
/// - When custom delimiters configured in `Options` are not valid.
/// - When an IO error is encountered while reading.
/// - When the reader contains invalid INI syntax.
pub fn from_reader<F: PartialEq + Copy>(
    reader: impl std::io::BufRead,
    options: Options,
    file_id: F,
    diagnostics: &mut Vec<Diagnostic<F>>,
) -> Result<Value, Error> {
    let mut parser = Parser::new(reader, options.parser_config)?;
    let mut out = Value::default();
    let mut current_section: Option<Spanned<String>> = None;
    let mut current_option: Option<Spanned<String>> = None;
    let mut state = ParseState::default();

    while let Some(items) = parser.parse_next(&mut state).transpose() {
        let items = items?;
        for item in items {
            match item {
                Spanned {
                    inner: Item::Comment { .. },
                    ..
                } => {
                    // ignore
                }
                Spanned {
                    inner: Item::Section { name },
                    span,
                } => {
                    // finalize previous
                    let section = get_section(current_section.as_ref(), &mut out);
                    finalize_continuation_value(current_option.as_ref(), section);

                    // start new section
                    current_option = None;
                    current_section = if name == DEFAULT_SECTION {
                        None
                    } else {
                        let name = Spanned::new(span, name);
                        // The options of a repeated section join those of the first one.
                        if let Some((previous, _)) = out.sections.get_key_value(&name) {
                            let strict = options.strict;
                            diagnostics
                                .push(duplicate("section", &name, previous, strict, file_id));
                        } else {
                            out.sections.insert(name.clone(), Section::default());
                        }
                        Some(name)
                    };
                }
                Spanned {
                    inner: Item::ContinuationValue { value },
                    span,
                } => {
                    let section = get_section(current_section.as_ref(), &mut out);
                    if let Some(current_value) =
                        current_option.as_ref().and_then(|op| section.get_mut(op))
                    {
                        current_value.inner += "\n";
                        current_value.inner += &value;
                        // A blank line has an empty span and adds no text to the value's span.
                        if !span.is_empty() {
                            current_value.span.end = span.end;
                        }
                        out.line_spans.push(span);
                    }
                }
                Spanned {
                    inner: Item::Value { mut key, value },
                    ..
                } => {
                    let section = get_section(current_section.as_ref(), &mut out);
                    finalize_continuation_value(current_option.as_ref(), section);

                    key.inner = key.inner.to_lowercase();
                    let existing = section.get_key_value(&key);
                    if let Some((previous, _)) = existing {
                        let strict = options.strict;
                        diagnostics.push(duplicate("option", &key, previous, strict, file_id));
                    }

                    // The lines that continue a rejected duplicate are dropped with it.
                    let is_rejected = options.strict && existing.is_some();
                    current_option = (!is_rejected).then(|| key.clone());
                    if !is_rejected {
                        let span = value.span.clone();
                        section.set(key, value);
                        out.line_spans.push(span);
                    }
                }
            }
        }
    }

    let section = get_section(current_section.as_ref(), &mut out);
    finalize_continuation_value(current_option.as_ref(), section);
    Ok(out)
}

/// Options for parsing INI.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Options {
    /// Enable strict mode
    ///
    /// In strict mode, warnings are treated as errors.
    /// For example, a duplicate section or option results in an error.
    pub strict: bool,
    /// How lines split into sections, options and comments.
    pub parser_config: ParseConfig,
}

/// Parse a `serde_ini_spanned::Value` from a buffered reader.
///
/// # Errors
/// - When custom delimiters configured in `Options` are not valid.
/// - When the reader contains invalid INI syntax.
pub fn from_str<F: PartialEq + Copy>(
    value: &str,
    options: Options,
    file_id: F,
    diagnostics: &mut Vec<Diagnostic<F>>,
) -> Result<Value, Error> {
    let cursor = std::io::Cursor::new(value);
    let reader = std::io::BufReader::new(cursor);
    from_reader(reader, options, file_id, diagnostics)
}
