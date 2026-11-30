use std::{
    ffi::{CStr, c_char, c_void},
    sync::{Mutex, OnceLock},
    time::{Duration, Instant},
};

use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleA, GetProcAddress};

use crate::{
    photo_lens::ROLL_RANGE,
    settings::{PHOTO_FOV_RANGE, Size},
};

const WIDTH: u32 = 512;
const HEIGHT: u32 = 288;
const INVALID_HANDLE: i32 = 11;
const DISTANCE: f32 = 2.0;
static FRAME: Mutex<u64> = Mutex::new(0);
static PREVIEW: Mutex<u64> = Mutex::new(0);

#[repr(C)]
struct Matrix([[f32; 4]; 3]);

#[repr(C)]
struct System {
    before_eye_transform: [usize; 5],
    eye_transform: unsafe extern "system" fn(i32) -> Matrix,
}

#[repr(C)]
struct Settings {
    // IVRSettings_003 GetBool is immediately before GetInt32.
    before_get_int: [usize; 6],
    get_int: unsafe extern "system" fn(*const c_char, *const c_char, *mut i32) -> i32,
}

type DestroyOverlay = unsafe extern "system" fn(u64) -> i32;

#[repr(C)]
struct Overlay {
    find_overlay: usize,
    create: unsafe extern "system" fn(*const c_char, *const c_char, *mut u64) -> i32,
    create_subview: usize,
    destroy: DestroyOverlay,
    // IVROverlay_028 has GetOverlayFlags before the color and alpha methods.
    before_texel_aspect: [usize; 14],
    texel_aspect: unsafe extern "system" fn(u64, f32) -> i32,
    before_width: [usize; 3],
    width: unsafe extern "system" fn(u64, f32) -> i32,
    before_relative_transform: [usize; 12],
    transform: unsafe extern "system" fn(u64, u32, *mut Matrix) -> i32,
    before_show: [usize; 7],
    show: unsafe extern "system" fn(u64) -> i32,
    before_raw: [usize; 18],
    raw: unsafe extern "system" fn(u64, *mut c_void, u32, u32, u32) -> i32,
}

#[repr(C)]
struct Notifications {
    create: unsafe extern "system" fn(
        u64,
        u64,
        i32,
        *const c_char,
        i32,
        *const c_void,
        *mut u32,
    ) -> i32,
}

pub(crate) fn notify_photo(message: &CStr) {
    static NOTICE: Mutex<(u64, Option<Instant>)> = Mutex::new((0, None));
    let Ok(mut notice) = NOTICE.try_lock() else {
        return;
    };
    let now = Instant::now();
    if notice
        .1
        .is_some_and(|last| now.duration_since(last) < Duration::from_secs(2))
    {
        return;
    }
    notice.1 = Some(now);
    let Some(notifications) = (unsafe { table::<Notifications>(c"FnTable:IVRNotifications_002") })
    else {
        return;
    };
    if notice.0 == 0 {
        let Some(overlay) = (unsafe { table::<Overlay>(c"FnTable:IVROverlay_028") }) else {
            return;
        };
        let mut handle = 0;
        if unsafe {
            (overlay.create)(
                c"nmsvr.photo.notice".as_ptr(),
                c"VR Photo Mode".as_ptr(),
                &mut handle,
            )
        } != 0
        {
            return;
        }
        notice.0 = handle;
    }
    let mut id = 0;
    // A transient application notification also works with the framing guide disabled.
    unsafe {
        (notifications.create)(
            notice.0,
            0,
            0,
            message.as_ptr(),
            100,
            std::ptr::null(),
            &mut id,
        );
    }
}

