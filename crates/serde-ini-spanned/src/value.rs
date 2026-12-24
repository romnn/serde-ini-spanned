//! The parsed configuration, its sections, and the functions that parse it.

use crate::diagnostics::DiagnosticExt;
use crate::spanned::{Span, Spanned};
use crate::{
    Error, ParseConfig,
    parse::{Item, Parse, ParseState, Parser},
};
use codespan_reporting::diagnostic::{Diagnostic, Label};
use indexmap::{Equivalent, IndexMap};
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

/// A named section of options.
///
/// Option names are lowercased when set and when looked up, as in configparser.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Section {
    inner: RawSection,
    /// The section name, spanning the name between the brackets of its header.
    pub name: Spanned<String>,
}

impl Default for Section {
    fn default() -> Self {
        Self {
            inner: IndexMap::default(),
            name: Spanned::dummy(String::new()),
        }
    }
}

impl ClearSpans for Section {
    fn clear_spans(&mut self) {
        self.name.span = Span::default();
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
    /// Sets the section name.
    #[must_use]
    pub fn with_name(mut self, name: Spanned<String>) -> Self {
        self.name = name;
        self
    }

    /// Returns whether the section has no options.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.inner.is_empty()
    }

    /// Returns the section with every option name lowercased, the form that lookups expect.
    #[must_use]
    pub fn lowercase_keys(self) -> Self {
        self.into_iter()
            .map(|(mut k, v)| {
                k.inner = k.inner.to_lowercase();
                (k, v)
            })
            .collect()
    }

    /// Returns the span of the section name.
    #[must_use]
    pub fn span(&self) -> &Span {
        &self.name.span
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
    pub fn set(
        &mut self,
        mut key: Spanned<String>,
        value: Spanned<String>,
    ) -> Option<Spanned<String>> {
        key.inner = key.inner.to_lowercase();
        self.inner.insert(key, value)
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
    pub fn get_int(&self, key: &str) -> Result<Option<Spanned<i32>>, std::num::ParseIntError> {
        self.get(key)
            .map(|value| {
                value
                    .as_ref()
                    .parse()
                    .map(|int| Spanned::new(value.span.clone(), int))
            })
            .transpose()
    }

    /// Get floating point value.
    ///
    /// # Errors
    /// Errors if the value is not a valid float.
    pub fn get_float(&self, key: &str) -> Result<Option<Spanned<f64>>, std::num::ParseFloatError> {
        self.get(key)
            .map(|value| {
                value
                    .as_ref()
                    .parse()
                    .map(|float| Spanned::new(value.span.clone(), float))
            })
            .transpose()
    }

    /// Get boolean value.
    ///
    /// # Errors
    /// Errors if the value is not a valid boolean.
    pub fn get_bool(&self, key: &str) -> Result<Option<Spanned<bool>>, InvalidBooleanError> {
        self.get(key)
            .map(|value| {
                convert_to_boolean(value.as_ref())
                    .map(|boolean| Spanned::new(value.span.clone(), boolean))
            })
            .transpose()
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
        Section {
            inner: iter.into_iter().collect(),
            ..Self::default()
        }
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
#[derive(Debug, Clone, Eq, PartialEq, Default)]
pub struct Value {
    sections: Sections,
    defaults: Section,
}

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

/// Iterates over the options of `defaults` that `section` does not set itself.
fn inherited_options<'a>(
    section: &'a Section,
    defaults: &'a Section,
) -> impl Iterator<Item = (&'a Spanned<String>, &'a Spanned<String>)> {
    defaults.iter().filter(|(key, _)| !section.has_option(*key))
}

/// A shared view of a section and the options it inherits from the defaults of its configuration.
#[derive(Clone, Copy, PartialEq)]
pub struct SectionProxy<'a> {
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
        if self.section.has_option(index) {
            &self.section[index]
        } else {
            &self.defaults[index]
        }
    }
}

/// A mutable view of a section and the options it inherits from the defaults of its configuration.
///
/// Reading falls back on the defaults, and every change applies to the section alone.
pub struct SectionProxyMut<'a> {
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
        if self.section.has_option(index) {
            &self.section[index]
        } else {
            &self.defaults[index]
        }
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
    /// Returns the options of the section for direct modification.
    ///
    /// A name inserted here is not lowercased, and lookups miss it unless it already is.
    pub fn section_mut(&mut self) -> &mut RawSection {
        &mut self.section.inner
    }

