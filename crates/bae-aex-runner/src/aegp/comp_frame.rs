//! A whole comp's frame in idle time (AEGP Render Options, AEGP_RenderAndCheckoutFrame): BAE
//! draws it as `saveFrameToPng` does, into a file for this process, and the plug-in gets the
//! picture as a world. (FX Console's camera asks for one.)

use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, Ordering};

use after_effects_sys as ae;

use super::render::{Receipt, format_of, world_from};
use super::script::item_id;
use super::{STUB_SLOTS, Stub, bad, by_name, draws, fresh, idle, locked, ok};

/// What a render options handle holds.
#[derive(Clone, Copy)]
struct Options {
    /// The comp's item id.
    item: u32,
    time: ae::A_Time,
    step: ae::A_Time,
    field: ae::PF_Field,
    world: ae::AEGP_WorldType,
    downsample: [ae::A_short; 2],
    region: ae::A_LRect,
    matte: ae::AEGP_MatteMode,
    order: ae::AEGP_ChannelOrder,
    guides: ae::A_Boolean,
    quality: ae::AEGP_ItemQuality,
}

type H = ae::AEGP_RenderOptionsH;
type E = ae::A_Err;

/// # Safety
/// `handle` is null or one [`give`] gave.
unsafe fn of<'a>(handle: H) -> Option<&'a mut Options> {
    // SAFETY: as the caller says.
    unsafe { handle.cast::<Options>().as_mut() }
}

fn give(options: Options, out: &mut H) {
    *out = Box::into_raw(Box::new(options)).cast();
}

/// AEGP_NewFromItem: the comp's first frame, whole, with the project's depth.
unsafe extern "C" fn new_from_item(_: ae::AEGP_PluginID, item: ae::AEGP_ItemH, out: *mut H) -> E {
    // SAFETY: the plug-in's out value.
    let (Some(item), Some(out)) = (item_id(item), unsafe { fresh(out) }) else {
        return bad();
    };
    let world = match idle::run("String(app.project.bitsPerChannel)").as_deref() {
        Ok("16") => ae::AEGP_WorldType_16,
        Ok("32") => ae::AEGP_WorldType_32,
        Ok(_) => ae::AEGP_WorldType_8,
        Err(e) => return *e,
    };
    // SAFETY: all-zero is a valid value of these: numbers alone.
    let mut options: Options = unsafe { std::mem::zeroed() };
    options.item = item;
    options.time.scale = 1;
    options.step = ae::A_Time { value: 1, scale: 1 };
    options.world = world as ae::AEGP_WorldType;
    options.downsample = [1, 1];
    options.matte = ae::AEGP_MatteMode_PREMUL_BLACK as ae::AEGP_MatteMode;
    options.quality = ae::AEGP_ItemQuality_BEST as ae::AEGP_ItemQuality;
    give(options, out);
    ok()
}

/// AEGP_Duplicate.
unsafe extern "C" fn duplicate(_: ae::AEGP_PluginID, options: H, out: *mut H) -> E {
    // SAFETY: a handle of these; the plug-in's out value.
    match unsafe { (of(options), fresh(out)) } {
        (Some(o), Some(out)) => {
            give(*o, out);
            ok()
        }
        _ => bad(),
    }
}

/// AEGP_Dispose.
unsafe extern "C" fn dispose(options: H) -> E {
    if options.is_null() {
        return bad();
    }
    // SAFETY: a box `give` made, disposed of once.
    drop(unsafe { Box::from_raw(options.cast::<Options>()) });
    ok()
}

/// The setter and the getter of one field of the options.
macro_rules! field {
    ($set:ident, $get:ident, $ty:ty, $field:ident) => {
        unsafe extern "C" fn $set(options: H, v: $ty) -> E {
            // SAFETY: a handle of these.
            match unsafe { of(options) } {
                Some(o) => {
                    o.$field = v;
                    ok()
                }
                None => bad(),
            }
        }

        unsafe extern "C" fn $get(options: H, out: *mut $ty) -> E {
            // SAFETY: a handle of these; the plug-in's out value.
            match unsafe { (of(options), out.as_mut()) } {
                (Some(o), Some(out)) => {
                    *out = o.$field;
                    ok()
                }
                _ => bad(),
            }
        }
    };
}

field!(set_time, get_time, ae::A_Time, time);
field!(set_step, get_step, ae::A_Time, step);
field!(set_field, get_field, ae::PF_Field, field);
field!(set_world, get_world, ae::AEGP_WorldType, world);
field!(set_matte, get_matte, ae::AEGP_MatteMode, matte);
field!(set_order, get_order, ae::AEGP_ChannelOrder, order);
field!(set_guides, get_guides, ae::A_Boolean, guides);
field!(set_quality, get_quality, ae::AEGP_ItemQuality, quality);

/// AEGP_SetDownsampleFactor.
unsafe extern "C" fn set_downsample(options: H, x: ae::A_short, y: ae::A_short) -> E {
    // SAFETY: a handle of these.
    match unsafe { of(options) } {
        Some(o) => {
            o.downsample = [x, y];
            ok()
        }
        None => bad(),
    }
}

