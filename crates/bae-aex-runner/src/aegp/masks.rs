//! The AEGP Layer Mask and Mask Outline suites, every version: the masks
//! of the effect's layer as BAE sent them with the frame.
//!
//! A mask handle is the mask's place in the layer (boxed); an outline is
//! a copy owned by the stream value that gave it (a mask stream's), so
//! the outline functions that change it change that copy, as in AE until
//! the value is set back. Changing the layer's masks themselves is not
//! done while a frame renders (AE refuses project changes then).

// SDK constants are u32 on macOS and i32 on Windows: casts are uniform.
#![allow(clippy::unnecessary_cast)]

use std::sync::Mutex;

use after_effects_sys as ae;
use bae_aex_host::ipc::{LayerDetail, LayerKind, MaskPath};

use super::{STUB_SLOTS, Stub, bad, by_name, fresh, locked, ok};
use crate::host::tree::TreeEntry;
use crate::host::{FrameCall, When, running, unsupported};

/// The running frame.
///
/// # Safety
/// Called while the plug-in runs a command.
unsafe fn frame<'a>() -> Option<&'a mut FrameCall> {
    // SAFETY: as the caller accepts.
    unsafe { running() }?.frame.as_mut()
}

/// Whether `layer` is the effect's own layer (whose masks BAE sends).
///
/// # Safety
/// `layer` is null or a layer handle the runner gave out.
unsafe fn own(frame: &FrameCall, layer: ae::AEGP_LayerH) -> bool {
    // SAFETY: as the caller accepts: layer handles are `When`s.
    unsafe { layer.cast::<When>().as_ref() }.is_some_and(|w| w.layer.id == frame.when.layer.id)
}

/// A mask handle: the mask's place among the layer's.
pub(super) fn new_mask(index: usize) -> ae::AEGP_MaskRefH {
    Box::into_raw(Box::new(index)).cast()
}

/// The mask a handle is, in the running frame.
///
/// # Safety
/// `mask` is null or from [`new_mask`], not disposed.
pub(super) unsafe fn mask<'a>(mask: ae::AEGP_MaskRefH) -> Option<(usize, &'a MaskPath)> {
    // SAFETY: as the caller accepts.
    let index = *unsafe { mask.cast::<usize>().as_ref() }?;
    // SAFETY: called in a command.
    let frame = unsafe { frame() }?;
    Some((index, frame.masks.get(index)?))
}

/// Whether the masks that come with the frame lie in the comp, which is what the effects of a
/// text or of shapes draw in: the PF suites say them so.
pub(super) fn lie_in_comp(frame: &FrameCall) -> bool {
    matches!(frame.when.layer.kind, LayerKind::Text | LayerKind::Shape)
}

/// Mask `index` of the effect's layer, `m`, where it is in the layer (AEGP's suites, AE
/// 26.2.1). `tree`: the layer's.
pub(super) fn in_layer(m: &MaskPath, tree: &[TreeEntry], index: usize) -> Option<MaskPath> {
    let masks = tree.iter().find(|e| e.match_name == *"ADBE Mask Parade")?;
    let parts = &tree[*masks.children.get(index)? as usize].children;
    let part = |name: &str| {
        let mut parts = parts.iter().map(|c| &tree[*c as usize]);
        parts.find(|e| e.match_name == *name)
    };
    let shape = part("ADBE Mask Shape")?.path.as_ref()?;
    let mut own = m.clone();
    own.vertices.clone_from(&shape.vertices);
    if let Some(e) = part("ADBE Mask Feather") {
        own.feather = [e.value[0], e.value[1]];
    }
    if let Some(e) = part("ADBE Mask Offset") {
        own.expansion = e.value[0];
    }
    Some(own)
}

