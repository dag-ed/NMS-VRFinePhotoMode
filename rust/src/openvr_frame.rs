use std::{
    ffi::{CStr, c_char, c_void},
    sync::Mutex,
    time::{Duration, Instant},
};

use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleA, GetProcAddress};

#[repr(C)]
struct Matrix([[f32; 4]; 3]);

#[repr(C)]
struct System {
    before_projection: [usize; 2],
    projection: unsafe extern "system" fn(i32, *mut f32, *mut f32, *mut f32, *mut f32),
    before_eye_transform: [usize; 2],
    eye_transform: unsafe extern "system" fn(i32) -> Matrix,
}

#[repr(C)]
struct Settings {
    // IVRSettings_003 GetBool is immediately before GetInt32.
    before_get_int: [usize; 6],
    get_int: unsafe extern "system" fn(*const c_char, *const c_char, *mut i32) -> i32,
}

#[repr(C)]
struct Overlay {
    find_overlay: usize,
    create: unsafe extern "system" fn(*const c_char, *const c_char, *mut u64) -> i32,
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

pub(crate) fn photo_eyes() -> Option<([f32; 3], [crate::display_geometry::Eye; 2])> {
    let system = unsafe { table::<System>(c"FnTable:IVRSystem_026") }?;
    let eyes = [0, 1].map(|eye| {
        let [mut left, mut right, mut top, mut bottom] = [0.0; 4];
        let transform = unsafe {
            (system.projection)(eye, &mut left, &mut right, &mut top, &mut bottom);
            (system.eye_transform)(eye)
        };
        crate::display_geometry::Eye {
            to_head: transform.0,
            tangents: [left, right, top, bottom],
        }
    });
    let eye = if let Some(settings) = unsafe { table::<Settings>(c"FnTable:IVRSettings_003") } {
        let mut error = 0;
        let selection =
            unsafe { (settings.get_int)(c"steamvr".as_ptr(), c"dominantEye".as_ptr(), &mut error) };
        usize::from(error == 0 && selection == 1)
    } else {
        0
    };
    let origin = eyes[eye].to_head.map(|row| row[3]);
    eyes.iter().all(|eye| eye.valid()).then_some((origin, eyes))
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::mem::{offset_of, size_of};

    #[test]
    fn openvr_table_slots_match_valve_system_026_settings_003_and_overlay_028() {
        let slot = size_of::<usize>();
        assert_eq!(offset_of!(System, projection), 2 * slot);
        assert_eq!(offset_of!(System, eye_transform), 5 * slot);
        assert_eq!(offset_of!(Settings, get_int), 6 * slot);
        assert_eq!(offset_of!(Overlay, create), slot);
    }
}
