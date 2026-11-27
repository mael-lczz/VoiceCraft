//! cv-i18n: Fluent bundles (en/fr) embedded at compile time.
//!
//! Keys are stable kebab-case ids, never English sentences.
#![forbid(unsafe_code)]

use std::collections::BTreeSet;

use fluent_bundle::concurrent::FluentBundle;
use fluent_bundle::{FluentArgs, FluentResource, FluentValue};
use fluent_syntax::ast;
use unic_langid::LanguageIdentifier;

const EN_FTL: &str = include_str!("../locales/en.ftl");
const FR_FTL: &str = include_str!("../locales/fr.ftl");

#[derive(Debug, thiserror::Error)]
pub enum I18nError {
    #[error("invalid language identifier: {0}")]
    LangId(String),
    #[error("cannot parse {lang:?} locale file: {details}")]
    Parse { lang: Lang, details: String },
    #[error("cannot register {lang:?} resources: {details}")]
    Bundle { lang: Lang, details: String },
}

/// Supported UI languages.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Lang {
    En,
    Fr,
}

impl Lang {
    /// "fr", "fr-FR", "fr_CA" give `Fr`; anything else gives `En`.
    pub fn from_locale(locale: &str) -> Self {
        let primary = locale
            .trim()
            .split(['-', '_', '.'])
            .next()
            .unwrap_or_default();
        if primary.eq_ignore_ascii_case("fr") {
            Self::Fr
        } else {
            Self::En
        }
    }

    fn source(self) -> &'static str {
        match self {
            Self::En => EN_FTL,
            Self::Fr => FR_FTL,
        }
    }

    fn tag(self) -> &'static str {
        match self {
            Self::En => "en",
            Self::Fr => "fr",
        }
    }
}

/// Argument value for [`I18n::t_args`].
#[derive(Clone, PartialEq, Debug)]
pub enum Arg {
    Str(String),
    Num(f64),
}

impl From<&str> for Arg {
    fn from(v: &str) -> Self {
        Self::Str(v.to_owned())
    }
}
impl From<String> for Arg {
    fn from(v: String) -> Self {
        Self::Str(v)
    }
}
impl From<f64> for Arg {
    fn from(v: f64) -> Self {
        Self::Num(v)
    }
}
impl From<usize> for Arg {
    fn from(v: usize) -> Self {
        // Counts are far below 2^53.
        Self::Num(v as f64)
    }
}
impl From<i64> for Arg {
    fn from(v: i64) -> Self {
        Self::Num(v as f64)
    }
}

type Bundle = FluentBundle<FluentResource>;

fn build_bundle(lang: Lang) -> Result<Bundle, I18nError> {
    let id: LanguageIdentifier = lang
        .tag()
        .parse()
        .map_err(|e: unic_langid::LanguageIdentifierError| I18nError::LangId(e.to_string()))?;
    let resource = FluentResource::try_new(lang.source().to_owned()).map_err(|(_, errs)| {
        I18nError::Parse {
            lang,
            details: format!("{errs:?}"),
        }
    })?;
    let mut bundle = FluentBundle::new_concurrent(vec![id]);
    bundle.set_use_isolating(false);
    bundle
        .add_resource(resource)
        .map_err(|errs| I18nError::Bundle {
            lang,
            details: format!("{errs:?}"),
        })?;
    Ok(bundle)
}

/// Translator for one language, falling back to English then to the key.
pub struct I18n {
    lang: Lang,
    bundle: Bundle,
    fallback: Bundle,
}

impl std::fmt::Debug for I18n {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("I18n").field("lang", &self.lang).finish()
    }
}

impl I18n {
    pub fn new(lang: Lang) -> Result<Self, I18nError> {
        Ok(Self {
            lang,
            bundle: build_bundle(lang)?,
            fallback: build_bundle(Lang::En)?,
        })
    }

    pub fn lang(&self) -> Lang {
        self.lang
    }

    pub fn t(&self, key: &str) -> String {
        self.t_args(key, &[])
    }

    pub fn t_args(&self, key: &str, args: &[(&str, Arg)]) -> String {
        let mut fluent_args = FluentArgs::new();
        for (name, value) in args {
            let v = match value {
                Arg::Str(s) => FluentValue::from(s.clone()),
                Arg::Num(n) => FluentValue::from(*n),
            };
            fluent_args.set(name.to_string(), v);
        }
        Self::format(&self.bundle, key, &fluent_args)
            .or_else(|| Self::format(&self.fallback, key, &fluent_args))
            .unwrap_or_else(|| key.to_owned())
    }

    fn format(bundle: &Bundle, key: &str, args: &FluentArgs<'_>) -> Option<String> {
        let pattern = bundle.get_message(key)?.value()?;
        let mut errors = Vec::new();
        let out = bundle.format_pattern(pattern, Some(args), &mut errors);
        errors.is_empty().then(|| out.into_owned())
    }
}

/// All message ids of a language.
pub fn keys(lang: Lang) -> BTreeSet<String> {
    parse_ast(lang)
        .body
        .iter()
        .filter_map(|e| match e {
            ast::Entry::Message(m) => Some(m.id.name.to_owned()),
            _ => None,
        })
        .collect()
}