/// The masks of the effect's layer where they are in the layer. (Until BAE sent its tree, which
/// it is asked for: as they came.)
pub(super) fn of_layer(frame: &mut FrameCall) -> Vec<MaskPath> {
    let mut masks = frame.masks.clone();
    if !lie_in_comp(frame) || masks.is_empty() {
        return masks;
    }
    let slot = frame.slot(frame.when.layer.id);
    let tree = slot.map_or(&[][..], crate::host::CompSlot::entries);
    if tree.is_empty() {
        frame.want_layers(LayerDetail::Trees);
        return masks;
    }
    for (i, m) in masks.iter_mut().enumerate() {
        if let Some(own) = in_layer(m, tree, i) {
            *m = own;
        }
    }
    masks
}

/// An outline handle owning a copy of `m`.
pub(super) fn new_outline(m: &MaskPath) -> ae::AEGP_MaskOutlineValH {
    Box::into_raw(Box::new(m.clone())).cast()
}

/// Frees an outline from [`new_outline`].
///
/// # Safety
/// `outline` is from [`new_outline`], freed once.
pub(super) unsafe fn free_outline(outline: ae::AEGP_MaskOutlineValH) {
    if !outline.is_null() {
        // SAFETY: as the caller accepts.
        drop(unsafe { Box::from_raw(outline.cast::<MaskPath>()) });
    }
}

/// # Safety
/// `outline` is null or from [`new_outline`], not freed.
unsafe fn outline<'a>(outline: ae::AEGP_MaskOutlineValH) -> Option<&'a mut MaskPath> {
    // SAFETY: as the caller accepts.
    unsafe { outline.cast::<MaskPath>().as_mut() }
}

/// Changing a layer's masks: AE refuses it while a frame renders (and BAE
/// sends masks only with frames).
fn no_project_change() -> ae::A_Err {
    // SAFETY: called in a command or an idle hook.
    match unsafe { running() } {
        Some(_) => locked(),
        None => bad(),
    }
}

// ---------------------------------------------------------------- layer masks

/// AEGP_GetLayerNumMasks.
unsafe extern "C" fn num_masks(layer: ae::AEGP_LayerH, count: *mut ae::A_long) -> ae::A_Err {
    // SAFETY: called in a command; `count` the plug-in's out value.
    let (Some(frame), Some(out)) = (unsafe { frame() }, unsafe { fresh(count) }) else {
        return bad();
    };
    // SAFETY: the plug-in's layer handle.
    if !unsafe { own(frame, layer) } {
        // SAFETY: layer handles are `When`s first.
        let id = unsafe { layer.cast::<When>().as_ref() }.map(|w| w.layer.id);
        return match id.and_then(|id| of(frame, id)) {
            Some(n) => {
                *out = n as ae::A_long;
                ok()
            }
            None => crate::gaps::refused(ae::A_Err_GENERIC as ae::A_Err),
        };
    }
    *out = frame.masks.len() as ae::A_long;
    ok()
}

/// How many masks the frame's layer `layer`, not the effect's own, has: from its
/// property tree (`None` until BAE has sent it: it comes with the frame drawn
/// again).
pub(super) fn of(frame: &mut crate::host::FrameCall, layer: u32) -> Option<usize> {
    let slot = frame.slot(layer)?;
    if !slot.tree.is_sent() {
        frame.want_layers(bae_aex_host::ipc::LayerDetail::Trees);
        return None;
    }
    let group = (slot.entries().iter()).find(|e| e.match_name == "ADBE Mask Parade");
    Some(group.map_or(0, |g| g.children.len()))
}

/// AEGP_GetLayerMaskByIndex.
unsafe extern "C" fn mask_by_index(
    layer: ae::AEGP_LayerH,
    index: ae::AEGP_MaskIndex,
    out: *mut ae::AEGP_MaskRefH,
) -> ae::A_Err {
    // SAFETY: called in a command; the plug-in's handle and out value.
    let (Some(frame), Some(out)) = (unsafe { frame() }, unsafe { fresh(out) }) else {
        return bad();
    };
    // SAFETY: the plug-in's layer handle.
    let own = unsafe { own(frame, layer) };
    match usize::try_from(index)
        .ok()
        .filter(|i| own && *i < frame.masks.len())
    {
        Some(i) => {
            *out = new_mask(i);
            ok()
        }
        None => bad(),
    }
}

