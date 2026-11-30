use super::*;
use crate::{
    capture::Vignette,
    photo_preview::{PreviewId, Schedule, preview_size},
};
use half::f16;

thread_local! {
    pub(super) static REQUEST: Cell<Option<PreviewId>> = const { Cell::new(None) };
    static DISPLAYING: Cell<bool> = const { Cell::new(false) };
}

pub(super) struct Preview {
    size: Size,
    installed: bool,
    resource: Resource,
    target: AtomicU32,
    art: OnceLock<Option<AddressArt>>,
}

#[derive(Default)]
pub(super) struct PreviewState {
    pub(super) draw: ShotLifecycle<DrawPlan, PhotoOptions>,
    schedule: Schedule<ViewKey>,
    job: Option<Job>,
    image: Option<PreviewId>,
    pixels: Vec<u8>,
    rgba: Vec<u8>,
}

#[derive(PartialEq)]
struct ViewKey {
    pose: Pose,
    options: PhotoOptions,
}

struct Job {
    id: PreviewId,
    scene: usize,
    texture: usize,
}

type ScreenshotQueue = unsafe extern "system" fn() -> usize;
type QueueScreenshot = unsafe extern "system" fn(
    usize,
    *const c_char,
    u32,
    extern "system" fn(usize),
    extern "system" fn(usize),
    usize,
    u8,
);

impl Preview {
    pub(super) fn new(photo_size: Size, installed: bool) -> Self {
        Self {
            size: preview_size(photo_size),
            installed,
            resource: Resource::default(),
            target: AtomicU32::new(0),
            art: OnceLock::new(),
        }
    }

    fn target(&self) -> Option<u32> {
        let handle = self.target.load(Ordering::Acquire);
        if handle != 0 {
            return Some(handle);
        }
        let allocate: Allocate = unsafe { std::mem::transmute(ALLOCATE.load(Ordering::Acquire)) };
        let mut handle = 0u32;
        // This is the same RGBA16F render-texture allocation used by the game
        // shutter, on the same UI thread. The one handle lives for the process.
        unsafe {
            allocate(
                &mut handle as *mut u32 as usize,
                c"NMSVRPhotoPreview".as_ptr() as usize,
                self.size.width() as i32,
                self.size.height() as i32,
                0,
                10,
                0x1142,
                2,
                0,
            )
        };
        if handle != 0 {
            self.target.store(handle, Ordering::Release);
        }
        (handle != 0).then_some(handle)
    }

    fn owns_texture(&self, texture: usize) -> bool {
        texture != 0
            && memory::read::<0x18>(texture as *const u8).is_ok_and(|header| {
                header[1] == 10
                    && header[0x10..0x14] == self.size.width().to_le_bytes()
                    && header[0x14..0x18] == self.size.height().to_le_bytes()
            })
    }
}

impl PreviewState {
    fn complete(&mut self, id: PreviewId) -> Option<(Job, Option<PhotoOptions>)> {
        if self.job.as_ref()?.id != id {
            return None;
        }
        let job = self.job.take()?;
        let effects = self.draw.begin_save(job.scene).and_then(|id| {
            let outcome = self.draw.readback(id, job.texture);
            self.draw.finish_save(id);
            match outcome {
                ShotReadback::Corrected(options) => Some(options),
                _ => None,
            }
        });
        Some((job, effects))
    }
}

pub(super) fn close() {
    DISPLAYING.set(false);
    if let Some(capture) = CAPTURE.get()
        && let Ok(mut state) = capture.state.lock()
    {
        state.preview.schedule.close();
        if let Some(id) = state.preview.image.take() {
            state.preview.schedule.finish(id, false);
        }
        state.preview.pixels = Vec::new();
        state.preview.rgba = Vec::new();
    }
    openvr_frame::hide_preview();
}