/// AEGP_GetDownsampleFactor.
unsafe extern "C" fn get_downsample(options: H, x: *mut ae::A_short, y: *mut ae::A_short) -> E {
    // SAFETY: a handle of these; the plug-in's out values.
    match unsafe { (of(options), fresh(x), fresh(y)) } {
        (Some(o), Some(x), Some(y)) => {
            [*x, *y] = o.downsample;
            ok()
        }
        _ => bad(),
    }
}

/// AEGP_SetRegionOfInterest: kept; the frame is whole all the same, and its receipt says so.
unsafe extern "C" fn set_region(options: H, region: *const ae::A_LRect) -> E {
    // SAFETY: a handle of these; the plug-in's value.
    match unsafe { (of(options), region.as_ref()) } {
        (Some(o), Some(region)) => {
            o.region = *region;
            ok()
        }
        _ => bad(),
    }
}

/// AEGP_GetRegionOfInterest.
unsafe extern "C" fn get_region(options: H, out: *mut ae::A_LRect) -> E {
    // SAFETY: a handle of these; the plug-in's out value.
    match unsafe { (of(options), out.as_mut()) } {
        (Some(o), Some(out)) => {
            *out = o.region;
            ok()
        }
        _ => bad(),
    }
}

pub(super) fn options_suite(version: i32) -> Option<*const std::ffi::c_void> {
    type Id = ae::AEGP_PluginID;
    type N = ae::A_short;
    macro_rules! f {
        ($name:literal, $f:expr $(, $t:ty)*) => {
            ($name, slot!($f, unsafe extern "C" fn($($t),*) -> E))
        };
    }
    static TABLES: Mutex<Vec<(i32, &'static [Stub; STUB_SLOTS])>> = Mutex::new(Vec::new());
    #[rustfmt::skip]
    let given = [
        f!("AEGP_NewFromItem", new_from_item, Id, ae::AEGP_ItemH, *mut H),
        f!("AEGP_Duplicate", duplicate, Id, H, *mut H),
        f!("AEGP_Dispose", dispose, H),
        f!("AEGP_SetTime", set_time, H, ae::A_Time),
        f!("AEGP_GetTime", get_time, H, *mut ae::A_Time),
        f!("AEGP_SetTimeStep", set_step, H, ae::A_Time),
        f!("AEGP_GetTimeStep", get_step, H, *mut ae::A_Time),
        f!("AEGP_SetFieldRender", set_field, H, ae::PF_Field),
        f!("AEGP_GetFieldRender", get_field, H, *mut ae::PF_Field),
        f!("AEGP_SetWorldType", set_world, H, ae::AEGP_WorldType),
        f!("AEGP_GetWorldType", get_world, H, *mut ae::AEGP_WorldType),
        f!("AEGP_SetDownsampleFactor", set_downsample, H, N, N),
        f!("AEGP_GetDownsampleFactor", get_downsample, H, *mut N, *mut N),
        f!("AEGP_SetRegionOfInterest", set_region, H, *const ae::A_LRect),
        f!("AEGP_GetRegionOfInterest", get_region, H, *mut ae::A_LRect),
        f!("AEGP_SetMatteMode", set_matte, H, ae::AEGP_MatteMode),
        f!("AEGP_GetMatteMode", get_matte, H, *mut ae::AEGP_MatteMode),
        f!("AEGP_SetChannelOrder", set_order, H, ae::AEGP_ChannelOrder),
        f!("AEGP_GetChannelOrder", get_order, H, *mut ae::AEGP_ChannelOrder),
        f!("AEGP_SetRenderGuideLayers", set_guides, H, ae::A_Boolean),
        f!("AEGP_GetRenderGuideLayers", get_guides, H, *mut ae::A_Boolean),
        f!("AEGP_SetRenderQuality", set_quality, H, ae::AEGP_ItemQuality),
        f!("AEGP_GetRenderQuality", get_quality, H, *mut ae::AEGP_ItemQuality),
    ];
    by_name(ae::kAEGPRenderOptionsSuite, version, &given, &TABLES)
}

/// AEGP_RenderAndCheckoutFrame.
pub(super) unsafe extern "C" fn render(
    options: H,
    _: ae::AEGP_RenderSuiteCheckForCancel,
    _: ae::AEGP_CancelRefcon,
    receipt: *mut ae::AEGP_FrameReceiptH,
) -> E {
    // SAFETY: a handle of these; the plug-in's out value.
    let (Some(o), Some(out)) = (unsafe { (of(options), fresh(receipt)) }) else {
        return bad();
    };
    let Some(format) = format_of(o.world) else {
        return bad();
    };
    if draws() {
        return locked();
    }
    let (mut size, mut pixels) = match drawn(o) {
        Ok(drawn) => drawn,
        Err(e) => return e,
    };
    let by = o.downsample.map(|n| n.max(1) as usize);
    if by != [1, 1] {
        (size, pixels) = smaller(size, &pixels, by);
    }
    // (ARGB, as AE has it.)
    for p in pixels.as_chunks_mut::<4>().0 {
        p.rotate_right(1);
    }
    let [width, height] = size.map(|n| n as i32);
    // SAFETY: all-zero is a valid PF_EffectWorld; it is read here only.
    let mut world: ae::PF_EffectWorld = unsafe { std::mem::zeroed() };
    world.data = pixels.as_mut_ptr().cast();
    world.rowbytes = width * 4;
    world.width = width;
    world.height = height;
    world.reserved_long1 = crate::host::ARGB32 as _;
    let straight = o.matte == ae::AEGP_MatteMode_STRAIGHT as ae::AEGP_MatteMode;
    let made = Receipt {
        world: world_from(&world, false, format, straight),
        region: ae::A_LRect {
            left: 0,
            top: 0,
            right: width,
            bottom: height,
        },
    };
    *out = Box::into_raw(Box::new(made)).cast();
    ok()
}

/// The frame as BAE draws it: its size, and straight RGBA with 8 bits a channel.
fn drawn(o: &Options) -> Result<([usize; 2], Vec<u8>), E> {
    static NUMBER: AtomicU32 = AtomicU32::new(0);
    let name = format!(
        "bae-frame-{}-{}.rgba",
        std::process::id(),
        NUMBER.fetch_add(1, Ordering::Relaxed)
    );
    let file = std::env::temp_dir().join(name);
    let time = f64::from(o.time.value) / f64::from(o.time.scale.max(1));
    let body = format!(
        "c.saveFrameToPng({time}, new File({})); return 'drawn';",
        idle::quoted(&file.to_string_lossy())
    );
    let asked = idle::on_comp(o.item, &body);
    let bytes = std::fs::read(&file);
    let _ = std::fs::remove_file(&file);
    asked?;
    let refused = || crate::gaps::refused(ae::A_Err_GENERIC as E);
    let mut bytes = bytes.map_err(|_| refused())?;
    // (Its size is at the end.)
    let sizes = bytes.split_off(bytes.len().saturating_sub(8));
    let (Some(w), Some(h)) = (sizes.first_chunk::<4>(), sizes.last_chunk::<4>()) else {
        return Err(refused());
    };
    let size = [w, h].map(|n| u32::from_le_bytes(*n) as usize);
    match bytes.len() == size[0] * size[1] * 4 && !bytes.is_empty() {
        true => Ok((size, bytes)),
        false => Err(refused()),
    }
}

/// The mean of each `by` pixels.
fn smaller([w, h]: [usize; 2], pixels: &[u8], by: [usize; 2]) -> ([usize; 2], Vec<u8>) {
    let size = [w.div_ceil(by[0]), h.div_ceil(by[1])];
    let mut out = Vec::with_capacity(size[0] * size[1] * 4);
    for y in (0..h).step_by(by[1]) {
        for x in (0..w).step_by(by[0]) {
            let (mut sum, mut n) = ([0u32; 4], 0);
            for y in y..h.min(y + by[1]) {
                let row = &pixels[(y * w + x) * 4..(y * w + w.min(x + by[0])) * 4];
                for [r, g, b, a] in row.as_chunks::<4>().0 {
                    let a = u32::from(*a);
                    for (sum, v) in sum.iter_mut().zip([*r, *g, *b]) {
                        *sum += u32::from(v) * a;
                    }
                    sum[3] += a;
                    n += 1;
                }
            }
            let a = sum[3].max(1);
            out.extend([sum[0], sum[1], sum[2]].map(|v| ((v + a / 2) / a) as u8));
            out.push(((sum[3] + n / 2) / n) as u8);
        }
    }
    (size, out)
}

/// AEGP_GetItemMRUView: something that stands for the viewer.
pub(super) unsafe extern "C" fn view(item: ae::AEGP_ItemH, out: *mut ae::AEGP_ItemViewP) -> E {
    static VIEW: u64 = 0;
    // SAFETY: the plug-in's out value.
    match (item_id(item), unsafe { fresh(out) }) {
        (Some(_), Some(out)) => {
            *out = (&raw const VIEW).cast_mut().cast();
            ok()
        }
        _ => bad(),
    }
}

/// AEGP_DoesViewHaveColorSpaceXform: the frame is as BAE's viewer shows it.
pub(super) unsafe extern "C" fn view_changes_colors(
    _: ae::AEGP_ItemViewP,
    out: *mut ae::A_Boolean,
) -> E {
    // SAFETY: the plug-in's out value.
    match unsafe { fresh(out) } {
        Some(out) => {
            *out = 0;
            ok()
        }
        None => bad(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two by two pixels are one: their mean, by how much there is of each.
    #[test]
    fn a_smaller_frame_is_the_mean() {
        let red = [255, 0, 0, 255];
        let nothing = [0, 0, 0, 0];
        let pixels = [red, nothing, red, nothing, red, red].concat();
        let (size, small) = smaller([3, 2], &pixels, [2, 2]);
        assert_eq!(size, [2, 1]);
        assert_eq!(small, [[255, 0, 0, 128], [255, 0, 0, 255]].concat());
    }
}