/// AEGP_DisposeMask.
unsafe extern "C" fn dispose_mask(mask: ae::AEGP_MaskRefH) -> ae::A_Err {
    if mask.is_null() {
        return bad();
    }
    // SAFETY: mask handles are boxes from `new_mask`, disposed once.
    drop(unsafe { Box::from_raw(mask.cast::<usize>()) });
    ok()
}

/// Writes what `get` makes of mask `handle` to `out`.
///
/// # Safety
/// `handle` is null or from [`new_mask`]; `out` null or the plug-in's.
unsafe fn answer<T>(
    handle: ae::AEGP_MaskRefH,
    out: *mut T,
    get: impl FnOnce(&MaskPath) -> T,
) -> ae::A_Err {
    // SAFETY: as the caller accepts.
    match unsafe { (mask(handle), fresh(out)) } {
        (Some((_, m)), Some(out)) => {
            *out = get(m);
            ok()
        }
        _ => bad(),
    }
}

/// AEGP_GetMaskInvert.
unsafe extern "C" fn mask_invert(m: ae::AEGP_MaskRefH, out: *mut ae::A_Boolean) -> ae::A_Err {
    // SAFETY: the plug-in's handle and out value.
    unsafe { answer(m, out, |m| ae::A_Boolean::from(m.inverted)) }
}

/// AEGP_GetMaskMode.
unsafe extern "C" fn mask_mode(m: ae::AEGP_MaskRefH, out: *mut ae::PF_MaskMode) -> ae::A_Err {
    // SAFETY: the plug-in's handle and out value.
    unsafe { answer(m, out, |m| ae::PF_MaskMode::from(m.mode)) }
}

/// AEGP_GetMaskMotionBlurState: same as the layer (BAE's masks have no
/// setting of their own yet).
unsafe extern "C" fn mask_blur(m: ae::AEGP_MaskRefH, out: *mut ae::AEGP_MaskMBlur) -> ae::A_Err {
    // SAFETY: the plug-in's handle and out value.
    unsafe {
        answer(m, out, |_| {
            ae::AEGP_MaskMBlur_SAME_AS_LAYER as ae::AEGP_MaskMBlur
        })
    }
}

/// AEGP_GetMaskFeatherFalloff.
unsafe extern "C" fn mask_falloff(
    m: ae::AEGP_MaskRefH,
    out: *mut ae::AEGP_MaskFeatherFalloff,
) -> ae::A_Err {
    // SAFETY: the plug-in's handle and out value.
    unsafe {
        answer(m, out, |m| {
            if m.linear_falloff {
                ae::AEGP_MaskFeatherFalloff_LINEAR as ae::AEGP_MaskFeatherFalloff
            } else {
                ae::AEGP_MaskFeatherFalloff_SMOOTH as ae::AEGP_MaskFeatherFalloff
            }
        })
    }
}

/// AEGP_GetMaskID.
unsafe extern "C" fn mask_id(m: ae::AEGP_MaskRefH, out: *mut ae::AEGP_MaskIDVal) -> ae::A_Err {
    // SAFETY: the plug-in's handle and out value.
    unsafe { answer(m, out, |m| m.id as ae::AEGP_MaskIDVal) }
}

/// The mask setters and makers (SetMaskInvert … DuplicateMask): AE takes
/// them only outside renders, where BAE sends no masks.
unsafe extern "C" fn change_mask() -> ae::A_Err {
    no_project_change()
}

/// AEGP_GetMaskColor / GetMaskLockState / GetMaskIsRotoBezier: not sent
/// by BAE yet.
fn not_sent(what: &str) -> ae::A_Err {
    // SAFETY: called in a command.
    match unsafe { running() } {
        Some(call) => unsupported(call, what),
        None => bad(),
    }
}

unsafe extern "C" fn mask_color(_: ae::AEGP_MaskRefH, _: *mut ae::AEGP_ColorVal) -> ae::A_Err {
    not_sent("a mask's colour")
}

unsafe extern "C" fn mask_locked(_: ae::AEGP_MaskRefH, _: *mut ae::A_Boolean) -> ae::A_Err {
    not_sent("whether a mask is locked")
}