    /// Replaces the whole section, its name included.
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
        self.section_mut().drain(range)
    }

    /// Sets option `key`, lowercasing its name, and returns the value it replaces.
    pub fn set(
        &mut self,
        mut key: Spanned<String>,
        value: Spanned<String>,
    ) -> Option<Spanned<String>> {
        key.inner = key.inner.to_lowercase();
        self.section_mut().insert(key, value)
    }

    /// Returns the value of option `key` in the section for modification, matched
    /// case-insensitively.
    ///
    /// An inherited option is not found, since changing it would change every section.
    pub fn get_mut<Q>(&mut self, key: &Q) -> Option<&mut Spanned<String>>
    where
        Q: ?Sized + Hash + Equivalent<Spanned<String>> + Lowercase,
    {
        let key: String = key.lowercase();
        self.section_mut().get_mut(&key)
    }

    /// Like [`Self::get_mut`], but consumes the proxy, so the reference lives as long as the
    /// configuration borrow.
    pub fn get_mut_owned<Q>(self, key: &'a Q) -> Option<&'a mut Spanned<String>>
    where
        Q: ?Sized + Hash + Equivalent<Spanned<String>> + Lowercase,
    {
        let key: String = key.lowercase();
        self.section.get_mut(&key)
    }

    /// Removes option `key` from the section, matched case-insensitively, and returns its value.
    ///
    /// The remaining options keep their order.
    /// An inherited option stays in the defaults, and the section still inherits it.
    pub fn remove_option<Q>(&mut self, key: &Q) -> Option<Spanned<String>>
    where
        Q: ?Sized + Hash + Equivalent<Spanned<String>> + Lowercase,
    {
        let key: String = key.lowercase();
        self.section_mut().shift_remove(&key)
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

/// A section without a name or options.
pub static EMPTY_SECTION: std::sync::LazyLock<Section> = std::sync::LazyLock::new(Section::default);

macro_rules! impl_section_proxy {
    ($name:ident) => {
        impl<'a> $name<'a> {
            /// Returns the span of the section name.
            #[must_use]
            pub fn span(&self) -> &Span {
                &self.section.name.span
            }

            /// Returns the options of the section, without those it inherits.
            #[must_use]
            pub fn section(&self) -> &RawSection {
                &self.section.inner
            }

            /// Like [`Self::keys`], but borrows the proxy instead of consuming it.
            #[deprecated(note = "use `keys_by_ref`")]
            pub fn options_by_ref(&self) -> impl Iterator<Item = &Spanned<String>> {
                self.keys_by_ref()
            }

            /// Iterates over the option names, like [`Self::keys`].
            pub fn options(self) -> impl Iterator<Item = &'a Spanned<String>> {
                self.keys()
            }

            /// Iterates over the options the section inherits, then over those it sets.
            pub fn iter(self) -> impl Iterator<Item = (&'a Spanned<String>, &'a Spanned<String>)> {
                inherited_options(self.section, self.defaults).chain(self.section.iter())
            }

            /// Iterates over the names of the options the section sets, then over those of the
            /// options it inherits.
            pub fn keys(self) -> impl Iterator<Item = &'a Spanned<String>> {
                let inherited = inherited_options(self.section, self.defaults);
                self.section.keys().chain(inherited.map(|(key, _)| key))
            }

            /// Like [`Self::keys`], but borrows the proxy instead of consuming it.
            pub fn keys_by_ref(&self) -> impl Iterator<Item = &Spanned<String>> {
                let inherited = inherited_options(self.section, self.defaults);
                self.section.keys().chain(inherited.map(|(key, _)| key))
            }

            /// Returns the value of option `key`, set or inherited, matched case-insensitively.
            pub fn get<Q>(self, key: &Q) -> Option<&'a Spanned<String>>
            where
                Q: ?Sized + Hash + Equivalent<Spanned<String>> + Lowercase,
            {
                find_option(self.section, self.defaults, key).map(|(_, value)| value)
            }

            /// Like [`Self::get`], but borrows the proxy instead of consuming it.
            pub fn get_by_ref<'b, Q>(&self, key: &'b Q) -> Option<&Spanned<String>>
            where
                'a: 'b,
                Q: ?Sized + Hash + Equivalent<Spanned<String>> + Lowercase,
            {
                self.get_key_value(key).map(|(_, value)| value)
            }

            /// Returns the stored name and the value of option `key`, set or inherited, matched
            /// case-insensitively.
            pub fn get_key_value<Q>(&self, key: &Q) -> Option<(&Spanned<String>, &Spanned<String>)>
            where
                Q: ?Sized + Hash + Equivalent<Spanned<String>> + Lowercase,
            {
                find_option(self.section, self.defaults, key)
            }

            /// Returns the span of the name of option `key`, set or inherited, matched
            /// case-insensitively.
            pub fn key_span<Q>(&self, key: &Q) -> Option<&Span>
            where
                Q: ?Sized + Hash + Equivalent<Spanned<String>> + Lowercase,
            {
                self.get_key_value(key).map(|(name, _)| &name.span)
            }

            /// Like [`Self::get`], with the key borrowed as long as the configuration.
            pub fn get_owned<Q>(self, key: &'a Q) -> Option<&'a Spanned<String>>
            where
                Q: ?Sized + Hash + Equivalent<Spanned<String>> + Lowercase,
            {
                self.get(key)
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
            ) -> Result<Option<Spanned<i32>>, std::num::ParseIntError> {
                self.get(key)
                    .map(|value| {
                        value
                            .as_ref()
                            .parse()
                            .map(|int| Spanned::new(value.span.clone(), int))
                    })
                    .transpose()
            }

            /// Get floating point value.
            ///
            /// # Errors
            /// Errors if the value is not a valid float.
            pub fn get_float(
                self,
                key: &str,
            ) -> Result<Option<Spanned<f64>>, std::num::ParseFloatError> {
                self.get(key)
                    .map(|value| {
                        value
                            .as_ref()
                            .parse()
                            .map(|float| Spanned::new(value.span.clone(), float))
                    })
                    .transpose()
            }

            /// Get boolean value.
            ///
            /// # Errors
            /// Errors if the value is not a valid boolean.
            pub fn get_bool(self, key: &str) -> Result<Option<Spanned<bool>>, InvalidBooleanError> {
                self.get(key)
                    .map(|value| {
                        convert_to_boolean(value.as_ref())
                            .map(|boolean| Spanned::new(value.span.clone(), boolean))
                    })
                    .transpose()
            }
        }
    };
}