pub(crate) unsafe fn table<T>(version: &CStr) -> Option<&'static T> {
    let module = unsafe { GetModuleHandleA(c"openvr_api.dll".as_ptr().cast()) };
    if module.is_null() {
        return None;
    }
    let address = unsafe { GetProcAddress(module, c"VR_GetGenericInterface".as_ptr().cast()) }?;
    let get_table: unsafe extern "system" fn(*const c_char, *mut i32) -> *const T =
        unsafe { std::mem::transmute(address) };
    let mut error = 0;
    let pointer = unsafe { get_table(version.as_ptr(), &mut error) };
    if error != 0 {
        return None;
    }
    // The requested version selects the layout defined by the OpenVR flat API.
    unsafe { pointer.as_ref() }
}

fn origin_for_eye() -> Option<(i32, [f32; 3])> {
    let system = unsafe { table::<System>(c"FnTable:IVRSystem_026") }?;
    let eye = if let Some(settings) = unsafe { table::<Settings>(c"FnTable:IVRSettings_003") } {
        let mut error = 0;
        let selection =
            unsafe { (settings.get_int)(c"steamvr".as_ptr(), c"dominantEye".as_ptr(), &mut error) };
        i32::from(error == 0 && selection == 1)
    } else {
        0
    };
    let origin = unsafe { (system.eye_transform)(eye) }.0.map(|row| row[3]);
    origin
        .iter()
        .all(|v| v.is_finite() && v.abs() <= 0.2)
        .then_some((eye, origin))
}

fn frame_geometry(
    origin: [f32; 3],
    fov: f32,
    aspect: f32,
    roll: f32,
) -> Option<(Matrix, f32, f32)> {
    if !origin.iter().all(|v| v.is_finite() && v.abs() <= 0.2)
        || !PHOTO_FOV_RANGE.contains(&fov)
        || !ROLL_RANGE.contains(&roll)
        || !aspect.is_finite()
        || aspect <= 0.0
    {
        return None;
    }
    let (sin, cos) = roll.to_radians().sin_cos();
    let matrix = Matrix([
        [cos, -sin, 0.0, origin[0]],
        [sin, cos, 0.0, origin[1]],
        [0.0, 0.0, 1.0, origin[2] - DISTANCE],
    ]);
    let width = 2.0 * DISTANCE * (fov.to_radians() * 0.5).tan() * aspect;
    let texel_aspect = aspect * HEIGHT as f32 / WIDTH as f32;
    (width.is_finite() && texel_aspect.is_finite()).then_some((matrix, width, texel_aspect))
}

fn border() -> &'static [u32] {
    static BORDER: OnceLock<Vec<u32>> = OnceLock::new();
    BORDER.get_or_init(|| {
        (0..HEIGHT)
            .flat_map(|y| {
                (0..WIDTH).map(move |x| {
                    let distance = x.min(y).min(WIDTH - 1 - x).min(HEIGHT - 1 - y);
                    match distance {
                        0 => 0xef181818,
                        1 => 0xf0ffffff,
                        _ => 0,
                    }
                })
            })
            .collect()
    })
}

fn destroy(destroy_overlay: DestroyOverlay, handle: &mut u64) -> i32 {
    if *handle == 0 {
        return 0;
    }
    let result = unsafe { destroy_overlay(*handle) };
    if matches!(result, 0 | INVALID_HANDLE) {
        *handle = 0;
    }
    result
}

pub(crate) fn hide_preview() -> bool {
    let Ok(mut handle) = PREVIEW.lock() else {
        return false;
    };
    if *handle == 0 {
        return true;
    }
    let Some(overlay) = (unsafe { table::<Overlay>(c"FnTable:IVROverlay_028") }) else {
        return false;
    };
    matches!(destroy(overlay.destroy, &mut handle), 0 | INVALID_HANDLE)
}

fn preview_geometry(size: Size, photo_aspect: f32) -> (f32, f32) {
    (
        0.78_f32.min(0.55 * photo_aspect),
        photo_aspect / size.aspect(),
    )
}

