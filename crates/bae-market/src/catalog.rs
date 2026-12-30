//! The catalog: which plug-ins there are, who made them and which file is which version.
//!
//! It is one text file that can be served from anywhere: a signed statement of its size and
//! SHA-256 ([`bae_update::signature`]), and then the JSON it is about. The statement has the
//! catalog's number, too, so an old one cannot be passed off as new.

use std::collections::BTreeMap;

use bae_i18n::Lang;
use bae_model::ColdSort as _;
use bae_update::signature::{Statement, to_hex};
use serde::{Deserialize, Serialize};
use sha2::{Digest as _, Sha256};

use crate::{Level, Problem, Repository};

/// What the statement is about, so that no other signature of ours fits.
pub const PRODUCT: &str = "BAE-MARKET";
pub const FILE: &str = "catalog.json";
/// The number of this format. A catalog of a later one is not read.
pub const FORMAT: u32 = 1;

/// A text in the languages BAE has.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Words {
    pub en: String,
    #[serde(rename = "zh-CN", default, skip_serializing_if = "Option::is_none")]
    pub zh: Option<String>,
}

impl Words {
    pub fn new(en: &str, zh: Option<&str>) -> Self {
        Self {
            en: en.to_owned(),
            zh: zh.map(str::to_owned),
        }
    }

    /// In the user's language.
    pub fn get(&self) -> &str {
        match (bae_i18n::lang(), &self.zh) {
            (Lang::Zh, Some(zh)) => zh,
            _ => &self.en,
        }
    }

    fn has(&self, word: &str) -> bool {
        let has = |s: &str| s.to_lowercase().contains(word);
        has(&self.en) || self.zh.as_deref().is_some_and(has)
    }

    pub fn is_empty(&self) -> bool {
        self.en.is_empty()
    }
}

/// What a plug-in mainly is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Effect,
    Preset,
    Template,
    Script,
}

/// Somebody who makes plug-ins.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Author {
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
}

/// A file somewhere on the net. Where it comes from does not matter: it is looked at.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Remote {
    /// With `https://`, or relative to the catalog.
    pub url: String,
    pub size: u64,
    pub sha256: String,
}

/// A version of a plug-in.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Release {
    pub version: semver::Version,
    /// `2026-12-28`.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub published: String,
    /// Which BAE it needs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bae: Option<semver::VersionReq>,
    /// Only for these systems.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub platforms: Vec<String>,
    pub package: Remote,
    /// [`crate::Staged::fingerprint`].
    pub fingerprint: String,
    pub level: Level,
    /// The keys of what it asks for ([`crate::Grant`]).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub permissions: Vec<String>,
    #[serde(default, skip_serializing_if = "Words::is_empty")]
    pub changes: Words,
    /// Who looked at it before it was listed. (Its author does not say.)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub review: Option<Review>,
}

/// How a version was looked at.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Review {
    /// Somebody read it, its source if it has one.
    Person,
    /// It passed the checks. Only what carries no code is listed that way.
    Machine,
    /// Whatever a later BAE knows.
    #[serde(other)]
    Other,
}

impl Release {
    /// Whether this BAE on this computer can have it.
    pub fn fits(&self) -> bool {
        let version = semver::Version::parse(bae_platform::VERSION).expect("BAE's own version");
        let here = bae_plugin::id::current_platform();
        self.level != Level::Native
            && self
                .bae
                .as_ref()
                .is_none_or(|needs| needs.matches(&version))
            && (self.platforms.is_empty()
                || here.is_some_and(|here| self.platforms.iter().any(|p| p == here)))
    }
}

/// A plug-in in the catalog.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Listing {
    pub id: String,
    pub kind: Kind,
    pub name: Words,
    pub summary: Words,
    #[serde(default, skip_serializing_if = "Words::is_empty")]
    pub about: Words,
    pub author: Author,
    /// SPDX.
    pub license: String,
    /// Where its source is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repository: Option<String>,
    /// One of `bae_plugin::manifest::MARKET_CATEGORIES`.
    pub category: String,
    /// More words it is found by, of both languages.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cover: Option<Remote>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub screenshots: Vec<Remote>,
    /// Its new versions are taken from the releases of this repository.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub follow: Option<Repository>,
    /// The newest first.
    pub versions: Vec<Release>,
}

impl Listing {
    /// The newest version for this BAE.
    pub fn newest(&self) -> Option<&Release> {
        (self.versions.iter().filter(|r| r.fits())).max_by(|a, b| a.version.cmp(&b.version))
    }

    /// How well it is what `words` look for: 0 not at all.
    fn found_by(&self, words: &[String]) -> u32 {
        let mut score = 0;
        for word in words {
            let tag = |t: &String| t.to_lowercase().contains(word);
            score += match () {
                () if self.name.has(word) => 8,
                () if self.tags.iter().any(tag) || self.id.contains(word) => 4,
                () if self.summary.has(word) || self.author.name.to_lowercase().contains(word) => 2,
                () if self.about.has(word) => 1,
                () => return 0,
            };
        }
        score.max(1)
    }
}

