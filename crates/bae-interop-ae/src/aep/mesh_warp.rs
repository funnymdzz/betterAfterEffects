//! Mesh Warp's Distortion Mesh (`ADBE MESH WARP-0004`): BAE has the grid of it in the
//! parameter and After Effects' own data beside it ([`bae_model::effect::mesh`]).

pub(super) use bae_model::effect::mesh::MESHES;
use bae_model::effect::mesh::Mesh;
use bae_model::effect::param_attr;
use bae_model::{PrimTree, Value};
use std::borrow::Cow;
use std::collections::HashMap;

pub(super) const EFFECT: &str = "ADBE MESH WARP";
pub(super) const PARAM: &str = "ADBE MESH WARP-0004";
const ROWS: u32 = 1;
const COLUMNS: u32 = 2;
const MESH: u32 = 4;

/// The grid BAE draws of AE's mesh `data`; `None` when it is not one.
pub(super) fn grid(data: &[u8]) -> Option<Value> {
    Some(Value::Bytes(Mesh::read(data)?.grid().into()))
}

/// What [`MESHES`] has of a file's `blocks`, one for each keyframe: each mesh once.
pub(super) fn meshes(blocks: &[&[u8]]) -> Value {
    let mut seen = std::collections::HashSet::new();
    let each = blocks.iter().filter(|d| seen.insert(**d));
    let data = each.copied().collect::<Vec<_>>().concat();
    Value::Bytes(data.into())
}

/// Mesh Warp's `effect` with its meshes as AE's, of as many rows and columns as
/// the effect says: those its grids were made of, else some with the grids' shape.
pub(super) fn as_ae_keeps(effect: &PrimTree) -> Cow<'_, PrimTree> {
    let key = param_attr(MESH);
    if !effect.spec.attrs.contains_key(&key) {
        return Cow::Borrowed(effect);
    }
    let count = |id: u32| {
        let a = effect.spec.attrs.get(&param_attr(id));
        let v = a.and_then(|a| a.value.as_ref()?.as_f64());
        v.unwrap_or(7.0).round() as usize
    };
    let cells = [count(COLUMNS), count(ROWS)];
    let kept = effect.spec.attrs.get(MESHES).and_then(|a| a.value.as_ref());
    let kept = match kept {
        Some(Value::Bytes(b)) => Mesh::all(b),
        _ => Vec::new(),
    };
    let kept: HashMap<Vec<u8>, Mesh> = kept.into_iter().map(|m| (m.grid(), m)).collect();
    let mut out = effect.clone();
    if let Some(a) = out.spec.attrs.get_mut(&key) {
        let keys = a.keyframes.values_mut().map(|k| &mut k.value);
        for value in a.value.iter_mut().chain(keys) {
            let Value::Bytes(grid) = value else { continue };
            if let Some(mesh) = kept.get(&grid[..]) {
                *grid = mesh.data().into();
            } else if let Some(mesh) = Mesh::through_grid(grid, cells) {
                *grid = mesh.data().into();
            }
        }
    }
    Cow::Owned(out)
}

/// Whether `data` is a mesh as AE keeps it.
pub(super) fn is_aes(data: &[u8]) -> bool {
    Mesh::read(data).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;
    use bae_model::{AttrSpec, PrimSpec};

    /// AE's own mesh is written as long as nobody changed its grid, else one of the grid.
    #[test]
    fn aes_mesh_is_written_while_its_grid_is_there() {
        let mut aes = Mesh::still([7, 7]);
        aes.vertices[27][0] = [0.5, 0.4375];
        let bytes = |b: &[u8]| AttrSpec::with_value(Value::Bytes(b.to_vec().into()));
        let mut effect = PrimTree {
            name: "Mesh".into(),
            spec: PrimSpec::default(),
            children: Vec::new(),
        };
        let two = [&Mesh::still([7, 7]).data()[..], &aes.data()];
        let kept = AttrSpec::with_value(meshes(&[two[0], two[1], two[0]]));
        assert_eq!(kept, bytes(&two.concat()));
        effect.spec.attrs.insert(MESHES.into(), kept);
        let mut written = |grid: &[u8]| {
            let key = param_attr(MESH);
            effect.spec.attrs.insert(key.as_str().into(), bytes(grid));
            let out = as_ae_keeps(&effect);
            match out.spec.attrs[&key].value.clone() {
                Some(Value::Bytes(b)) => Mesh::read(&b).unwrap(),
                other => panic!("{other:?}"),
            }
        };
        let mut grid = aes.grid();
        assert_eq!(written(&grid), aes);
        grid[2..6].copy_from_slice(&0.01_f32.to_le_bytes());
        let anew = written(&grid);
        assert_eq!(anew.size, [8, 8]);
        assert!((anew.vertices[0][0][0] - 0.01).abs() < 1e-6 && anew != aes);
    }
}