fn parse_ast(lang: Lang) -> ast::Resource<&'static str> {
    match fluent_syntax::parser::parse(lang.source()) {
        Ok(r) => r,
        Err((r, _)) => r,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;
    use std::path::Path;

    fn variables_of_pattern(p: &ast::Pattern<&str>, out: &mut BTreeSet<String>) {
        for el in &p.elements {
            if let ast::PatternElement::Placeable { expression } = el {
                variables_of_expr(expression, out);
            }
        }
    }

    fn variables_of_inline(e: &ast::InlineExpression<&str>, out: &mut BTreeSet<String>) {
        match e {
            ast::InlineExpression::VariableReference { id } => {
                out.insert(id.name.to_owned());
            }
            ast::InlineExpression::Placeable { expression } => variables_of_expr(expression, out),
            _ => {}
        }
    }

    fn variables_of_expr(e: &ast::Expression<&str>, out: &mut BTreeSet<String>) {
        match e {
            ast::Expression::Inline(i) => variables_of_inline(i, out),
            ast::Expression::Select { selector, variants } => {
                variables_of_inline(selector, out);
                for v in variants {
                    variables_of_pattern(&v.value, out);
                }
            }
        }
    }

    /// id -> (attribute names, variables, has non-empty value)
    fn describe(lang: Lang) -> BTreeMap<String, (BTreeSet<String>, BTreeSet<String>, bool)> {
        let mut map = BTreeMap::new();
        for entry in &parse_ast(lang).body {
            if let ast::Entry::Message(m) = entry {
                let mut vars = BTreeSet::new();
                let mut non_empty = false;
                if let Some(p) = &m.value {
                    variables_of_pattern(p, &mut vars);
                    non_empty = !p.elements.is_empty();
                }
                let mut attrs = BTreeSet::new();
                for a in &m.attributes {
                    attrs.insert(a.id.name.to_owned());
                    variables_of_pattern(&a.value, &mut vars);
                }
                map.insert(m.id.name.to_owned(), (attrs, vars, non_empty));
            }
        }
        map
    }

    #[test]
    fn files_parse_without_errors() {
        for lang in [Lang::En, Lang::Fr] {
            let res = fluent_syntax::parser::parse(lang.source());
            assert!(res.is_ok(), "{lang:?}: {:?}", res.err().map(|(_, e)| e));
            assert!(I18n::new(lang).is_ok());
        }
    }

    #[test]
    fn same_ids_and_attributes() {
        assert_eq!(keys(Lang::En), keys(Lang::Fr));
        let (en, fr) = (describe(Lang::En), describe(Lang::Fr));
        for (id, (en_attrs, _, _)) in &en {
            assert_eq!(
                Some(en_attrs),
                fr.get(id).map(|d| &d.0),
                "attributes of {id}"
            );
        }
    }

    #[test]
    fn same_variables() {
        let (en, fr) = (describe(Lang::En), describe(Lang::Fr));
        for (id, (_, en_vars, _)) in &en {
            assert_eq!(Some(en_vars), fr.get(id).map(|d| &d.1), "variables of {id}");
        }
    }

    #[test]
    fn values_are_non_empty() {
        for lang in [Lang::En, Lang::Fr] {
            for (id, (_, _, non_empty)) in describe(lang) {
                assert!(non_empty, "{lang:?}: {id} is empty");
            }
        }
    }

    #[test]
    fn from_locale() {
        assert_eq!(Lang::from_locale("fr"), Lang::Fr);
        assert_eq!(Lang::from_locale("fr-FR"), Lang::Fr);
        assert_eq!(Lang::from_locale("fr_CA"), Lang::Fr);
        assert_eq!(Lang::from_locale("en-US"), Lang::En);
        assert_eq!(Lang::from_locale("de"), Lang::En);
        assert_eq!(Lang::from_locale(""), Lang::En);
    }

    #[test]
    fn lookup_and_fallbacks() {
        let fr = I18n::new(Lang::Fr).unwrap();
        assert_eq!(fr.lang(), Lang::Fr);
        assert_eq!(fr.t("nav-home"), "Accueil");
        assert_eq!(I18n::new(Lang::En).unwrap().t("nav-home"), "Home");
        let missing = "no-such-key";
        assert_eq!(fr.t(missing), missing);
        // Variable missing: formatting error falls back, never panics.
        assert!(!fr.t("history-count").is_empty());
    }

    #[test]
    fn plurals() {
        let one = [("count", Arg::from(1usize))];
        let three = [("count", Arg::from(3usize))];
        let en = I18n::new(Lang::En).unwrap();
        assert_eq!(en.t_args("history-count", &one), "1 dictation");
        assert_eq!(en.t_args("history-count", &three), "3 dictations");
        let fr = I18n::new(Lang::Fr).unwrap();
        assert_eq!(fr.t_args("history-count", &one), "1 dictée");
        assert_eq!(fr.t_args("history-count", &three), "3 dictées");
    }

    #[test]
    fn i18n_is_send_sync() {
        fn check<T: Send + Sync>() {}
        check::<I18n>();
    }

    #[test]
    fn used_keys_exist() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let re = regex::Regex::new(r#"\.t(?:_args)?\(\s*"([^"]+)""#).unwrap();
        let en = keys(Lang::En);
        let mut missing = Vec::new();
        let mut scanned = 0;
        for dir in ["crates", "app"] {
            for entry in walkdir::WalkDir::new(root.join(dir))
                .into_iter()
                .filter_entry(|e| e.file_name() != "target")
                .filter_map(Result::ok)
            {
                if entry.path().extension().is_none_or(|x| x != "rs") {
                    continue;
                }
                let Ok(src) = std::fs::read_to_string(entry.path()) else {
                    continue;
                };
                scanned += 1;
                for cap in re.captures_iter(&src) {
                    if !en.contains(&cap[1]) {
                        missing.push(format!("{}: {}", entry.path().display(), &cap[1]));
                    }
                }
            }
        }
        assert!(scanned > 0, "no source files scanned");
        assert!(missing.is_empty(), "unknown i18n keys: {missing:#?}");
    }
}
