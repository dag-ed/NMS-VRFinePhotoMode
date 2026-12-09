use super::*;
use crate::{
    capture::Vignette,
    photo_preview::{PreviewId, Schedule, preview_size},
};
use half::f16;

thread_local! {
    pub(super) static REQUEST: Cell<Option<PreviewId>> = const { Cell::new(None) };
}

static SCREENSHOT_UPDATE: AtomicUsize = AtomicUsize::new(0);
const QUEUE_GRACE: Duration = Duration::from_secs(2);

pub(super) struct Preview {
    size: Size,
    installed: bool,
    resource: Resource,
    target: AtomicU32,
    art: OnceLock<Option<AddressArt>>,
    displaying: AtomicBool,
    needs_hide: AtomicBool,
    queue_work: AtomicBool,
}

#[derive(Default)]
pub(super) struct PreviewState {
    pub(super) draw: ShotLifecycle<DrawPlan, PhotoOptions>,
    schedule: Schedule<ViewKey>,
    job: Option<Job>,
    image: Option<ReadyPreview>,
    pixels: Vec<u8>,
    rgba: Vec<u8>,
}

#[derive(Clone, Copy)]
struct ReadyPreview {
    id: PreviewId,
    roll: f32,
}

#[derive(PartialEq)]
struct ViewKey {
    pose: Pose,
    options: PhotoOptions,
    include_address: bool,
}

struct Job {
    id: PreviewId,
    scene: usize,
    texture: usize,
    slot: Option<QueueSlot>,
    recovering: bool,
}

#[derive(Clone, Copy)]
struct QueueSlot {
    owner: usize,
    probe_after: Instant,
}

type ScreenshotQueue = unsafe extern "system" fn() -> usize;
type QueueScreenshot = unsafe extern "system" fn(
    usize,
    *const c_char,
    u32,
    Option<extern "system" fn(usize)>,
    extern "system" fn(usize),
    usize,
    u8,
) -> u32;
type UpdateScreenshots = unsafe extern "system" fn(usize);

pub(super) fn update_hook(base: usize) -> Hook {
    Hook {
        target: base + UPDATE_SCREENSHOTS,
        detour: update_screenshots as *const () as usize,
        original: &SCREENSHOT_UPDATE,
    }
}

extern "system" fn update_screenshots(queue: usize) {
    photo_ui::check_owner();
    let original: UpdateScreenshots =
        unsafe { std::mem::transmute(SCREENSHOT_UPDATE.load(Ordering::Acquire)) };
    unsafe { original(queue) };
    if let Some(capture) = CAPTURE.get() {
        if capture.preview.needs_hide.load(Ordering::Acquire) {
            capture.retry_hide_preview();
        }
        if capture.preview.queue_work.load(Ordering::Acquire) {
            capture.reconcile_preview(queue);
        }
    }
}

fn queue_contains(queue: usize, id: PreviewId, recovery: bool) -> Option<bool> {
    // Read only on the thread that just processed this verified native queue.
    // Check its vector header and match both callback addresses and their token.
    let header = memory::read::<16>(queue.checked_add(0x10)? as *const u8).ok()?;
    let capacity = u32::from_le_bytes(header[..4].try_into().ok()?);
    let count = u32::from_le_bytes(header[4..8].try_into().ok()?);
    let entries = usize::from_le_bytes(header[8..].try_into().ok()?);
    if count > capacity || count > 128 || (count != 0 && entries == 0) {
        return None;
    }
    let expected = [
        if recovery {
            0
        } else {
            render_preview as *const () as usize
        },
        read_preview as *const () as usize,
        id.0 as usize,
    ];
    for index in 0..count as usize {
        let offset = index * 0x140 + 0x110;
        let words = memory::read::<24>(entries.checked_add(offset)? as *const u8).ok()?;
        if words
            .as_chunks::<8>()
            .0
            .iter()
            .copied()
            .map(usize::from_le_bytes)
            .eq(expected)
        {
            return Some(true);
        }
    }
    Some(false)
}

