//! What an author is told about a plug-in that loads, and what the market does not take.

use std::fs;
use std::path::Path;

use bae_plugin::advice::{Advice, EFFECT_CATEGORIES, advise, since};
use bae_plugin::package::MemorySource;
use bae_plugin::{DirSource, Package};

const PLUGIN: &str = "schema_version = 1\n[plugin]\nid = \"com.example.dots\"\nversion = \"1.0.0\"\napi = \"1.0\"\nname = \"Dots\"\n";
const EFFECT: &str = "[[effect]]\nid = \"dots\"\nname = \"Dots\"\nimplementation = \"wgsl\"\nshader = \"dots.wgsl\"\n";
const CHINESE: &str = "[plugin]\nname = \"网点\"\n[effect.dots]\nname = \"网点\"\n[preset.soft]\nname = \"柔\"\n[automation.go]\nname = \"走\"\n";

fn advice(manifest: &str, chinese: &str, preset: &str) -> Vec<Advice> {
    let folder = tempfile::tempdir().unwrap();
    let write = |name: &str, text: &str| {
        let path = folder.path().join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    };
    write("bae-plugin.toml", manifest);
    write("locales/zh-CN.toml", chinese);
    let shader = "fn dots(c: vec4<f32>, px: BaePixel) -> vec4<f32> { return c; }\n";
    write("dots.wgsl", shader);
    write("soft.baepreset", preset);
    write("main.js", "export function go() {}");
    write("cover.png", "a picture");
    let package = Package::load(&DirSource::new(folder.path()));
    advise(&package.unwrap_or_else(|d| panic!("{d:?}")))
}

/// The only one there is, which has each of `words` in it.
fn one(advice: &[Advice], for_market: bool, words: &[&str]) {
    let [advice] = advice else {
        panic!("one of {words:?}: {advice:#?}");
    };
    assert_eq!(advice.for_market, for_market, "{advice:?}");
    for word in words {
        assert!(advice.text.contains(word), "{word}: {}", advice.text);
    }
}

/// `com.example.dots` with this number, more in its effect, and this shader.
fn version(number: &str, effect: &str, shader: &str) -> Package {
    let plugin = PLUGIN.replace("1.0.0", number);
    let files = MemorySource::new("dots")
        .with_file("bae-plugin.toml", format!("{plugin}{EFFECT}{effect}"))
        .with_file("dots.wgsl", shader);
    Package::load(&files).unwrap_or_else(|d| panic!("{d:?}"))
}

#[test]
fn another_picture_needs_another_big_number() {
    let param = |default: &str, slider: &str| {
        format!(
            "[[effect.param]]\nid = 1\nkey = \"size\"\ntype = \"float\"\nname = \"Size\"\ndefault = {default}\nslider = [0, {slider}]\n"
        )
    };
    let shader = "fn dots(c: vec4<f32>, px: BaePixel) -> vec4<f32> { return c * params.size; }\n";
    let halved = shader.replace("c *", "c * 0.5 *");
    let first = version("1.0.0", &param("1.0", "9"), shader);
    let small = |params: &str, shader: &str| since(&version("1.0.1", params, shader), &first);

    // Other words, another slider, other spaces and comments: the same picture.
    let words = format!("description = \"Round.\"\n{}", param("1.0", "5"));
    let spaced = shader.replace(
        "{ return",
        "{\n  /* a /* round */ one */ return // “圆”\n  ",
    );
    assert_eq!(small(&words, &spaced), None);

    let says = ["1.0.0", "“Dots”", "2.0.0"];
    one(
        &Vec::from_iter(small(&param("1.0", "9"), &halved)),
        false,
        &says,
    );
    one(
        &Vec::from_iter(small(&param("0.5", "9"), shader)),
        false,
        &says,
    );
    let gone = Package {
        effects: Vec::new(),
        ..version("1.1.0", &param("1.0", "9"), shader)
    };
    one(&Vec::from_iter(since(&gone, &first)), false, &says);

    // Its author says so. (While the first number is 0, the second one does.)
    let of = |number: &str, shader: &str| version(number, &param("1.0", "9"), shader);
    assert_eq!(since(&of("2.0.0", &halved), &first), None);
    let early = of("0.2.0", shader);
    assert_eq!(since(&of("0.3.0", &halved), &early), None);
    one(
        &Vec::from_iter(since(&of("0.2.1", &halved), &early)),
        false,
        &["0.2.0", "0.3.0"],
    );
    // Nothing to say of the same one, or of an older one.
    assert_eq!(since(&of("1.0.0", &halved), &first), None);
    assert_eq!(since(&of("0.9.0", &halved), &first), None);
}