/// Plug-ins that turned out to do harm: nobody can install them, and where they are they are
/// not loaded any more.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Withdrawn {
    /// Every version if there is none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub versions: Option<semver::VersionReq>,
    pub why: Words,
}

impl Withdrawn {
    pub fn is(&self, version: &semver::Version) -> bool {
        self.versions.as_ref().is_none_or(|v| v.matches(version))
    }
}

/// All of it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Catalog {
    pub format: u32,
    /// Goes up with every one that is published.
    pub number: u64,
    /// When: `2026-12-28`.
    pub published: String,
    pub plugins: Vec<Listing>,
    /// By the id of a plug-in, or by a whole repository ([`Repository::key`]).
    pub withdrawn: BTreeMap<String, Withdrawn>,
}

#[derive(Deserialize)]
struct Raw {
    format: u32,
    number: u64,
    published: String,
    plugins: Vec<serde_json::Value>,
    #[serde(default)]
    withdrawn: BTreeMap<String, Withdrawn>,
}

impl Catalog {
    /// The catalog in `text`, if one of `keys` signed it.
    pub fn read(text: &str, keys: &[[u8; 32]]) -> Result<Self, Problem> {
        const MARK: &str = "\ned25519 ";
        let end = text.find(MARK).map(|at| at + MARK.len());
        let end = end.and_then(|at| Some(at + text[at..].find('\n')? + 1));
        let (signed, json) = text.split_at(end.ok_or(Problem::NotSigned)?);
        let statement = Statement::read(signed, keys).ok_or(Problem::NotSigned)?;
        let is = (json.len() as u64, to_hex(&Sha256::digest(json)));
        if (statement.product.as_str(), statement.file.as_str()) != (PRODUCT, FILE)
            || is != (statement.size, statement.sha256)
        {
            return Err(Problem::NotSigned);
        }
        let catalog = Self::parse(json)?;
        // (The number that was signed is the one that counts.)
        match statement.version == catalog.number.to_string() {
            true => Ok(catalog),
            false => Err(Problem::NotSigned),
        }
    }

    /// The JSON alone.
    pub fn parse(json: &str) -> Result<Self, Problem> {
        let wrong = |e: serde_json::Error| Problem::Catalog(e.to_string());
        let raw: Raw = crate::from_json(json.as_bytes()).map_err(wrong)?;
        if raw.format != FORMAT {
            return Err(Problem::NewerCatalog);
        }
        // (One of a kind this BAE does not know yet is not there for it, the others are.)
        let plugins = raw.plugins.into_iter().filter_map(|listing| {
            let id = listing["id"].as_str().unwrap_or("?").to_owned();
            let read = serde_json::from_value::<Listing>(listing);
            read.inspect_err(|e| tracing::info!("market: {id} is passed over: {e}"))
                .ok()
        });
        Ok(Self {
            format: raw.format,
            number: raw.number,
            published: raw.published,
            plugins: plugins.collect(),
            withdrawn: raw.withdrawn,
        })
    }

    pub fn get(&self, id: &str) -> Option<&Listing> {
        self.plugins.iter().find(|p| p.id == id)
    }

    /// Whether the plug-in `id` of this repository is in the market.
    pub fn has_from(&self, id: &str, repository: &Repository) -> bool {
        self.get(id)
            .is_some_and(|p| p.follow.as_ref() == Some(repository))
    }

    /// Why nobody is to have this version of `id` any more, by its id or by the `repository` it
    /// came from.
    pub fn stopped(
        &self,
        id: &str,
        version: &semver::Version,
        repository: Option<&Repository>,
    ) -> Option<&Withdrawn> {
        let by_id = self.withdrawn.get(id);
        let by_repository = repository.and_then(|r| self.withdrawn.get(&r.key()));
        (by_id.into_iter().chain(by_repository)).find(|w| w.is(version))
    }

    /// Those this BAE can have that `text` is about, the best first; all by name if it is empty.
    /// With a `category` only those in it.
    pub fn search(&self, text: &str, category: Option<&str>) -> Vec<&Listing> {
        let words: Vec<String> = text.split_whitespace().map(str::to_lowercase).collect();
        let mut found: Vec<_> = (self.plugins.iter())
            .filter(|p| category.is_none_or(|c| p.category == c))
            .filter(|p| p.newest().is_some())
            .map(|p| (p.found_by(&words), p))
            .filter(|(score, _)| *score > 0)
            .collect();
        found.cold_sort_by(|(a, p), (b, q)| b.cmp(a).then_with(|| p.name.get().cmp(q.name.get())));
        found.into_iter().map(|(_, p)| p).collect()
    }
}

