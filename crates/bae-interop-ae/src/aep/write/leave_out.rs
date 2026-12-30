//! A project without what no `.aep` can have of it (`super::unwritable`
//! lists it), for a user who saves it all the same.

use super::definitions::Definitions;
use super::effects::EffectDefs;
use super::{check, essential, layer_styles, name, string};
use crate::Interchange;
use bae_model::PrimTree;
use bae_model::effect::param_id;

/// `doc` with all that [`super::unwritable`] lists left out: layers of a kind
/// AE has not, effects BAE cannot write, single parameters where only they are
/// in the way.
pub fn without_unwritable(doc: &Interchange, defs: &dyn EffectDefs) -> Interchange {
    let defs = Definitions::new(doc, defs);
    let mut out = doc.clone();
    for t in &mut out.prims {
        match t.name.as_str() {
            "project" => {
                if crate::aep::color::written(Some(t)).is_none() {
                    t.spec.attrs.remove("working_space");
                }
                let attrs = &mut t.spec.attrs;
                attrs.retain(|k, _| k != "ae:workingGamma" || !check::odd_gamma(doc));
            }
            "comps" => {
                t.children.iter_mut().for_each(|c| comp(c, &defs));
                // (What a comp publishes can be in another one.)
                let known = |c| essential::known_entries(c, &t.children, &defs);
                let known: Vec<_> = t.children.iter().map(known).collect();
                for (c, known) in t.children.iter_mut().zip(known) {
                    published(c, &known);
                }
            }
            _ => {}
        }
    }
    out
}

/// `now` with each effect whose changes BAE cannot write as it is in `before`, the project as
/// its file has it: with that, and with all After Effects keeps in it (a Roto Brush's strokes),
/// it stays there. And where each is (its comp and layer) and its name; `None`: there is none.
pub fn unwritable_as_before(
    before: &Interchange,
    now: &Interchange,
    defs: &dyn EffectDefs,
) -> Option<(Interchange, Vec<(String, String)>)> {
    fn child<'a>(of: Option<&'a [PrimTree]>, name: &str) -> Option<&'a [PrimTree]> {
        let child = of?.iter().find(|t| t.name == name)?;
        Some(&child.children)
    }
    let is = Definitions::new(now, defs);
    let writable = |effect: &PrimTree| {
        check::parameters_left_out(effect, &is.of(effect)).is_ok_and(|left| left.is_empty())
    };
    let mut out = now.clone();
    let mut stayed = Vec::new();
    let were = child(Some(&before.prims), "comps");
    let comps = out.prims.iter_mut().filter(|t| t.name == "comps");
    for comp in comps.flat_map(|t| &mut t.children) {
        let were = child(child(were, &comp.name), "layers");
        let comp_name = name(comp).to_owned();
        let layers = comp.children.iter_mut().filter(|t| t.name == "layers");
        for layer in layers.flat_map(|t| &mut t.children) {
            let were = child(child(were, &layer.name), "effects");
            let place = format!("{comp_name} › {}", name(layer));
            let effects = layer.children.iter_mut().filter(|t| t.name == "effects");
            for effect in effects.flat_map(|t| &mut t.children) {
                let was = were.and_then(|all| all.iter().find(|t| t.name == effect.name));
                let Some(was) = was.filter(|was| *was != effect && !writable(effect)) else {
                    continue;
                };
                stayed.push((place.clone(), name(effect).to_owned()));
                // Its name, its switch and its mask can go in all the same.
                let mut settings = effect.clone();
                let own = |k: &bae_model::AttrName| param_id(k).is_some();
                settings.spec.attrs.retain(|k, _| !own(k));
                let theirs = was.spec.attrs.iter().filter(|(k, _)| own(k));
                (settings.spec.attrs).extend(theirs.map(|(k, a)| (k.clone(), a.clone())));
                settings.children.clone_from(&was.children);
                *effect = match writable(&settings) {
                    true => settings,
                    false => was.clone(),
                };
            }
        }
    }
    (!stayed.is_empty()).then_some((out, stayed))
}

fn comp(t: &mut PrimTree, defs: &Definitions<'_>) {
    for list in t.children.iter_mut().filter(|c| c.name == "layers") {
        list.children
            .retain(|l| check::known_kind(string(l, "kind").unwrap_or("solid")));
        for layer in &mut list.children {
            self::layer(layer, defs);
        }
    }
}

/// The comp `t` with only the `known` entries of its Essential Graphics.
fn published(t: &mut PrimTree, known: &[String]) {
    fn keep(list: &mut Vec<PrimTree>, known: &[String]) {
        let property = |e: &PrimTree| {
            let ty = e.spec.prim_type.as_ref();
            ty.is_some_and(|t| t.as_str() == "EssentialProperty")
        };
        list.retain(|e| !property(e) || known.contains(&e.name));
        for e in list {
            keep(&mut e.children, known);
        }
    }
    for list in t.children.iter_mut().filter(|c| c.name == "essential") {
        keep(&mut list.children, known);
    }
}

fn layer(t: &mut PrimTree, defs: &Definitions<'_>) {
    t.spec
        .attrs
        .retain(|k, _| !check::kept_styles(k) || check::pattern_overlay(k));
    let of_psd = defs.is_of_psd(t);
    t.children.retain(|g| !check::unknown_content(g));
    for g in &mut t.children {
        if g.name == bae_model::layer_styles::PRIM {
            for (.., id) in layer_styles::not_written(g, of_psd) {
                g.spec.attrs.remove(&bae_model::effect::param_attr(id));
            }
        }
        if g.name == "effects" {
            g.children.retain_mut(|e| effect(e, defs));
        }
    }
}

/// `t` without the parameters that cannot be written; whether the rest can.
fn effect(t: &mut PrimTree, defs: &Definitions<'_>) -> bool {
    let Ok(ids) = check::parameters_left_out(t, &defs.of(t)) else {
        return false;
    };
    for id in ids {
        t.spec.attrs.remove(&bae_model::effect::param_attr(id));
    }
    true
}