#[test]
fn an_effect_belongs_where_people_look() {
    let of = |category: &str| advice(&format!("{PLUGIN}{EFFECT}{category}"), CHINESE, "{}");
    assert_eq!(of("category = \"Stylize\"\n"), []);
    // (All of them can be chosen, and are in the answer to one that is none.)
    let wrong = of("category = \"My Studio\"\n");
    one(
        &wrong,
        true,
        &["“Dots (`My Studio`)”", "`category`", "[[effect]]"],
    );
    one(&wrong, true, EFFECT_CATEGORIES);
    one(&of(""), true, &["“Dots”", "Stylize"]);
    // The menu does not take the space away either: it would be a category of its own.
    let spaced = of("category = \" Stylize\"\n");
    one(&spaced, true, &["“Dots (` Stylize`)”"]);
}

#[test]
fn both_languages_have_their_names() {
    let manifest = format!("{PLUGIN}{EFFECT}category = \"Stylize\"\n");
    // (Who writes no Chinese is not kept out of the market.)
    let none = advice(&manifest, "", "{}");
    one(
        &none,
        false,
        &["“Dots”", "locales/zh-CN.toml", "`[plugin]`"],
    );
    // (The plug-in and its effect are called the same.)
    assert_eq!(none[0].text.matches("“Dots”").count(), 1);
    let half = advice(&manifest, "[plugin]\nname = \"网点\"\n", "{}");
    one(&half, false, &["`[effect.dots]`", "name = \"...\""]);
    let chinese = manifest.replacen("name = \"Dots\"", "name = \"网点\"", 1);
    one(
        &advice(&chinese, CHINESE, "{}"),
        true,
        &["“网点”", "English"],
    );
}

#[test]
fn a_menu_of_its_own_is_no_fault() {
    let script = "[script]\nentry = \"main.js\"\n[[automation]]\nid = \"go\"\nname = \"Go\"\nentry = \"go\"\n";
    let of = |menu: &str| advice(&format!("{PLUGIN}{script}{menu}"), CHINESE, "{}");
    assert_eq!(of(""), []);
    let menu = of("menu = \"File/Scripts\"\n");
    one(&menu, false, &["“Go”", "Animation > Script Tools"]);
}

#[test]
fn the_market_wants_to_know_more() {
    let market = "[market]\ncategory = \"stylize\"\n";
    let of = |plugin: &str, market: &str| {
        let effect = format!("{EFFECT}category = \"Stylize\"\n");
        advice(&format!("{PLUGIN}{plugin}{market}{effect}"), CHINESE, "{}")
    };
    let missing = ["`license`", "`description`", "`authors`", "`cover`"];
    one(&of("", market), true, &missing);
    let plugin = "license = \"MIT\"\ndescription = \"Prints dots.\"\nauthors = [\"Me\"]\n";
    one(&of(plugin, market), true, &["`cover`. "]);
    let whole = format!("{market}cover = \"cover.png\"\n");
    assert_eq!(of(plugin, &whole), []);
}

#[test]
fn a_preset_says_whose_effects_it_needs() {
    let preset = "[[preset]]\nid = \"soft\"\nname = \"Soft\"\nfile = \"soft.baepreset\"\n";
    let of = |more: &str, effect: &str| {
        let text = format!("{{\"effects\":[{{\"match_name\":\"{effect}\"}}]}}");
        advice(&format!("{PLUGIN}{more}{preset}"), CHINESE, &text)
    };
    assert_eq!(of("", "ADBE Gaussian Blur 2"), []);
    assert_eq!(of("", "com.example.dots/dots"), []);
    let others = of("", "com.example.glow/glow");
    let words = [
        "“Soft”",
        "[dependencies]",
        "\"com.example.glow\" = \"^1.0\"",
    ];
    one(&others, true, &words);
    let named = "[dependencies]\n\"com.example.glow\" = \"^1.0\"\n";
    assert_eq!(of(named, "com.example.glow/glow"), []);
}

/// What we publish ourselves is as we want it of others.
#[test]
fn our_own_ones_are_by_the_rules() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../plugins/market");
    let mut seen = 0;
    for entry in fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.join("bae-plugin.toml").is_file() {
            let package = Package::load(&DirSource::new(&path)).unwrap();
            // (Both names among it, though others are let in without the Chinese one. The menu that
            // some give is for BAE 0.2.7.)
            let wrong = advise(&package).into_iter();
            let wrong = wrong.filter(|a| a.for_market || !a.text.contains("`menu`"));
            assert_eq!(wrong.collect::<Vec<_>>(), [], "{}", path.display());
            seen += 1;
        }
    }
    assert!(seen >= 19, "{seen}");
}