impl Preview {
    pub(super) fn new(photo_size: Size, installed: bool) -> Self {
        Self {
            size: preview_size(photo_size),
            installed,
            resource: Resource::default(),
            target: AtomicU32::new(0),
            art: OnceLock::new(),
            displaying: AtomicBool::new(false),
            needs_hide: AtomicBool::new(false),
            queue_work: AtomicBool::new(false),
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

    fn cancel_unsubmitted(&mut self, id: PreviewId) -> bool {
        if self.job.as_ref().is_none_or(|job| job.id != id) || !self.draw.cancel_unsubmitted() {
            return false;
        }
        self.job = None;
        self.schedule.finish(id, false);
        true
    }
}

pub(super) fn close() {
    if let Some(capture) = CAPTURE.get()
        && let Ok(mut state) = capture.state.lock()
    {
        capture.preview.displaying.store(false, Ordering::Release);
        state.preview.schedule.close();
        if let Some(ReadyPreview { id, .. }) = state.preview.image.take() {
            state.preview.schedule.finish(id, false);
        }
        state.preview.pixels = Vec::new();
        state.preview.rgba = Vec::new();
        capture
            .preview
            .needs_hide
            .store(!crate::display::clear_preview(), Ordering::Release);
    }
}

pub(crate) fn preview_tick(game: &photo_ui::Game, scene: usize, ui: usize) {
    let Some(capture) = CAPTURE.get().filter(|capture| capture.preview.installed) else {
        return;
    };
    if !photo_lens::preview_enabled() || !game.menu_visible(ui) {
        if capture.preview.displaying.load(Ordering::Acquire) {
            close();
        }
        return;
    }
    capture.preview.displaying.store(true, Ordering::Release);
    capture.publish_preview(scene);
    let now = {
        let Ok(mut state) = capture.state.lock() else {
            return;
        };
        if state.shots.is_active() || state.executing || state.preview.draw.is_active() {
            return;
        }
        // A wait for the state lock must not consume the sampling interval.
        let now = Instant::now();
        if !state.preview.schedule.sample(now) {
            return;
        }
        now
    };
    capture.prepare_resource(
        &capture.preview.resource,
        c"PIPELINES/NMSVR_PHOTO_PREVIEW.BIN",
    );
    let Some(node) = u32_at(scene + PHOTO_CAMERA_NODE).filter(|node| valid_node(*node)) else {
        return;
    };
    let Some((options, include_address)) = capture.optics(game, ui) else {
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
    let Some(pose) = pose
        .from_eye(options.origin.unwrap_or([0.0; 3]))
        .map(|pose| pose.rolled(options.roll))
    else {
        return;
    };
    let view = ViewKey {
        pose,
        options,
        include_address,
    };
    let Some(id) = capture.reserve_preview(scene, ui, now, view) else {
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
        if state.shots.is_active() {
            return;
        }
        job.scene
    };
    if !photo_ui::game().is_some_and(|game| game.photo_active(scene, true)) {
        return;
    }
    let shutter: Shutter = unsafe { std::mem::transmute(SHUTTER.load(Ordering::Acquire)) };
    REQUEST.set(Some(id));
    unsafe { shutter(scene + PHOTO_UI) };
    REQUEST.set(None);
    if let Ok(mut state) = capture.state.lock()
        && state.preview.job.as_ref().is_some_and(|job| job.id == id)
    {
        state.preview.draw.finish_submission();
        capture.refresh_dispatch_work(&state, Instant::now());
    }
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
        ui: usize,
        now: Instant,
        view: ViewKey,
    ) -> Option<PreviewId> {
        if !self
            .state
            .lock()
            .ok()?
            .preview
            .schedule
            .needs_draw(now, &view)
        {
            return None;
        }
        self.ready_resource(&self.preview.resource, u32_at(ui + 0x74)?)?;
        let target = self.preview.target()?;
        let texture = unsafe { (self.engine.resolve)(target, 0) };
        if !self.preview.owns_texture(texture) {
            return None;
        }
        let mut options = view.options.clone();
        if view.include_address {
            options.effects.address = self.address(scene);
        }
        let mut state = self.state.lock().ok()?;
        if state.shots.is_active() || state.executing || state.preview.draw.is_active() {
            return None;
        }
        let preview = &mut state.preview;
        let id = preview.schedule.start(now, view)?;
        if preview
            .draw
            .reserve(scene, scene, texture, options)
            .is_none()
        {
            preview.schedule.finish(id, false);
            return None;
        }
        preview.job = Some(Job {
            id,
            scene,
            texture,
            slot: None,
            recovering: false,
        });
        Some(id)
    }

    fn queue_preview(&self, id: PreviewId) {
        let queue: ScreenshotQueue = unsafe { std::mem::transmute(self.base + SCREENSHOT_QUEUE) };
        let queue = unsafe { queue() };
        if queue == 0 {
            if let Ok(mut state) = self.state.lock() {
                state.preview.cancel_unsubmitted(id);
            }
            return;
        }
        self.enqueue_preview(queue, id, false);
    }

    fn enqueue_preview(&self, queue: usize, id: PreviewId, recovery: bool) {
        let enqueue: QueueScreenshot = unsafe { std::mem::transmute(self.base + QUEUE_SCREENSHOT) };
        let target = self.preview.target.load(Ordering::Acquire);
        // A replacement entry runs only the stock readback boundary. It
        // cannot draw to the texture again or publish the cancelled frame.
        unsafe {
            enqueue(
                queue,
                c"".as_ptr(),
                target,
                (!recovery).then_some(render_preview),
                read_preview,
                id.0 as usize,
                0,
            )
        };
        if let Ok(mut state) = self.state.lock()
            && let Some(job) = state.preview.job.as_mut().filter(|job| job.id == id)
        {
            job.slot = Some(QueueSlot {
                owner: queue,
                probe_after: Instant::now() + QUEUE_GRACE,
            });
            self.preview.queue_work.store(true, Ordering::Release);
        }
    }

    fn reconcile_preview(&self, queue: usize) {
        let Ok(mut state) = self.state.lock() else {
            return;
        };
        let readback_is_safe = state.preview.draw.readback_is_safe();
        let Some(job) = &mut state.preview.job else {
            return;
        };
        let Some(slot) = job.slot.as_mut().filter(|slot| slot.owner == queue) else {
            return;
        };
        let now = Instant::now();
        if now < slot.probe_after {
            return;
        }
        slot.probe_after = now + QUEUE_GRACE;
        if queue_contains(queue, job.id, job.recovering) != Some(false) || !readback_is_safe {
            return;
        }
        let id = job.id;
        job.slot = None;
        job.recovering = true;
        self.preview.queue_work.store(false, Ordering::Release);
        if state.preview.cancel_unsubmitted(id) {
            return;
        }
        drop(state);
        self.enqueue_preview(queue, id, true);
    }

    pub(super) fn preview_view(&self, view: View, id: PreviewId) -> Option<PhotoView> {
        let lens = view.lens()?;
        let stage = self.ready_resource(&self.preview.resource, view.pipeline)?;
        let mut state = self.state.lock().ok()?;
        if state.stage.is_pending() || state.executing {
            return None;
        }
        let preview = &mut state.preview;
        let job = preview
            .job
            .as_ref()
            .filter(|job| job.id == id && preview.schedule.accepts(id))?;
        if view.hmd == 0
            || view.pose.is_null()
            || view.context != job.scene + 0x930e00
            || !matches_target(job.scene + PHOTO_UI + 0x70, view.target, view.pipeline)
        {
            return None;
        }
        let options = preview.draw.effects(job.scene, job.texture)?;
        // Sampled poses are only for scheduling. Use the camera prepared by
        // the shutter for this render, including any intervening update.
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
        let Some(job) = preview.job.as_ref().filter(|job| job.id == id) else {
            return;
        };
        if !preview.draw.readback_is_safe() {
            // The original queue may have reached its readback callback
            // before the renderer returned. Keep its target for the retry.
            return;
        }
        let recovery = job.recovering;
        let Some((job, options)) = preview.complete(id) else {
            return;
        };
        self.preview.queue_work.store(false, Ordering::Release);
        let (Some(options), true) = (
            options,
            !recovery
                && preview.schedule.accepts(job.id)
                && photo_ui::game().is_some_and(|game| game.photo_active(job.scene, true))
                && self.preview.owns_texture(job.texture),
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
            preview.image = Some(ReadyPreview {
                id,
                roll: options.roll,
            });
        } else {
            preview.schedule.finish(id, false);
        }
    }

    fn retry_hide_preview(&self) {
        if let Ok(_state) = self.state.lock()
            && self.preview.needs_hide.load(Ordering::Acquire)
            && crate::display::clear_preview()
        {
            self.preview.needs_hide.store(false, Ordering::Release);
        }
    }

    fn publish_preview(&self, scene: usize) {
        let Ok(mut state) = self.state.lock() else {
            return;
        };
        let preview = &mut state.preview;
        let Some(ReadyPreview { id, roll }) = preview.image else {
            return;
        };
        if self.preview.needs_hide.load(Ordering::Acquire) {
            return;
        }
        preview.image = None;
        if photo_ui::game().is_some_and(|game| game.photo_active(scene, true))
            && preview.schedule.accepts(id)
        {
            let shown = crate::display::set_preview(
                self.preview.size,
                self.size.aspect(),
                roll,
                &preview.rgba,
            );
            preview.schedule.finish(id, shown);
        } else {
            preview.schedule.finish(id, false);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn abandoned_native_job_cannot_release_a_target_during_dispatch() {
        let now = Instant::now();
        let mut preview = PreviewState::default();
        let pose = Pose([[0.0; 4]; 4]);
        let options = PhotoOptions {
            effects: PhotoEffects {
                address: None,
                vignette: 0,
            },
            origin: None,
            fov: 60.0,
            roll: 0.0,
            focus: 0,
            lens_flare: false,
        };
        let key = ViewKey {
            pose,
            options: options.clone(),
            include_address: false,
        };
        let id = preview.schedule.start(now, key).unwrap();
        preview.job = Some(Job {
            id,
            scene: 5,
            texture: 9,
            slot: None,
            recovering: false,
        });
        assert!(preview.draw.reserve(5, 5, 9, options.clone()).is_some());
        let draw = DrawPlan {
            source: 1,
            stage: Stage {
                pipeline: 2,
                index: 0,
            },
            focus: 0,
            lens_flare: false,
        };
        let shot = preview.draw.queue(5, 9, 3, now, draw).unwrap();
        preview.draw.submit(shot, now, 3, 4);
        assert!(preview.draw.begin_dispatch(5, now, 4).is_some());
        preview.schedule.close();
        assert!(!preview.cancel_unsubmitted(id));
        assert!(preview.job.is_some());
        assert!(!preview.schedule.accepts(id));
        assert!(preview.draw.reserve(5, 5, 9, options.clone()).is_none());
        preview.draw.finish_dispatch(shot, true);
        assert!(preview.draw.reserve(5, 5, 9, options.clone()).is_none());
        assert!(preview.complete(id).is_some());
        assert!(preview.draw.reserve(5, 5, 9, options).is_some());
    }

    #[test]
    fn a_discarded_queue_entry_does_not_release_a_submitted_draw() {
        let now = Instant::now();
        let mut draw = ShotLifecycle::<u64, ()>::default();
        let shot = draw.reserve(5, 5, 9, ()).unwrap();
        assert_eq!(draw.queue(5, 9, 3, now, 17), Some(shot));
        draw.submit(shot, now, 3, 4);
        assert!(!draw.cancel_unsubmitted());
        assert!(draw.reserve(5, 5, 9, ()).is_none());
        let later = now + Duration::from_secs(20);
        assert!(!draw.awaiting_dispatch(later));
        assert!(draw.awaiting_uncorrected_dispatch());
        assert!(!draw.readback_is_safe());
        assert_eq!(draw.begin_uncorrected_dispatch(7), None);
        assert_eq!(draw.begin_uncorrected_dispatch(4), Some(shot));
        assert!(draw.reserve(5, 5, 9, ()).is_none());
        draw.finish_dispatch(shot, false);
        assert!(draw.readback_is_safe());
        assert!(draw.reserve(5, 5, 9, ()).is_none());
        assert_eq!(draw.begin_save(5), Some(shot));
        draw.finish_save(shot);
        assert!(draw.reserve(6, 6, 9, ()).is_some());
    }

    #[test]
    fn a_discarded_entry_without_a_draw_releases_the_target() {
        let mut draw = ShotLifecycle::<u64, ()>::default();
        assert!(draw.reserve(5, 5, 9, ()).is_some());
        assert!(draw.cancel_unsubmitted());
        assert!(draw.reserve(6, 6, 9, ()).is_some());
    }

    #[test]
    fn a_draw_seen_before_submit_holds_the_target_until_its_exact_return() {
        let now = Instant::now();
        for return_first in [false, true] {
            let mut draw = ShotLifecycle::<u64, ()>::default();
            let shot = draw.reserve(5, 5, 9, ()).unwrap();
            assert_eq!(draw.queue(5, 9, 3, now, 17), Some(shot));
            draw.track_preview_submission(shot);
            for other in 100..180 {
                assert_eq!(draw.observe_early_dispatch(other), Some(shot));
                draw.finish_early_dispatch(shot, other);
            }
            assert!(draw.awaiting_uncorrected_dispatch());
            assert_eq!(draw.observe_early_dispatch(6), Some(shot));
            draw.finish_early_dispatch(shot, 6);
            assert_eq!(draw.observe_early_dispatch(4), Some(shot));
            if return_first {
                draw.finish_early_dispatch(shot, 4);
            }
            draw.submit(shot, now, 3, 4);
            assert_eq!(draw.readback_is_safe(), return_first);
            assert!(draw.begin_dispatch(5, now, 4).is_none());
            if !return_first {
                draw.finish_early_dispatch(shot, 4);
            }
            assert!(draw.readback_is_safe());
            assert!(draw.reserve(6, 6, 9, ()).is_none());
            assert_eq!(draw.begin_save(5), Some(shot));
            assert!(matches!(draw.readback(shot, 9), ShotReadback::Uncorrected));
            draw.finish_save(shot);
            assert!(draw.reserve(6, 6, 9, ()).is_some());
        }
    }

    #[test]
    fn native_queue_checks_both_callback_owners_and_the_token() {
        let mut queue = [0u8; 0x20];
        let mut entries = [0u8; 0x280];
        queue[0x10..0x14].copy_from_slice(&2u32.to_le_bytes());
        queue[0x14..0x18].copy_from_slice(&2u32.to_le_bytes());
        queue[0x18..0x20].copy_from_slice(&(entries.as_mut_ptr() as usize).to_le_bytes());
        for (offset, word) in [
            (0x110, 1),
            (0x118, read_preview as *const () as usize),
            (0x120, 7),
            (0x250, render_preview as *const () as usize),
            (0x258, read_preview as *const () as usize),
            (0x260, 9),
        ] {
            entries[offset..offset + 8].copy_from_slice(&word.to_le_bytes());
        }
        let address = queue.as_ptr() as usize;
        assert_eq!(queue_contains(address, PreviewId(9), false), Some(true));
        assert_eq!(queue_contains(address, PreviewId(7), false), Some(false));
        assert_eq!(queue_contains(address, PreviewId(9), true), Some(false));
        entries[0x250..0x258].fill(0);
        assert_eq!(queue_contains(address, PreviewId(9), true), Some(true));
        queue[0x14..0x18].copy_from_slice(&1u32.to_le_bytes());
        assert_eq!(queue_contains(address, PreviewId(9), true), Some(false));
        queue[0x14..0x18].copy_from_slice(&3u32.to_le_bytes());
        assert_eq!(queue_contains(address, PreviewId(9), true), None);
    }
}