impl_section_proxy!(SectionProxy);
impl_section_proxy!(SectionProxyMut);

impl std::fmt::Display for SectionProxy<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Section({})", self.section.name.as_ref())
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

    /// Replace a section a new configuration value from initial default values.
    ///
    /// # Returns
    /// The old section if present, an empty section otherwise.
    pub fn replace_section(&mut self, key: Spanned<String>, section: Section) -> Section {
        let old_section = self.sections.entry(key).or_default();
        std::mem::replace(old_section, section)
    }

    /// Create a new configuration value from initial default values.
    #[must_use]
    pub fn with_defaults(defaults: Section) -> Self {
        Self {
            sections: Sections::default(),
            defaults: defaults.lowercase_keys(),
        }
    }

    /// Add a new section with a given name.
    pub fn add_section(
        &mut self,
        name: Spanned<String>,
        section: impl Into<Section>,
    ) -> Option<Section> {
        let section: Section = section.into();
        let mut section = section.lowercase_keys();
        section.name = name.clone();
        self.sections.insert(name, section)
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

    /// Remove a section from the value.
    ///
    /// The default section is never returned because it cannot be removed.
    pub fn pop(&mut self) -> Option<Section> {
        let first_section_name = self.sections.keys().next()?.clone();
        self.remove_section(&first_section_name)
    }

    /// Get reference to section by name.
    #[must_use]
    pub fn section<'a>(&'a self, name: &str) -> Option<SectionProxy<'a>> {
        self.sections.get(name).map(|section| SectionProxy {
            section,
            defaults: &self.defaults,
        })
    }

    /// Get mutable reference to section by name.
    pub fn section_mut(&mut self, name: &str) -> Option<SectionProxyMut<'_>> {
        self.sections.get_mut(name).map(|section| SectionProxyMut {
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
    pub fn get<'a>(&'a self, section: &str, option: &'a str) -> Option<&'a Spanned<String>> {
        self.section(section)
            .and_then(|section| section.get_owned(option))
    }

    /// Returns the value of `option` in `section` for modification, matched case-insensitively.
    ///
    /// An inherited option is not found, since changing it would change every section.
    pub fn get_mut<'a>(
        &'a mut self,
        section: &str,
        option: &'a str,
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
    ) -> Result<Option<Spanned<i32>>, std::num::ParseIntError> {
        self.section(section)
            .and_then(|section| section.get_int(option).transpose())
            .transpose()
    }

    /// Get floating point value.
    ///
    /// # Errors
    /// Errors if the value is not a valid float.
    pub fn get_float(
        &self,
        section: &str,
        option: &str,
    ) -> Result<Option<Spanned<f64>>, std::num::ParseFloatError> {
        self.section(section)
            .and_then(|section| section.get_float(option).transpose())
            .transpose()
    }

    /// Get boolean value.
    ///
    /// # Errors
    /// Errors if the value is not a valid boolean.
    pub fn get_bool(
        &self,
        section: &str,
        option: &str,
    ) -> Result<Option<Spanned<bool>>, InvalidBooleanError> {
        self.section(section)
            .and_then(|section| section.get_bool(option).transpose())
            .transpose()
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
                        let section_name = Spanned::new(span, name);
                        let section = out.sections.entry(section_name.clone()).or_default();
                        section.name = section_name.clone();
                        Some(section_name)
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
                    }
                }
                Spanned {
                    inner: Item::Value { mut key, value },
                    ..
                } => {
                    let section = get_section(current_section.as_ref(), &mut out);
                    finalize_continuation_value(current_option.as_ref(), section);

                    key.inner = key.inner.to_lowercase();
                    current_option = Some(key.clone());
                    let existing = section.get_key_value(&key);
                    if let Some((previous_key, _previous_value)) = existing {
                        let diagnostic = Diagnostic::warning_or_error(options.strict)
                            .with_message(format!("duplicate option `{key}`"))
                            .with_labels(vec![
                                Label::primary(file_id, key.span.clone())
                                    .with_message(format!("second use of option `{key}`")),
                                Label::secondary(file_id, previous_key.span.clone())
                                    .with_message(format!("first use of option `{previous_key}`")),
                            ]);
                        diagnostics.push(diagnostic);
                    }

                    if !(options.strict && existing.is_some()) {
                        section.set(key, value);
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
    /// For example, duplicate options will result in an error.  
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