/// `json` as it is published: with `statement`'s text and signature before it.
#[doc(hidden)]
pub fn sign(json: &str, number: u64, seed: [u8; 32]) -> String {
    let statement = Statement {
        product: PRODUCT.into(),
        version: number.to_string(),
        file: FILE.into(),
        size: json.len() as u64,
        sha256: to_hex(&Sha256::digest(json)),
    };
    statement.sign(seed) + json
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use bae_update::signature::public_key;

    pub(crate) fn listing(id: &str, en: &str, zh: &str, versions: &[&str]) -> serde_json::Value {
        let versions: Vec<_> = versions
            .iter()
            .map(|v| {
                serde_json::json!({
                    "version": v, "published": "2026-12-28", "level": "content", "fingerprint": "f",
                    "package": {"url": format!("{id}-{v}.baeplugin"), "size": 1, "sha256": "00"},
                })
            })
            .collect();
        serde_json::json!({
            "id": id, "kind": "effect", "name": {"en": en, "zh-CN": zh},
            "summary": {"en": "Something for the picture."}, "author": {"name": "BAE"},
            "license": "Apache-2.0", "category": "stylize", "tags": ["print", "印刷"], "versions": versions,
        })
    }

    fn catalog(number: u64) -> String {
        serde_json::json!({
            "format": 1, "number": number, "published": "2026-12-28",
            "plugins": [
                listing("org.test.dots", "Halftone", "半调网点", &["1.1.0", "1.0.0"]),
                listing("org.test.lines", "Crosshatch", "素描排线", &["1.0.0"]),
                {"id": "org.test.later", "kind": "hologram"},
            ],
            "withdrawn": {"org.test.bad": {"versions": "<2", "why": {"en": "It deletes files."}}},
            "new": "of a later BAE",
        })
        .to_string()
    }

    #[test]
    fn a_catalog_is_read_only_as_it_was_signed() {
        let (ours, other) = ([7; 32], [8; 32]);
        let keys = [public_key(ours)];
        let text = sign(&catalog(3), 3, ours);
        let read = Catalog::read(&text, &keys).unwrap();
        assert_eq!((read.number, read.plugins.len()), (3, 2));
        let no = |text: &str| assert_eq!(Catalog::read(text, &keys), Err(Problem::NotSigned));
        no(&sign(&catalog(3), 3, other));
        no(&text.replace("Halftone", "Halftune"));
        no(&text.replace("BAE-MARKET", "BAE"));
        no(&catalog(3));
        no("");
        // An old one with the number of a new one, whoever put it there.
        no(&sign(&catalog(3), 4, ours));
    }

    #[test]
    fn it_is_searched_in_both_languages() {
        let catalog = Catalog::parse(&catalog(1)).unwrap();
        let ids = |text: &str, category: Option<&str>| -> Vec<&str> {
            let found = catalog.search(text, category);
            found.iter().map(|p| p.id.as_str()).collect()
        };
        assert_eq!(ids("half", None), ["org.test.dots"]);
        assert_eq!(ids("排线", None), ["org.test.lines"]);
        assert_eq!(ids("印刷 网点", None), ["org.test.dots"]);
        assert_eq!(ids("", None), ["org.test.lines", "org.test.dots"]);
        assert_eq!(ids("PRINT", Some("stylize")).len(), 2);
        assert!(ids("", Some("text")).is_empty() && ids("nothing", None).is_empty());
        let dots = catalog.get("org.test.dots").unwrap();
        assert_eq!(
            dots.newest().unwrap().version,
            semver::Version::new(1, 1, 0)
        );
        let bad = &catalog.withdrawn["org.test.bad"];
        assert!(bad.is(&semver::Version::new(1, 9, 0)) && !bad.is(&semver::Version::new(2, 0, 0)));
    }

    #[test]
    fn what_is_not_for_this_bae_is_not_offered() {
        let mut one = listing("org.test.one", "One", "一", &["2.0.0", "1.0.0"]);
        one["versions"][0]["bae"] = ">=99".into();
        let mut native = listing("org.test.two", "Two", "二", &["1.0.0"]);
        native["versions"][0]["level"] = "native".into();
        let mut phone = listing("org.test.three", "Three", "三", &["1.0.0"]);
        phone["versions"][0]["platforms"] = serde_json::json!(["ios-aarch64"]);
        let json = serde_json::json!({"format": 1, "number": 1, "published": "", "plugins": [one, native, phone]});
        let catalog = Catalog::parse(&json.to_string()).unwrap();
        let found = catalog.search("", None);
        assert_eq!(found.len(), 1);
        assert_eq!(
            found[0].newest().unwrap().version,
            semver::Version::new(1, 0, 0)
        );
        let later = json.to_string().replace("\"format\":1", "\"format\":2");
        assert_eq!(Catalog::parse(&later), Err(Problem::NewerCatalog));
    }
}