pub(crate) fn show_preview(size: Size, photo_aspect: f32, pixels: &mut [u8]) -> bool {
    if pixels.len() != size.width() as usize * size.height() as usize * 4 {
        return false;
    }
    let Some(overlay) = (unsafe { table::<Overlay>(c"FnTable:IVROverlay_028") }) else {
        return false;
    };
    let Ok(mut handle) = PREVIEW.lock() else {
        return false;
    };
    let new = *handle == 0;
    if new {
        let result = unsafe {
            (overlay.create)(
                c"nms.vrphoto.preview".as_ptr(),
                c"NMS photo preview".as_ptr(),
                &mut *handle,
            )
        };
        if result != 0 {
            return false;
        }
    }
    let mut result = unsafe {
        (overlay.raw)(
            *handle,
            pixels.as_mut_ptr().cast(),
            size.width(),
            size.height(),
            4,
        )
    };
    if result == 0 && new {
        let (width, texel_aspect) = preview_geometry(size, photo_aspect);
        let mut upright = Matrix([
            [1.0, 0.0, 0.0, 0.48],
            [0.0, 1.0, 0.0, 0.12],
            [0.0, 0.0, 1.0, -1.45],
        ]);
        unsafe {
            result = (overlay.texel_aspect)(*handle, texel_aspect);
            if result == 0 {
                result = (overlay.width)(*handle, width);
            }
            if result == 0 {
                result = (overlay.transform)(*handle, 0, &mut upright);
            }
        }
    }
    if result == 0 {
        result = unsafe { (overlay.show)(*handle) };
    }
    if result != 0 {
        destroy(overlay.destroy, &mut handle);
    }
    result == 0
}

#[unsafe(no_mangle)]
pub(crate) unsafe extern "C" fn photo_eye(output: *mut [f32; 3]) -> i32 {
    let Some((eye, origin)) = origin_for_eye() else {
        return -1;
    };
    if output.is_null() {
        return -1;
    }
    unsafe { output.write(origin) };
    eye
}

#[unsafe(no_mangle)]
pub(crate) extern "C" fn hide_frame() -> i32 {
    let Ok(mut handle) = FRAME.lock() else {
        return -1;
    };
    if *handle == 0 {
        return 0;
    }
    let Some(overlay) = (unsafe { table::<Overlay>(c"FnTable:IVROverlay_028") }) else {
        return -1;
    };
    destroy(overlay.destroy, &mut handle)
}