unsafe extern "C" fn mask_roto(_: ae::AEGP_MaskRefH, _: *mut ae::A_Boolean) -> ae::A_Err {
    not_sent("whether a mask is RotoBezier")
}

// ---------------------------------------------------------------- outlines

/// Segments of an outline: one per vertex when closed, else one fewer.
fn segments(m: &MaskPath) -> usize {
    match m.vertices.len() {
        0 => 0,
        n if m.closed => n,
        n => n - 1,
    }
}

/// AEGP_IsMaskOutlineOpen.
unsafe extern "C" fn is_open(o: ae::AEGP_MaskOutlineValH, open: *mut ae::A_Boolean) -> ae::A_Err {
    // SAFETY: the plug-in's outline and out value.
    match unsafe { (outline(o), fresh(open)) } {
        (Some(m), Some(out)) => {
            *out = ae::A_Boolean::from(!m.closed);
            ok()
        }
        _ => bad(),
    }
}

/// AEGP_SetMaskOutlineOpen.
unsafe extern "C" fn set_open(o: ae::AEGP_MaskOutlineValH, open: ae::A_Boolean) -> ae::A_Err {
    // SAFETY: the plug-in's outline.
    match unsafe { outline(o) } {
        Some(m) => {
            m.closed = open == 0;
            ok()
        }
        None => bad(),
    }
}

/// AEGP_GetMaskOutlineNumSegments.
unsafe extern "C" fn num_segments(
    o: ae::AEGP_MaskOutlineValH,
    count: *mut ae::A_long,
) -> ae::A_Err {
    // SAFETY: the plug-in's outline and out value.
    match unsafe { (outline(o), fresh(count)) } {
        (Some(m), Some(out)) => {
            // (One of no points, which is open, has one less: AE 26.2.1.)
            *out = match m.vertices.is_empty() && !m.closed {
                true => -1,
                false => segments(m) as ae::A_long,
            };
            ok()
        }
        _ => bad(),
    }
}

/// AEGP_GetMaskOutlineVertexInfo: points 0 to the segment count (a closed
/// outline's last is its first).
unsafe extern "C" fn vertex_info(
    o: ae::AEGP_MaskOutlineValH,
    which: ae::AEGP_VertexIndex,
    vertex: *mut ae::AEGP_MaskVertex,
) -> ae::A_Err {
    // SAFETY: the plug-in's outline and out value.
    let (Some(m), Some(out)) = (unsafe { outline(o) }, unsafe { fresh(vertex) }) else {
        return bad();
    };
    let n = m.vertices.len();
    match usize::try_from(which)
        .ok()
        .filter(|w| n > 0 && *w <= segments(m))
    {
        Some(w) => {
            let [x, y, in_x, in_y, out_x, out_y] = m.vertices[w % n];
            *out = ae::AEGP_MaskVertex {
                x,
                y,
                tan_in_x: in_x,
                tan_in_y: in_y,
                tan_out_x: out_x,
                tan_out_y: out_y,
            };
            ok()
        }
        None => bad(),
    }
}

/// AEGP_SetMaskOutlineVertexInfo.
unsafe extern "C" fn set_vertex_info(
    o: ae::AEGP_MaskOutlineValH,
    which: ae::AEGP_VertexIndex,
    vertex: *const ae::AEGP_MaskVertex,
) -> ae::A_Err {
    // SAFETY: the plug-in's outline and value.
    let (Some(m), Some(v)) = (unsafe { outline(o) }, unsafe { vertex.as_ref() }) else {
        return bad();
    };
    match usize::try_from(which)
        .ok()
        .filter(|w| *w < m.vertices.len())
    {
        Some(w) => {
            m.vertices[w] = [v.x, v.y, v.tan_in_x, v.tan_in_y, v.tan_out_x, v.tan_out_y];
            ok()
        }
        None => bad(),
    }
}

