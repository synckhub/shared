//! The localisation runtime. The shell's strings live in its own catalogue;
//! each app builds one catalogue from the shell's and its own, so app code
//! can use either set of keys.
use std::{collections::BTreeSet, fs, path::Path};

use fluent_bundle::{FluentArgs, FluentBundle, FluentResource, FluentValue};
use gpui_kit::SharedString;
use regex::Regex;

/// The shell's English strings.
pub const EN_US: &str = include_str!("../locales/en-US/shell.ftl");

pub struct Catalogue(FluentBundle<FluentResource>);

impl Catalogue {
    /// One bundle from several catalogues. Keys must be unique across them.
    pub fn new(sources: &[&str]) -> Self {
        let mut bundle = FluentBundle::new(vec!["en-US".parse().expect("locale")]);
        bundle.set_use_isolating(false);
        for source in sources {
            bundle
                .add_resource(FluentResource::try_new((*source).to_owned()).expect("Fluent syntax"))
                .expect("unique Fluent keys");
        }
        Self(bundle)
    }

    pub fn translate(&self, key: &str, args: Option<&FluentArgs<'_>>) -> SharedString {
        let pattern = self
            .0
            .get_message(key)
            .and_then(|message| message.value())
            .unwrap_or_else(|| panic!("missing Fluent key {key}"));
        let mut errors = Vec::new();
        let text = self.0.format_pattern(pattern, args, &mut errors);
        debug_assert!(errors.is_empty(), "Fluent errors for {key}: {errors:?}");
        text.into_owned().into()
    }

    pub fn has(&self, key: &str) -> bool {
        self.0.has_message(key)
    }
}

thread_local! {
    static CATALOGUE: Catalogue = Catalogue::new(&[EN_US]);
}

pub fn tr(key: &str) -> SharedString {
    CATALOGUE.with(|catalogue| catalogue.translate(key, None))
}

pub fn tr_args(key: &str, args: &FluentArgs<'_>) -> SharedString {
    CATALOGUE.with(|catalogue| catalogue.translate(key, Some(args)))
}

/// A day such as "1 Dec 2026".
pub fn short_date<'a>(
    day: impl Into<FluentValue<'a>>,
    month: impl Into<FluentValue<'a>>,
    year: impl Into<FluentValue<'a>>,
) -> SharedString {
    let mut args = FluentArgs::new();
    args.set("day", day);
    args.set("month", month);
    args.set("year", year);
    tr_args("short-date", &args)
}

/// Mark a catalogue key provided indirectly to a translation call.
pub const fn key(key: &'static str) -> &'static str {
    key
}

/// The keys a catalogue defines.
pub fn defined_keys(catalogue: &str) -> BTreeSet<String> {
    let identifier = Regex::new(r"(?m)^([a-z][a-z0-9-]*)\s*=").unwrap();
    identifier
        .captures_iter(catalogue)
        .map(|m| m[1].to_owned())
        .collect()
}

/// Keys found in the production Rust sources under a directory.
pub struct References {
    /// Keys passed to translation calls; each must be defined.
    pub calls: BTreeSet<String>,
    /// Every other string, since tables hold keys that are translated later.
    /// One that is a key marks it as used.
    pub strings: BTreeSet<String>,
    /// What keys begin with that are put together, such as `format!("side-{}")`.
    starts: BTreeSet<String>,
}

impl References {
    /// `calls` lists extra functions that take a key as first argument.
    pub fn scan(directory: &Path, calls: &[&str]) -> Self {
        let names = ["tr", "tr_args", "key"]
            .iter()
            .chain(calls)
            .copied()
            .collect::<Vec<_>>()
            .join("|");
        let call = Regex::new(&format!(r#"\b(?:{names})\(\s*"([a-z][a-z0-9-]*)""#)).unwrap();
        let string = Regex::new(r#""([a-z][a-z0-9-]*)""#).unwrap();
        let start = Regex::new(r#""([a-z][a-z0-9-]*-)\{\}""#).unwrap();
        let test_module = Regex::new(r"#\[cfg\(test\)\]\s*mod\s+\w+\s*\{").unwrap();
        let mut references = Self {
            calls: BTreeSet::new(),
            strings: BTreeSet::new(),
            starts: BTreeSet::new(),
        };
        for source in rust_sources(directory) {
            let production = test_module.split(&source).next().unwrap();
            references
                .calls
                .extend(call.captures_iter(production).map(|m| m[1].to_owned()));
            references
                .strings
                .extend(string.captures_iter(production).map(|m| m[1].to_owned()));
            references
                .starts
                .extend(start.captures_iter(production).map(|m| m[1].to_owned()));
        }
        references
    }

    /// Checks a catalogue: every called key is in `available`, and every key
    /// `defined` here is used.
    pub fn check(&self, defined: &BTreeSet<String>, available: &BTreeSet<String>) {
        let missing: Vec<_> = self.calls.difference(available).collect();
        let unused: Vec<_> = defined
            .iter()
            .filter(|key| !self.calls.contains(*key) && !self.strings.contains(*key))
            .filter(|key| !self.starts.iter().any(|start| key.starts_with(start)))
            .collect();
        assert!(
            missing.is_empty() && unused.is_empty(),
            "Missing Fluent keys: {missing:?}; unused Fluent keys: {unused:?}",
        );
    }
}

fn rust_sources(directory: &Path) -> Vec<String> {
    let mut sources = Vec::new();
    for entry in fs::read_dir(directory).unwrap() {
        let path = entry.unwrap().path();
        if path.ends_with("tests") || path.ends_with("tests.rs") {
            continue;
        }
        if path.is_dir() {
            sources.extend(rust_sources(&path));
        } else if path.extension().is_some_and(|ext| ext == "rs") {
            sources.push(fs::read_to_string(path).unwrap());
        }
    }
    sources
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;

    #[test]
    fn shell_catalogue_matches_production_references() {
        let defined = defined_keys(EN_US);
        let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
        let references = References::scan(&manifest.join("src"), &[]);
        // It also has labels for the commands of apps, which are not here to look at.
        references.check(&BTreeSet::new(), &defined);
        CATALOGUE.with(|catalogue| assert!(defined.iter().all(|key| catalogue.has(key))));
    }
}