#[unsafe(no_mangle)]
pub(crate) unsafe extern "C" fn show_frame(
    origin: *const [f32; 3],
    fov: f32,
    aspect: f32,
    roll: f32,
) -> i32 {
    let Some(origin) = (unsafe { origin.as_ref() }) else {
        return -1;
    };
    let Some((mut matrix, width, texel_aspect)) = frame_geometry(*origin, fov, aspect, roll) else {
        return -1;
    };
    let Some(overlay) = (unsafe { table::<Overlay>(c"FnTable:IVROverlay_028") }) else {
        return -1;
    };
    let Ok(mut handle) = FRAME.lock() else {
        return -1;
    };
    if *handle != 0 {
        let mut result = unsafe { (overlay.width)(*handle, width) };
        if result == 0 {
            result = unsafe { (overlay.transform)(*handle, 0, &mut matrix) };
        }
        if result != INVALID_HANDLE {
            return result;
        }
        *handle = 0;
    }
    let result = unsafe {
        (overlay.create)(
            c"nms.vrphoto.finder".as_ptr(),
            c"NMS photo frame".as_ptr(),
            &mut *handle,
        )
    };
    if result != 0 {
        return result;
    }

    let result = unsafe {
        let mut result = (overlay.raw)(
            *handle,
            border().as_ptr().cast_mut().cast(),
            WIDTH,
            HEIGHT,
            4,
        );
        if result == 0 {
            result = (overlay.texel_aspect)(*handle, texel_aspect);
        }
        if result == 0 {
            result = (overlay.width)(*handle, width);
        }
        if result == 0 {
            result = (overlay.transform)(*handle, 0, &mut matrix);
        }
        if result == 0 {
            result = (overlay.show)(*handle);
        }
        result
    };
    if result != 0 {
        destroy(overlay.destroy, &mut handle);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preview_panel_preserves_the_photo_aspect_after_raster_rounding() {
        let photo = Size::new(48, 8192).unwrap();
        let raster = crate::photo_preview::preview_size(photo);
        assert_ne!(photo.aspect(), raster.aspect());
        let (width, texel_aspect) = preview_geometry(raster, photo.aspect());
        assert!((raster.aspect() * texel_aspect - photo.aspect()).abs() < 1e-6);
        assert!((width / photo.aspect() - 0.55).abs() < 1e-6);
    }

    #[test]
    fn transient_overlay_close_keeps_the_handle_for_retry() {
        extern "system" fn unavailable(_: u64) -> i32 {
            24
        }
        extern "system" fn destroyed(_: u64) -> i32 {
            0
        }
        let mut handle = 31;
        assert_eq!(destroy(unavailable, &mut handle), 24);
        assert_eq!(handle, 31);
        assert_eq!(destroy(destroyed, &mut handle), 0);
        assert_eq!(handle, 0);
    }

    #[test]
    fn openvr_table_slots_match_valve_system_026_settings_003_and_overlay_028() {
        // Slot counts come from Valve's openvr_capi.h for these versions.
        let slot = size_of::<usize>();
        assert_eq!(std::mem::offset_of!(System, eye_transform), 5 * slot);
        assert_eq!(std::mem::offset_of!(Settings, get_int), 6 * slot);
        assert_eq!(std::mem::offset_of!(Overlay, create), slot);
        assert_eq!(std::mem::offset_of!(Overlay, destroy), 3 * slot);
        assert_eq!(std::mem::offset_of!(Overlay, texel_aspect), 18 * slot);
        assert_eq!(std::mem::offset_of!(Overlay, width), 22 * slot);
        assert_eq!(std::mem::offset_of!(Overlay, transform), 35 * slot);
        assert_eq!(std::mem::offset_of!(Overlay, show), 43 * slot);
        assert_eq!(std::mem::offset_of!(Overlay, raw), 62 * slot);
    }

    #[test]
    fn frame_reproduces_shutter_view_frustum() {
        let (matrix, width, texel_aspect) =
            frame_geometry([0.03, 0.01, 0.0], 60.0, 16.0 / 9.0, 0.0).unwrap();
        assert_eq!(
            matrix.0,
            [[1., 0., 0., 0.03], [0., 1., 0., 0.01], [0., 0., 1., -2.]]
        );
        assert!((width - 4.0 * (30.0f32.to_radians()).tan() * 16.0 / 9.0).abs() < 1e-5);
        assert_eq!(texel_aspect, 1.0);
        assert!(frame_geometry([0.03, 0.01, 0.0], 180.0, 1.0, 0.0).is_none());
        let (rolled, new_width, _) =
            frame_geometry([0.03, 0.01, 0.0], 60.0, 16.0 / 9.0, 30.0).unwrap();
        let (sin, cos) = 30.0f32.to_radians().sin_cos();
        assert_eq!(
            rolled.0,
            [
                [cos, -sin, 0.0, 0.03],
                [sin, cos, 0.0, 0.01],
                [0.0, 0.0, 1.0, -2.0]
            ]
        );
        assert_eq!(new_width, width);
        let border = border();
        assert_eq!(border.len(), (WIDTH * HEIGHT) as usize);
        assert_eq!(border[0], 0xef181818);
        assert_eq!(border[(WIDTH + 1) as usize], 0xf0ffffff);
        assert_eq!(border[(WIDTH * 2 + 2) as usize], 0);
    }

    #[test]
    fn overlay_fallback_when_openvr_is_unavailable() {
        assert_eq!(hide_frame(), 0);
        let mut origin = [0.0; 3];
        assert_eq!(unsafe { photo_eye(&mut origin) }, -1);
        assert_eq!(unsafe { show_frame(&origin, 60.0, 16.0 / 9.0, 0.0) }, -1);
    }
}