/// AEGP_CreateVertex: a vertex at `at` (a copy of its neighbour, as AE
/// makes one the plug-in then places).
unsafe extern "C" fn create_vertex(
    o: ae::AEGP_MaskOutlineValH,
    at: ae::AEGP_VertexIndex,
) -> ae::A_Err {
    // SAFETY: the plug-in's outline.
    let Some(m) = (unsafe { outline(o) }) else {
        return bad();
    };
    match usize::try_from(at).ok().filter(|a| *a <= m.vertices.len()) {
        Some(a) => {
            let like = m.vertices.get(a).or(m.vertices.last()).copied();
            m.vertices.insert(
                a,
                like.map_or([0.0; 6], |v| [v[0], v[1], 0.0, 0.0, 0.0, 0.0]),
            );
            ok()
        }
        None => bad(),
    }
}

/// AEGP_DeleteVertex.
unsafe extern "C" fn delete_vertex(
    o: ae::AEGP_MaskOutlineValH,
    at: ae::AEGP_VertexIndex,
) -> ae::A_Err {
    // SAFETY: the plug-in's outline.
    let Some(m) = (unsafe { outline(o) }) else {
        return bad();
    };
    match usize::try_from(at).ok().filter(|a| *a < m.vertices.len()) {
        Some(a) => {
            m.vertices.remove(a);
            ok()
        }
        None => bad(),
    }
}

/// AEGP_GetMaskOutlineNumFeathers.
unsafe extern "C" fn num_feathers(
    o: ae::AEGP_MaskOutlineValH,
    count: *mut ae::A_long,
) -> ae::A_Err {
    // SAFETY: the plug-in's outline and out value.
    match unsafe { (outline(o), fresh(count)) } {
        (Some(m), Some(out)) => {
            *out = m.feathers.len() as ae::A_long;
            ok()
        }
        _ => bad(),
    }
}

fn feather(f: &[f64; 7]) -> ae::AEGP_MaskFeather {
    ae::AEGP_MaskFeather {
        segment: f[0] as ae::A_long,
        segment_sF: f[1],
        radiusF: f[2],
        ui_corner_angleF: f[3] as ae::PF_FpShort,
        tensionF: f[4] as ae::PF_FpShort,
        interp: if f[5] != 0.0 {
            ae::AEGP_MaskFeatherInterp_HOLD_CW as ae::AEGP_MaskFeatherInterp
        } else {
            ae::AEGP_MaskFeatherInterp_NORMAL as ae::AEGP_MaskFeatherInterp
        },
        type_: if f[6] != 0.0 {
            ae::AEGP_MaskFeatherType_INNER as ae::AEGP_MaskFeatherType
        } else {
            ae::AEGP_MaskFeatherType_OUTER as ae::AEGP_MaskFeatherType
        },
    }
}

fn from_feather(f: &ae::AEGP_MaskFeather) -> [f64; 7] {
    [
        f64::from(f.segment),
        f.segment_sF,
        f.radiusF,
        f64::from(f.ui_corner_angleF),
        f64::from(f.tensionF),
        f64::from(u8::from(
            f.interp == ae::AEGP_MaskFeatherInterp_HOLD_CW as ae::AEGP_MaskFeatherInterp,
        )),
        f64::from(u8::from(
            f.type_ == ae::AEGP_MaskFeatherType_INNER as ae::AEGP_MaskFeatherType,
        )),
    ]
}

/// AEGP_GetMaskOutlineFeatherInfo.
unsafe extern "C" fn feather_info(
    o: ae::AEGP_MaskOutlineValH,
    which: ae::AEGP_FeatherIndex,
    out: *mut ae::AEGP_MaskFeather,
) -> ae::A_Err {
    // SAFETY: the plug-in's outline and out value.
    let (Some(m), Some(out)) = (unsafe { outline(o) }, unsafe { fresh(out) }) else {
        return bad();
    };
    match usize::try_from(which).ok().and_then(|w| m.feathers.get(w)) {
        Some(f) => {
            *out = feather(f);
            ok()
        }
        None => bad(),
    }
}