pub(crate) fn preview_tick(game: &photo_ui::Game, scene: usize, ui: usize) {
    if !photo_lens::preview_enabled() || !game.menu_visible(ui) {
        if DISPLAYING.get() {
            close();
        }
        return;
    }
    let Some(capture) = CAPTURE.get().filter(|capture| capture.preview.installed) else {
        return;
    };
    DISPLAYING.set(true);
    capture.prepare_resource(
        &capture.preview.resource,
        c"PIPELINES/NMSVR_PHOTO_PREVIEW.BIN",
    );
    capture.publish_preview();
    if !capture.state.lock().is_ok_and(|state| {
        state.preview.schedule.ready(Instant::now()) && !state.shots.is_active() && !state.executing
    }) {
        return;
    }
    let Some(node) = u32_at(scene + PHOTO_CAMERA_NODE).filter(|node| valid_node(*node)) else {
        return;
    };
    let Some(source) = u32_at(ui + 0x74) else {
        return;
    };
    if capture
        .ready_resource(&capture.preview.resource, source)
        .is_none()
    {
        return;
    }
    let Some(options) = capture.options(game, scene, ui) else {
        return;
    };
    let mut pose = Pose([[0.0; 4]; 4]);
    let transform: unsafe extern "system" fn(u32, *mut Pose) =
        unsafe { std::mem::transmute(capture.base + TRANSFORM) };
    unsafe { transform(node, &mut pose) };
    if pose.0[0][..3].iter().all(|value| *value == 0.0)
        || !pose.0.iter().flatten().all(|value| value.is_finite())
    {
        return;
    }
    let Some(id) = capture.reserve_preview(scene, pose, options) else {
        return;
    };
    capture.queue_preview(id);
}

extern "system" fn render_preview(token: usize) {
    let id = PreviewId(token as u64);
    let Some(capture) = CAPTURE.get() else { return };
    let scene = {
        let Ok(state) = capture.state.lock() else {
            return;
        };
        let Some(job) = state
            .preview
            .job
            .as_ref()
            .filter(|job| job.id == id && state.preview.schedule.accepts(id))
        else {
            return;
        };
        job.scene
    };
    if !photo_ui::game().is_some_and(|game| game.photo_active(scene, true)) {
        return;
    }
    let shutter: Shutter = unsafe { std::mem::transmute(SHUTTER.load(Ordering::Acquire)) };
    REQUEST.set(Some(id));
    unsafe { shutter(scene + PHOTO_UI) };
    REQUEST.set(None);
}

extern "system" fn read_preview(token: usize) {
    if let Some(capture) = CAPTURE.get() {
        capture.read_preview(PreviewId(token as u64));
    }
}

impl Capture {
    fn reserve_preview(
        &self,
        scene: usize,
        pose: Pose,
        options: PhotoOptions,
    ) -> Option<PreviewId> {
        let target = self.preview.target()?;
        let texture = unsafe { (self.engine.resolve)(target, 0) };
        if !self.preview.owns_texture(texture) {
            return None;
        }
        let mut state = self.state.lock().ok()?;
        if state.preview.job.is_some() || state.shots.is_active() || state.executing {
            return None;
        }
        let preview = &mut state.preview;
        let id = preview.schedule.start(
            Instant::now(),
            ViewKey {
                pose,
                options: options.clone(),
            },
        )?;
        preview.draw.reserve(scene, scene, texture, options)?;
        preview.job = Some(Job { id, scene, texture });
        Some(id)
    }

    fn queue_preview(&self, id: PreviewId) {
        let queue: ScreenshotQueue = unsafe { std::mem::transmute(self.base + SCREENSHOT_QUEUE) };
        let enqueue: QueueScreenshot = unsafe { std::mem::transmute(self.base + QUEUE_SCREENSHOT) };
        let queue = unsafe { queue() };
        let target = self.preview.target.load(Ordering::Acquire);
        if queue != 0 && target != 0 {
            // Use the native screenshot queue so that capture preparation and
            // readback run at the renderer's own frame boundaries.
            unsafe {
                enqueue(
                    queue,
                    c"".as_ptr(),
                    target,
                    render_preview,
                    read_preview,
                    id.0 as usize,
                    0,
                )
            };
        } else if let Ok(mut state) = self.state.lock() {
            state.preview.complete(id);
            state.preview.schedule.finish(id, false);
        }
    }

