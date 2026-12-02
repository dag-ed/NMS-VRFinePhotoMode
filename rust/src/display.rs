//! Add photo widgets to the game's final Vulkan stereo image.
mod native;
mod vulkan;

use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
};

use crate::{
    display_geometry::{Eye, Frame},
    settings::Size,
};

static VISIBLE: AtomicBool = AtomicBool::new(false);
static CONTENT: Mutex<Content> = Mutex::new(Content {
    eyes: None,
    frame: None,
    preview: None,
    serial: 0,
});

struct Content {
    eyes: Option<[Eye; 2]>,
    frame: Option<Frame>,
    preview: Option<Arc<Preview>>,
    serial: u64,
}

pub(super) struct Preview {
    pub size: Size,
    pub aspect: f32,
    pub roll: f32,
    pub serial: u64,
    pub rgba: Vec<u8>,
}

fn changed(content: &Content) {
    VISIBLE.store(
        content.eyes.is_some() && (content.frame.is_some() || content.preview.is_some()),
        Ordering::Release,
    );
}

pub(crate) fn set_eyes(eyes: Option<[Eye; 2]>) {
    if let Ok(mut content) = CONTENT.lock() {
        content.eyes = eyes;
        changed(&content);
    }
}

pub(crate) fn set_frame(frame: Option<Frame>) -> bool {
    let Ok(mut content) = CONTENT.lock() else {
        return false;
    };
    content.frame = frame;
    changed(&content);
    true
}

pub(crate) fn clear_preview() -> bool {
    let Ok(mut content) = CONTENT.lock() else {
        return false;
    };
    content.preview = None;
    changed(&content);
    true
}

pub(crate) fn set_preview(size: Size, aspect: f32, roll: f32, rgba: &[u8]) -> bool {
    if rgba.len() != size.width() as usize * size.height() as usize * 4
        || !aspect.is_finite()
        || aspect <= 0.0
        || !crate::photo_lens::ROLL_RANGE.contains(&roll)
    {
        return false;
    }
    let Ok(mut content) = CONTENT.lock() else {
        return false;
    };
    content.serial = content.serial.wrapping_add(1);
    let serial = content.serial;
    if let Some(preview) = content.preview.as_mut().and_then(Arc::get_mut) {
        preview.size = size;
        preview.aspect = aspect;
        preview.roll = roll;
        preview.serial = serial;
        preview.rgba.clear();
        preview.rgba.extend_from_slice(rgba);
    } else {
        content.preview = Some(Arc::new(Preview {
            size,
            aspect,
            roll,
            serial,
            rgba: rgba.to_vec(),
        }));
    }
    changed(&content);
    true
}

pub(crate) use native::install;