/// AEGP_SetMaskOutlineFeatherInfo.
unsafe extern "C" fn set_feather_info(
    o: ae::AEGP_MaskOutlineValH,
    which: ae::AEGP_VertexIndex,
    f: *const ae::AEGP_MaskFeather,
) -> ae::A_Err {
    // SAFETY: the plug-in's outline and value.
    let (Some(m), Some(f)) = (unsafe { outline(o) }, unsafe { f.as_ref() }) else {
        return bad();
    };
    match usize::try_from(which)
        .ok()
        .and_then(|w| m.feathers.get_mut(w))
    {
        Some(slot) => {
            *slot = from_feather(f);
            ok()
        }
        None => bad(),
    }
}

/// AEGP_CreateMaskOutlineFeather: kept in path order; its index out.
unsafe extern "C" fn create_feather(
    o: ae::AEGP_MaskOutlineValH,
    f: *const ae::AEGP_MaskFeather,
    index: *mut ae::AEGP_FeatherIndex,
) -> ae::A_Err {
    // SAFETY: the plug-in's outline, value and out value.
    let (Some(m), Some(f), Some(out)) = (unsafe { outline(o) }, unsafe { f.as_ref() }, unsafe {
        fresh(index)
    }) else {
        return bad();
    };
    let new = from_feather(f);
    let at = m
        .feathers
        .partition_point(|g| (g[0], g[1]) <= (new[0], new[1]));
    m.feathers.insert(at, new);
    *out = at as ae::AEGP_FeatherIndex;
    ok()
}

/// AEGP_DeleteMaskOutlineFeather.
unsafe extern "C" fn delete_feather(
    o: ae::AEGP_MaskOutlineValH,
    at: ae::AEGP_FeatherIndex,
) -> ae::A_Err {
    // SAFETY: the plug-in's outline.
    let Some(m) = (unsafe { outline(o) }) else {
        return bad();
    };
    match usize::try_from(at).ok().filter(|a| *a < m.feathers.len()) {
        Some(a) => {
            m.feathers.remove(a);
            ok()
        }
        None => bad(),
    }
}

// ---------------------------------------------------------------- tables