    pub(super) fn preview_view(&self, view: View, id: PreviewId) -> Option<PhotoView> {
        let lens = view.lens()?;
        let stage = self.ready_resource(&self.preview.resource, view.pipeline)?;
        let mut state = self.state.lock().ok()?;
        if state.stage.is_pending() || state.executing {
            return None;
        }
        let preview = &mut state.preview;
        let job = preview.job.as_ref().filter(|job| job.id == id)?;
        if view.hmd == 0
            || view.pose.is_null()
            || view.context != job.scene + 0x930df0
            || !matches_target(job.scene + PHOTO_UI + 0x70, view.target, view.pipeline)
        {
            return None;
        }
        let options = preview.draw.effects(job.scene, job.texture)?;
        let pose = adjusted_pose(view.pose, options)?;
        let fov = options.fov;
        let draw = DrawPlan {
            source: view.pipeline,
            stage,
            focus: options.focus,
            lens_flare: options.lens_flare,
        };
        let now = Instant::now();
        let shot = preview
            .draw
            .queue(job.scene, job.texture, view.context + 8, now, draw)?;
        self.refresh_dispatch_work(&state, now);
        Some(PhotoView {
            lens,
            pipeline: stage.pipeline,
            target: self.preview.target.load(Ordering::Acquire),
            fov,
            aspect: self.size.aspect(),
            pose: Some(pose),
            shot: Some(DrawId::Preview(shot)),
        })
    }

    fn read_preview(&self, id: PreviewId) {
        let Ok(mut state) = self.state.lock() else {
            return;
        };
        let preview = &mut state.preview;
        let Some((job, options)) = preview.complete(id) else {
            return;
        };
        let (Some(options), true) = (
            options,
            preview.schedule.accepts(job.id) && self.preview.owns_texture(job.texture),
        ) else {
            preview.schedule.finish(job.id, false);
            return;
        };
        let mut pixels = std::mem::take(&mut preview.pixels);
        let mut rgba = std::mem::take(&mut preview.rgba);
        drop(state);

        let size = self.preview.size;
        let count = size.width() as usize * size.height() as usize;
        pixels.resize(count * 8, 0);
        pixels.fill(0);
        let read: Readback = unsafe { std::mem::transmute(READBACK.load(Ordering::Acquire)) };
        // Same verified format, mip and layer as JPEG, into an owned buffer.
        unsafe { read(job.texture, pixels.as_mut_ptr() as usize, 0, 0, 0) };
        let center =
            (size.height() as usize / 2 * size.width() as usize + size.width() as usize / 2) * 8;
        let corrected = matches!(&pixels[center + 6..center + 8], [0, 0x34 | 0x38]);
        if corrected {
            let PhotoEffects { vignette, address } = options.effects;
            if vignette != 0 {
                Vignette::new(size, vignette).apply_rows(0, &mut pixels);
            }
            if let Some((glyphs, name)) = address
                && let Some(art) = self
                    .preview
                    .art
                    .get_or_init(|| self.art.as_ref().map(|art| art.resized(size)))
            {
                art.stamp(&mut pixels, size, &glyphs, &name);
            }
            rgba.resize(count * 4, 0);
            for (source, pixel) in pixels
                .as_chunks::<8>()
                .0
                .iter()
                .zip(rgba.as_chunks_mut::<4>().0)
            {
                for (channel, sample) in pixel[..3].iter_mut().zip(source.as_chunks::<2>().0) {
                    *channel = (f16::from_le_bytes(*sample).to_f32() * 255.0) as u8;
                }
                pixel[3] = 255;
            }
        }
        let Ok(mut state) = self.state.lock() else {
            return;
        };
        let preview = &mut state.preview;
        if !preview.schedule.accepts(id) {
            preview.schedule.finish(id, false);
            return;
        }
        preview.pixels = pixels;
        preview.rgba = rgba;
        if corrected {
            preview.image = Some(id);
        } else {
            preview.schedule.finish(id, false);
        }
    }

    fn publish_preview(&self) {
        let (id, mut rgba) = {
            let Ok(mut state) = self.state.lock() else {
                return;
            };
            let preview = &mut state.preview;
            let Some(id) = preview.image.take() else {
                return;
            };
            (id, std::mem::take(&mut preview.rgba))
        };
        let visible = openvr_frame::show_preview(self.preview.size, &mut rgba);
        if let Ok(mut state) = self.state.lock() {
            let preview = &mut state.preview;
            preview.rgba = rgba;
            preview.schedule.finish(id, visible);
        }
    }
}
