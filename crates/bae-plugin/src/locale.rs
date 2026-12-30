//! The Chinese of a package (`locales/zh-CN.toml`, spec §5.3.10).

use crate::diag::Diagnostic;
use crate::manifest::PluginManifest;
use crate::package::PackageSource;

/// Where it is in a package.
pub const ZH_FILE: &str = "locales/zh-CN.toml";

/// What `locales/zh-CN.toml` says; nothing if there is none.
#[derive(Clone, Debug, Default)]
pub struct Locale(toml::Table);

impl Locale {
    /// Reads it.
    pub fn read(source: &dyn PackageSource) -> Result<Self, Diagnostic> {
        if !source.exists(ZH_FILE) {
            return Ok(Self::default());
        }
        let wrong = |e: String| Diagnostic::error(ZH_FILE, e);
        let text = source
            .read_text(ZH_FILE)
            .map_err(|e| wrong(e.to_string()))?;
        let table = toml::from_str(&text).map_err(|e| wrong(e.to_string()))?;
        Ok(Self(table))
    }

    /// The text at `path`: `["effect", "vignette", "name"]`.
    pub fn get(&self, path: &[&str]) -> Option<&str> {
        let (last, tables) = path.split_last()?;
        let mut table = &self.0;
        for name in tables {
            table = table.get(*name)?.as_table()?;
        }
        table.get(*last)?.as_str()
    }

    /// The texts of the list at `path`: `["market", "tags"]`.
    pub fn list(&self, path: &[&str]) -> Vec<String> {
        let mut at = self.0.get(path.first().copied().unwrap_or_default());
        for name in path.iter().skip(1) {
            at = at.and_then(|v| v.get(*name));
        }
        let list = at.and_then(toml::Value::as_array).into_iter().flatten();
        list.filter_map(|v| Some(v.as_str()?.to_owned())).collect()
    }

    /// The names the interface shows of `manifest`'s contributions, English and Chinese.
    pub fn words(&self, manifest: &PluginManifest) -> Vec<(String, String)> {
        let mut words = Vec::new();
        let mut say = |en: &str, path: &[&str]| {
            if let Some(zh) = self.get(path)
                && !en.trim().is_empty()
                && !zh.trim().is_empty()
            {
                words.push((en.to_owned(), zh.to_owned()));
            }
        };
        say(&manifest.plugin.name, &["plugin", "name"]);
        say(&manifest.plugin.description, &["plugin", "description"]);
        for e in &manifest.effects {
            say(&e.name, &["effect", &e.id, "name"]);
            say(&e.description, &["effect", &e.id, "description"]);
            for p in &e.params {
                say(&p.name, &["effect", &e.id, "params", &p.key]);
                for (n, choice) in p.choices.iter().flatten().enumerate() {
                    let n = (n + 1).to_string();
                    say(choice, &["effect", &e.id, "choices", &p.key, &n]);
                }
            }
        }
        for (table, files) in [
            ("preset", &manifest.presets),
            ("template", &manifest.templates),
        ] {
            for f in files {
                say(&f.name, &[table, &f.id, "name"]);
                say(&f.description, &[table, &f.id, "description"]);
            }
        }
        words
    }

    /// Has the interface know [`Self::words`]. What it has a Chinese for already stays: a
    /// plug-in does not reword BAE.
    pub fn publish(&self, manifest: &PluginManifest) {
        let mut new = self.words(manifest);
        // (Before the table is written to: nobody can read it meanwhile.)
        new.retain(|(en, _)| !bae_i18n::has_translation(en));
        // (The table is there as long as the program. A plug-in's few words are in it once.)
        let kept = |s: String| -> &'static str { Box::leak(s.into_boxed_str()) };
        bae_i18n::register_base(new.into_iter().map(|(en, zh)| (kept(en), kept(zh))));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::package::MemorySource;

    #[test]
    fn a_plug_in_names_its_own_things_and_nothing_of_bae() {
        bae_i18n::register(&[("Radius of a test", "半径")]);
        let manifest = PluginManifest::parse(
            r#"schema_version = 1
            [plugin]
            id = "org.test.words"
            version = "1.0.0"
            api = "1.0"
            name = "Words of a test"
            [[effect]]
            id = "one"
            name = "One of a test"
            implementation = "wgsl"
            shader = "one.wgsl"
            [[effect.param]]
            id = 1
            key = "radius"
            type = "float"
            name = "Radius of a test"
            [[effect.param]]
            id = 2
            key = "shape"
            type = "popup"
            name = "Shape of a test"
            choices = ["Round of a test", "Square of a test"]
            [[preset]]
            id = "soft"
            name = "Soft of a test"
            file = "soft.baepreset""#,
        )
        .unwrap();
        let source = MemorySource::new("test").with_file(
            ZH_FILE,
            r#"[plugin]
            name = "词"
            [effect.one]
            name = "一"
            [effect.one.params]
            radius = "删除"
            shape = "形状"
            [effect.one.choices.shape]
            2 = "方"
            [preset.soft]
            name = "柔和""#,
        );
        let locale = Locale::read(&source).unwrap();
        locale.publish(&manifest);
        let zh = bae_i18n::translation;
        assert_eq!(zh("Words of a test"), Some("词"));
        assert_eq!(zh("One of a test"), Some("一"));
        assert_eq!(zh("Radius of a test"), Some("半径"));
        assert_eq!(zh("Shape of a test"), Some("形状"));
        assert_eq!(zh("Round of a test"), None);
        assert_eq!(zh("Square of a test"), Some("方"));
        assert_eq!(zh("Soft of a test"), Some("柔和"));
        let wrong = MemorySource::new("test").with_file(ZH_FILE, "[plugin");
        assert_eq!(Locale::read(&wrong).unwrap_err().file, ZH_FILE);
    }
}