static MASK_TABLES: Mutex<Vec<(i32, &'static [Stub; STUB_SLOTS])>> = Mutex::new(Vec::new());
static OUTLINE_TABLES: Mutex<Vec<(i32, &'static [Stub; STUB_SLOTS])>> = Mutex::new(Vec::new());

/// The Layer Mask suite at `version`.
pub(super) fn mask_suite(version: i32) -> Option<*const std::ffi::c_void> {
    type M = ae::AEGP_MaskRefH;
    type E = ae::A_Err;
    type Change = unsafe extern "C" fn() -> E;
    let change = slot!(change_mask, Change);
    let given = [
        (
            "AEGP_GetLayerNumMasks",
            slot!(
                num_masks,
                unsafe extern "C" fn(ae::AEGP_LayerH, *mut ae::A_long) -> E
            ),
        ),
        (
            "AEGP_GetLayerMaskByIndex",
            slot!(
                mask_by_index,
                unsafe extern "C" fn(ae::AEGP_LayerH, ae::AEGP_MaskIndex, *mut M) -> E
            ),
        ),
        (
            "AEGP_DisposeMask",
            slot!(dispose_mask, unsafe extern "C" fn(M) -> E),
        ),
        (
            "AEGP_GetMaskInvert",
            slot!(
                mask_invert,
                unsafe extern "C" fn(M, *mut ae::A_Boolean) -> E
            ),
        ),
        (
            "AEGP_GetMaskMode",
            slot!(
                mask_mode,
                unsafe extern "C" fn(M, *mut ae::PF_MaskMode) -> E
            ),
        ),
        (
            "AEGP_GetMaskMotionBlurState",
            slot!(
                mask_blur,
                unsafe extern "C" fn(M, *mut ae::AEGP_MaskMBlur) -> E
            ),
        ),
        (
            "AEGP_GetMaskFeatherFalloff",
            slot!(
                mask_falloff,
                unsafe extern "C" fn(M, *mut ae::AEGP_MaskFeatherFalloff) -> E
            ),
        ),
        (
            "AEGP_GetMaskID",
            slot!(
                mask_id,
                unsafe extern "C" fn(M, *mut ae::AEGP_MaskIDVal) -> E
            ),
        ),
        (
            "AEGP_GetMaskColor",
            slot!(
                mask_color,
                unsafe extern "C" fn(M, *mut ae::AEGP_ColorVal) -> E
            ),
        ),
        (
            "AEGP_GetMaskLockState",
            slot!(
                mask_locked,
                unsafe extern "C" fn(M, *mut ae::A_Boolean) -> E
            ),
        ),
        (
            "AEGP_GetMaskIsRotoBezier",
            slot!(mask_roto, unsafe extern "C" fn(M, *mut ae::A_Boolean) -> E),
        ),
        ("AEGP_SetMaskInvert", change),
        ("AEGP_SetMaskMode", change),
        ("AEGP_SetMaskMotionBlurState", change),
        ("AEGP_SetMaskFeatherFalloff", change),
        ("AEGP_CreateNewMask", change),
        ("AEGP_DeleteMaskFromLayer", change),
        ("AEGP_SetMaskColor", change),
        ("AEGP_SetMaskLockState", change),
        ("AEGP_SetMaskIsRotoBezier", change),
        ("AEGP_DuplicateMask", change),
    ];
    by_name(ae::kAEGPMaskSuite, version, &given, &MASK_TABLES)
}

/// The Mask Outline suite at `version`.
pub(super) fn outline_suite(version: i32) -> Option<*const std::ffi::c_void> {
    type O = ae::AEGP_MaskOutlineValH;
    type E = ae::A_Err;
    let given = [
        (
            "AEGP_IsMaskOutlineOpen",
            slot!(is_open, unsafe extern "C" fn(O, *mut ae::A_Boolean) -> E),
        ),
        (
            "AEGP_SetMaskOutlineOpen",
            slot!(set_open, unsafe extern "C" fn(O, ae::A_Boolean) -> E),
        ),
        (
            "AEGP_GetMaskOutlineNumSegments",
            slot!(num_segments, unsafe extern "C" fn(O, *mut ae::A_long) -> E),
        ),
        (
            "AEGP_GetMaskOutlineVertexInfo",
            slot!(
                vertex_info,
                unsafe extern "C" fn(O, ae::AEGP_VertexIndex, *mut ae::AEGP_MaskVertex) -> E
            ),
        ),
        (
            "AEGP_SetMaskOutlineVertexInfo",
            slot!(
                set_vertex_info,
                unsafe extern "C" fn(O, ae::AEGP_VertexIndex, *const ae::AEGP_MaskVertex) -> E
            ),
        ),
        (
            "AEGP_CreateVertex",
            slot!(
                create_vertex,
                unsafe extern "C" fn(O, ae::AEGP_VertexIndex) -> E
            ),
        ),
        (
            "AEGP_DeleteVertex",
            slot!(
                delete_vertex,
                unsafe extern "C" fn(O, ae::AEGP_VertexIndex) -> E
            ),
        ),
        (
            "AEGP_GetMaskOutlineNumFeathers",
            slot!(num_feathers, unsafe extern "C" fn(O, *mut ae::A_long) -> E),
        ),
        (
            "AEGP_GetMaskOutlineFeatherInfo",
            slot!(
                feather_info,
                unsafe extern "C" fn(O, ae::AEGP_FeatherIndex, *mut ae::AEGP_MaskFeather) -> E
            ),
        ),
        (
            "AEGP_SetMaskOutlineFeatherInfo",
            slot!(
                set_feather_info,
                unsafe extern "C" fn(O, ae::AEGP_VertexIndex, *const ae::AEGP_MaskFeather) -> E
            ),
        ),
        (
            "AEGP_CreateMaskOutlineFeather",
            slot!(
                create_feather,
                unsafe extern "C" fn(
                    O,
                    *const ae::AEGP_MaskFeather,
                    *mut ae::AEGP_FeatherIndex,
                ) -> E
            ),
        ),
        (
            "AEGP_DeleteMaskOutlineFeather",
            slot!(
                delete_feather,
                unsafe extern "C" fn(O, ae::AEGP_FeatherIndex) -> E
            ),
        ),
    ];
    by_name(ae::kAEGPMaskOutlineSuite, version, &given, &OUTLINE_TABLES)
}

#[cfg(test)]
mod tests {
    use bae_aex_host::ipc::{CompLayer, Depth, IDENTITY, StreamGroup, StreamKind, StreamNode};

    use super::*;
    use crate::host::{Call, World};

    fn part(name: &str, kind: StreamKind, value: [f64; 4]) -> StreamNode {
        StreamNode {
            match_name: name.into(),
            kind,
            value,
            ..StreamNode::default()
        }
    }

    fn group(name: &str, group: StreamGroup, children: Vec<StreamNode>) -> StreamNode {
        StreamNode {
            match_name: name.into(),
            group,
            children,
            ..StreamNode::default()
        }
    }

    /// Shapes with a mask around the middle of the comp: the frame has it where that is seen
    /// (the PF suites say it so), AEGP's suites where it is in the layer, whose middle is its
    /// origin. BAE is asked for the layer's tree when it did not come.
    #[test]
    fn a_mask_of_shapes_is_told_where_it_is_in_the_layer() {
        let at = |x: f64, y: f64| MaskPath {
            id: 1,
            name: "Mask 1".into(),
            closed: true,
            inverted: false,
            mode: 1,
            vertices: vec![[x, y, 0.0, 1.0, 0.0, 0.0]],
            opacity: 80.0,
            feather: [4.0, 4.0],
            expansion: 6.0,
            linear_falloff: false,
            feathers: Vec::new(),
        };
        let mut path = part("ADBE Mask Shape", StreamKind::Path, [0.0; 4]);
        path.path = Some(at(-60.0, -40.0));
        let mask = vec![
            path,
            part("ADBE Mask Feather", StreamKind::TwoD, [2.0, 2.0, 0.0, 0.0]),
            part("ADBE Mask Offset", StreamKind::OneD, [3.0, 0.0, 0.0, 0.0]),
        ];
        let mask = group("ADBE Mask Atom", StreamGroup::Named, mask);
        let masks = group("ADBE Mask Parade", StreamGroup::Indexed, vec![mask]);
        let root = group("ADBE Vector Layer", StreamGroup::Named, vec![masks]);
        let layer = |tree: Option<StreamNode>| CompLayer {
            id: 1,
            start: 0.0,
            in_point: 0.0,
            out_point: 5.0,
            stretch: 1.0,
            adjustment: false,
            three_d: false,
            kind: LayerKind::Shape,
            to_world: Some(IDENTITY),
            effects: Vec::new(),
            streams: Vec::new(),
            facts: None,
            tree: tree.map(std::sync::Arc::new),
            text_outlines: Vec::new(),
            nested: None,
            definitions: Vec::new(),
            keys: None,
        };
        let mut when = crate::host::tests::still_frame();
        for (kind, tree, x, wanted) in [
            (LayerKind::Shape, Some(root), -60.0, None),
            (LayerKind::Shape, None, 100.0, Some(LayerDetail::Trees)),
            // (One of a solid is in the layer anyway.)
            (LayerKind::Av, None, 100.0, None),
        ] {
            when.layer.kind = kind;
            let mut pixels = [0u8; 32];
            let mut input = World {
                width: 4,
                height: 2,
                depth: Depth::Eight,
                origin: [0, 0],
                pixels: &mut pixels,
            };
            Call::running_frame(when, &mut input, &mut [], &[layer(tree)], true, |call| {
                let frame = call.frame.as_mut().unwrap();
                frame.masks = vec![at(100.0, 50.0)];
                let told = of_layer(frame);
                assert_eq!(told[0].vertices[0][0], x);
                assert_eq!(told[0].opacity, 80.0);
                let own = x < 0.0;
                assert_eq!(told[0].feather[0], if own { 2.0 } else { 4.0 });
                assert_eq!(told[0].expansion, if own { 3.0 } else { 6.0 });
                assert_eq!(frame.layers_wanted.take(), wanted);
                assert_eq!(frame.masks[0].vertices[0][0], 100.0);
            });
        }
    }
}
