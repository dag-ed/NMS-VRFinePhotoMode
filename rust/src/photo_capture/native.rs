use std::{
    cell::Cell,
    ffi::{CString, c_char},
    io,
    path::Path,
    sync::{
        Mutex, OnceLock,
        atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering},
    },
    time::{Duration, Instant},
};

use crate::{
    address::AddressArt,
    caller::with_caller,
    capture::{
        Pose,
        lifecycle::{Readback as ShotReadback, ShotId, ShotLifecycle},
        portal_glyphs,
    },
    hooks::{self, Hook},
    memory, openvr_frame,
    optics::{DOF_VARIABLE, FLARE_VARIABLE},
    photo_lens,
    photo_ui::{self, PHOTO_UI},
    render::{self, PHOTO_STAGE, PhotoStage, Scene, Stage},
    settings::{BASE_THUMBNAIL_RESOURCE, PHOTO_RESOURCE, Size},
};

use crate::game_build::edition_186923::capture::*;
mod preview;
use preview::Preview;
pub(crate) use preview::preview_tick;

type Allocate =
    unsafe extern "system" fn(usize, usize, i32, i32, usize, u8, usize, u32, usize) -> usize;
type Shutter = unsafe extern "system" fn(usize);
type Draw =
    unsafe extern "system" fn(usize, u32, u32, *const Pose, f32, f32, u32, u8, u8, i32) -> usize;
type Submit = unsafe extern "system" fn(usize, u32, u8, u8, u8, i64, i32) -> u64;
type Dispatch = unsafe extern "system" fn(usize);
type Readback = unsafe extern "system" fn(usize, usize, i32, i32, i32) -> usize;
type Save = unsafe extern "system" fn(usize) -> usize;
type Find = unsafe extern "system" fn(usize, u32, *const c_char) -> i32;
type Count = unsafe extern "system" fn(u32, i32) -> i32;
type Get = unsafe extern "system" fn(u32, i32, i32, i32) -> i32;
type Set = unsafe extern "system" fn(u32, i32, i32, i32, i32);
type Lens = unsafe extern "system" fn(u32, f32, f32, f32, f32, u8, u8);
type Resolve = unsafe extern "system" fn(u32, i32) -> usize;
type Acquire =
    unsafe extern "system" fn(*mut u32, i32, *const c_char, u64, usize, *mut u8) -> usize;
type Ready = unsafe extern "system" fn(u32) -> u8;
type CameraMode = unsafe extern "system" fn(usize, i32) -> u8;

static CAPTURE: OnceLock<Capture> = OnceLock::new();
static ALLOCATE: AtomicUsize = AtomicUsize::new(0);
static SHUTTER: AtomicUsize = AtomicUsize::new(0);
static DRAW: AtomicUsize = AtomicUsize::new(0);
static SUBMIT: AtomicUsize = AtomicUsize::new(0);
static DISPATCH: AtomicUsize = AtomicUsize::new(0);
static SAVE: AtomicUsize = AtomicUsize::new(0);
static READBACK: AtomicUsize = AtomicUsize::new(0);
thread_local! {
    static THIS_DRAW: Cell<Option<DrawId>> = const { Cell::new(None) };
    static THIS_SAVE: Cell<Option<ShotId>> = const { Cell::new(None) };
}

with_caller!(capture_allocate, allocate, 88, 72, [32, 40, 48, 56, 64],
    (usize, usize, i32, i32, usize, u8, usize, u32, usize) -> usize);
with_caller!(capture_draw, draw, 88, 80, [32, 40, 48, 56, 64, 72],
    (usize, u32, u32, *const Pose, f32, f32, u32, u8, u8, i32) -> usize);
with_caller!(capture_submit, submit, 72, 56, [32, 40, 48],
    (usize, u32, u8, u8, u8, i64, i32) -> u64);
with_caller!(capture_readback, readback, 56, 40, [32],
    (usize, usize, i32, i32, i32) -> usize);

struct Capture {
    base: usize,
    size: Size,
    resource: CString,
    art: Option<AddressArt>,
    engine: Engine,
    photo: Resource,
    base_thumbnail: Resource,
    preview: Preview,
    dispatch_work: AtomicBool,
    state: Mutex<State>,
}

#[derive(Default)]
struct State {
    shots: ShotLifecycle<DrawPlan, PhotoOptions>,
    preview: preview::PreviewState,
    stage: PhotoStage,
    executing: bool,
}

#[derive(Clone, PartialEq)]
struct PhotoEffects {
    address: Option<(String, String)>,
    vignette: u8,
}

#[derive(Clone, PartialEq)]
struct PhotoOptions {
    effects: PhotoEffects,
    origin: Option<[f32; 3]>,
    fov: f32,
    roll: f32,
    focus: i32,
    lens_flare: bool,
}

#[derive(Default)]
struct Resource {
    handle: AtomicU32,
    retry_at: Mutex<Option<Instant>>,
}

#[derive(Clone, Copy)]
struct DrawPlan {
    source: u32,
    stage: Stage,
    focus: i32,
    lens_flare: bool,
}

#[derive(Clone, Copy)]
enum DrawId {
    Photo(ShotId),
    Preview(ShotId),
}

enum RenderCompletion {
    Draw(DrawId, bool),
    ObservedPreview(PreviewObservation),
}

enum PreviewObservation {
    Submitted(ShotId),
    Early(ShotId, u64),
}

impl State {
    fn own_stage_for_dispatch(
        &mut self,
        id: DrawId,
        activate: impl FnOnce(&mut PhotoStage) -> bool,
    ) -> RenderCompletion {
        // Even a failed activation can leave work for this dispatch to
        // restore. Another invocation cannot acquire the stage meanwhile.
        self.executing = true;
        RenderCompletion::Draw(id, activate(&mut self.stage))
    }

    fn observe_preview_dispatch(&mut self, command: u64) -> Option<PreviewObservation> {
        if let Some(id) = self.preview.draw.begin_uncorrected_dispatch(command) {
            return Some(PreviewObservation::Submitted(id));
        }
        let id = self.preview.draw.observe_early_dispatch(command)?;
        Some(PreviewObservation::Early(id, command))
    }

    fn finish_preview_observation(&mut self, observation: PreviewObservation) {
        match observation {
            PreviewObservation::Submitted(id) => self.preview.draw.finish_dispatch(id, false),
            PreviewObservation::Early(id, command) => {
                self.preview.draw.finish_early_dispatch(id, command);
            }
        }
    }
}

#[derive(Clone, Copy)]
struct Engine {
    find_stage: Find,
    find_variable: Find,
    count: Count,
    get: Get,
    set: Set,
    lens: Lens,
    resolve: Resolve,
    acquire: Acquire,
    ready: Ready,
    camera_mode: CameraMode,
}

impl Engine {
    unsafe fn for_build(base: usize) -> Self {
        // Every entry point belongs to the executable verified before installation.
        unsafe {
            Self {
                find_stage: std::mem::transmute::<usize, Find>(base + FIND_STAGE),
                find_variable: std::mem::transmute::<usize, Find>(base + FIND_VARIABLE),
                count: std::mem::transmute::<usize, Count>(base + STAGE_COUNT),
                get: std::mem::transmute::<usize, Get>(base + STAGE_GET),
                set: std::mem::transmute::<usize, Set>(base + STAGE_SET),
                lens: std::mem::transmute::<usize, Lens>(base + SET_LENS),
                resolve: std::mem::transmute::<usize, Resolve>(base + RESOLVE),
                acquire: std::mem::transmute::<usize, Acquire>(base + ACQUIRE),
                ready: std::mem::transmute::<usize, Ready>(base + RESOURCE_READY),
                camera_mode: std::mem::transmute::<usize, CameraMode>(base + CAMERA_MODE),
            }
        }
    }

    fn clean(self, pipeline: u32) -> Option<Stage> {
        let index = self.stage_index(pipeline, PHOTO_STAGE)?;
        (index < self.stage_count(pipeline)).then_some(Stage { pipeline, index })
    }
}

impl Scene for Engine {
    fn stage_count(&self, pipeline: u32) -> i32 {
        unsafe { (self.count)(pipeline, STAGES) }
    }
    fn stage_index(&self, pipeline: u32, name: &str) -> Option<i32> {
        let name = CString::new(name).ok()?;
        let index = unsafe { (self.find_stage)(0, pipeline, name.as_ptr()) };
        (index >= 0).then_some(index)
    }
    fn stage_enabled(&self, stage: Stage) -> i32 {
        unsafe { (self.get)(stage.pipeline, STAGES, stage.index, ENABLED) }
    }
    fn set_stage_enabled(&mut self, stage: Stage, value: i32) {
        unsafe { (self.set)(stage.pipeline, STAGES, stage.index, ENABLED, value) }
    }
    fn variable_index(&self, pipeline: u32, name: &str) -> Option<i32> {
        let name = CString::new(name).ok()?;
        let index = unsafe { (self.find_variable)(0, pipeline, name.as_ptr()) };
        (index >= 0).then_some(index)
    }
    fn variable(&self, pipeline: u32, index: i32) -> i32 {
        unsafe { (self.get)(pipeline, VARIABLES, index, INTEGER) }
    }
    fn set_variable(&mut self, pipeline: u32, index: i32, value: i32) {
        unsafe { (self.set)(pipeline, VARIABLES, index, INTEGER, value) }
    }
}

fn u32_at(address: usize) -> Option<u32> {
    Some(u32::from_le_bytes(memory::read(address as *const u8).ok()?))
}
fn pointer(address: usize) -> Option<usize> {
    let value = usize::from_le_bytes(memory::read(address as *const u8).ok()?);
    (value != 0).then_some(value)
}
fn floats<const N: usize>(bytes: &[u8]) -> [f32; N] {
    std::array::from_fn(|i| f32::from_le_bytes(bytes[i * 4..i * 4 + 4].try_into().unwrap()))
}
fn valid_node(node: u32) -> bool {
    node >> 19 != 0 && node & 0x7ffff != 0x7ffff
}
fn matches_target(ui: usize, target: u32, pipeline: u32) -> bool {
    memory::read::<8>(ui as *const u8).is_ok_and(|data| {
        u64::from_le_bytes(data) == u64::from(target) | (u64::from(pipeline) << 32)
    })
}

pub(crate) fn prepare(base_thumbnail: bool) {
    let Some(capture) = CAPTURE.get() else {
        return;
    };
    let resource = if base_thumbnail {
        &capture.base_thumbnail
    } else {
        &capture.photo
    };
    let name = if base_thumbnail {
        c"PIPELINES/NMSVR_BASE_THUMBNAIL.BIN"
    } else {
        &capture.resource
    };
    capture.prepare_resource(resource, name);
}

impl Capture {
    fn prepare_resource(&self, resource: &Resource, name: &std::ffi::CStr) {
        if resource.handle.load(Ordering::Acquire) != 0 {
            return;
        }
        let Ok(mut retry_at) = resource.retry_at.try_lock() else {
            return;
        };
        let now = Instant::now();
        if resource.handle.load(Ordering::Acquire) != 0 || retry_at.is_some_and(|until| until > now)
        {
            return;
        }
        *retry_at = Some(now + Duration::from_secs(5));

        let mut handle = 0;
        let mut scratch = [0u8; 64];
        unsafe { (self.engine.acquire)(&mut handle, 8, name.as_ptr(), 0, 0, scratch.as_mut_ptr()) };
        resource.handle.store(handle, Ordering::Release);
    }
}

pub(crate) fn exit() {
    preview::close();
    let Some(capture) = CAPTURE.get() else {
        return;
    };
    if let Ok(mut state) = capture.state.lock() {
        // The queued render and readback for an accepted shutter survive exit.
        if !state.executing {
            let _ = state.stage.restore(&mut capture.engine.clone());
        }
        capture.refresh_dispatch_work(&state, Instant::now());
    }
}

extern "system" fn allocate(
    out: usize,
    name: usize,
    mut width: i32,
    mut height: i32,
    depth: usize,
    format: u8,
    flags: usize,
    kind: u32,
    descriptor: usize,
    caller: usize,
) -> usize {
    let original: Allocate = unsafe { std::mem::transmute(ALLOCATE.load(Ordering::Acquire)) };
    if let Some(capture) = CAPTURE.get()
        && caller.checked_sub(capture.base) == Some(SIZE_RETURN)
        && (format, flags, kind) == (10, 0x1142, 2)
        && photo_ui::game().and_then(|game| game.scene()).is_some()
    {
        width = capture.size.width() as i32;
        height = capture.size.height() as i32;
    }
    unsafe {
        original(
            out, name, width, height, depth, format, flags, kind, descriptor,
        )
    }
}

extern "system" fn shutter(ui: usize) {
    let original: Shutter = unsafe { std::mem::transmute(SHUTTER.load(Ordering::Acquire)) };
    if let Some(capture) = CAPTURE.get()
        && let Some(game) = photo_ui::game()
        && let Some(scene) = game.scene()
        && ui == scene + PHOTO_UI
        && game.photo_active(scene, true)
    {
        if !u32_at(ui + 0x74).is_some_and(|source| capture.ready_photo(source).is_some()) {
            openvr_frame::notify_photo(
                c"Photo renderer is not ready. Try again or check the installation.",
            );
            return;
        }
        if !capture.reserve_shutter(game, scene, ui) {
            openvr_frame::notify_photo(
                c"Still processing the previous photo. Try again in a moment.",
            );
            return;
        }
    }
    unsafe { original(ui) };
}

#[derive(Clone, Copy)]
struct View {
    context: usize,
    pipeline: u32,
    target: u32,
    pose: *const Pose,
    fov: f32,
    aspect: f32,
    mode: u32,
    option: u8,
    hmd: u8,
    last: i32,
}

struct OriginalLens {
    camera: u32,
    near: f32,
    far: f32,
    view: View,
}
struct PhotoView {
    lens: OriginalLens,
    pipeline: u32,
    target: u32,
    fov: f32,
    aspect: f32,
    pose: Option<Pose>,
    shot: Option<DrawId>,
}

impl View {
    fn lens(self) -> Option<OriginalLens> {
        let camera = u32_at(self.context + 8).filter(|camera| valid_node(*camera))?;
        let [near, far] = floats(&memory::read::<8>((self.context + 0x3c) as *const u8).ok()?);
        (near > 0.0
            && near < far
            && far.is_finite()
            && self.fov.is_finite()
            && self.aspect.is_finite())
        .then_some(OriginalLens {
            camera,
            near,
            far,
            view: self,
        })
    }

    unsafe fn call(self, original: Draw) -> usize {
        unsafe {
            original(
                self.context,
                self.pipeline,
                self.target,
                self.pose,
                self.fov,
                self.aspect,
                self.mode,
                self.option,
                self.hmd,
                self.last,
            )
        }
    }
}

extern "system" fn draw(
    context: usize,
    pipeline: u32,
    target: u32,
    pose: *const Pose,
    fov: f32,
    aspect: f32,
    mode: u32,
    option: u8,
    hmd: u8,
    last: i32,
    caller: usize,
) -> usize {
    let original: Draw = unsafe { std::mem::transmute(DRAW.load(Ordering::Acquire)) };
    let view = View {
        context,
        pipeline,
        target,
        pose,
        fov,
        aspect,
        mode,
        option,
        hmd,
        last,
    };
    let capture = CAPTURE.get().filter(|capture| {
        matches!(
            caller.checked_sub(capture.base),
            Some(PHOTO_RETURN | BASE_RETURN)
        )
    });
    let preview_id = capture
        .filter(|capture| caller - capture.base == PHOTO_RETURN)
        .and_then(|_| preview::REQUEST.get());
    let adjusted = capture.and_then(|capture| match preview_id {
        Some(id) => capture.preview_view(view, id),
        None => capture.photo_view(view, caller - capture.base),
    });
    if preview_id.is_some() && adjusted.is_none() {
        return 0;
    }
    let mut arguments = view;
    if let Some(photo) = &adjusted {
        arguments.fov = photo.fov;
        arguments.aspect = photo.aspect;
        arguments.pipeline = photo.pipeline;
        arguments.target = photo.target;
        arguments.pose = photo
            .pose
            .as_ref()
            .map_or(view.pose, |pose| pose as *const _);
        arguments.hmd = 0;
    }
    let previous = THIS_DRAW.replace(adjusted.as_ref().and_then(|view| view.shot));
    let result = unsafe { arguments.call(original) };
    THIS_DRAW.set(previous);
    if let (Some(capture), Some(photo)) = (capture, adjusted) {
        let lens = photo.lens;
        unsafe {
            (capture.engine.lens)(
                lens.camera,
                lens.view.fov,
                lens.view.aspect,
                lens.near,
                lens.far,
                lens.view.option,
                lens.view.hmd,
            )
        };
    }
    result
}

impl Capture {
    fn ready_photo(&self, source: u32) -> Option<Stage> {
        self.ready_resource(&self.photo, source)
    }

    fn ready_resource(&self, resource: &Resource, source: u32) -> Option<Stage> {
        let private = resource.handle.load(Ordering::Acquire);
        if source == 0
            || private == 0
            || private == source
            || unsafe { (self.engine.ready)(private) } == 0
        {
            return None;
        }
        let source_count = self.engine.stage_count(source);
        if source_count < 0 || source_count.checked_add(1) != Some(self.engine.stage_count(private))
        {
            return None;
        }
        let stage = self.engine.clean(private)?;
        (self.engine.stage_enabled(stage) == 0
            && self.engine.variable_index(private, DOF_VARIABLE).is_some()
            && self
                .engine
                .variable_index(private, FLARE_VARIABLE)
                .is_some())
        .then_some(stage)
    }

    fn photo_view(&self, view: View, caller: usize) -> Option<PhotoView> {
        if view.hmd == 0 || view.pose.is_null() {
            return None;
        }
        let game = photo_ui::game()?;
        let scene = game.scene()?;
        if view.context != scene + 0x930df0 {
            return None;
        }
        let mut state = self.state.lock().ok()?;
        if caller == BASE_RETURN {
            if state.stage.is_pending() {
                return None;
            }
            return self.base_view(
                scene,
                self.base_thumbnail.handle.load(Ordering::Acquire),
                view,
            );
        }
        if !game.photo_active(scene, false)
            || !matches_target(scene + PHOTO_UI + 0x70, view.target, view.pipeline)
        {
            return None;
        }
        let lens = view.lens()?;
        let texture = unsafe { (self.engine.resolve)(view.target, 0) };
        let options = state.shots.effects(scene, texture)?;
        let stage = self.ready_photo(view.pipeline)?;
        let pose = adjusted_pose(view.pose, options);
        let fov = options.fov;
        let draw = DrawPlan {
            source: view.pipeline,
            stage,
            focus: options.focus,
            lens_flare: options.lens_flare,
        };
        let now = Instant::now();
        let id = state
            .shots
            .queue(scene, texture, view.context + 8, now, draw)?;
        self.refresh_dispatch_work(&state, now);
        Some(PhotoView {
            lens,
            pipeline: stage.pipeline,
            target: view.target,
            fov,
            aspect: self.size.aspect(),
            pose,
            shot: Some(DrawId::Photo(id)),
        })
    }

    fn base_view(&self, scene: usize, private: u32, view: View) -> Option<PhotoView> {
        let owner = scene + 0x87f9e0 + 0x209b0;
        if view.pose as usize != owner + 0x10
            || view.mode != 1
            || view.option != 0
            || !matches_target(owner, view.target, view.pipeline)
            || private == 0
            || private == view.pipeline
            || unsafe { (self.engine.ready)(private) } == 0
        {
            return None;
        }
        let texture = unsafe { (self.engine.resolve)(view.target, 0) };
        if texture == 0
            || u32_at(texture + 0x10) != Some(Size::BASE_THUMBNAIL.width())
            || u32_at(texture + 0x14) != Some(Size::BASE_THUMBNAIL.height())
        {
            return None;
        }
        let lens = view.lens()?;
        let clean = self.engine.clean(private)?;
        let index = self
            .engine
            .stage_index(private, "UI")
            .filter(|index| *index < self.engine.stage_count(private))?;
        let ui = Stage {
            pipeline: private,
            index,
        };
        let manager = scene + 0x92ce30;
        let mode = |mode| unsafe { (self.engine.camera_mode)(manager, mode) } != 0;
        let desktop_mode = if mode(6) || mode(7) {
            0
        } else if mode(5) {
            5
        } else if mode(4) {
            4
        } else {
            0
        };
        let third = if desktop_mode != 0 {
            memory::read::<1>((scene + 0x28335) as *const u8).ok()?[0] != 0
        } else {
            false
        };
        let angle = |offset| u32_at(self.base + offset).map(f32::from_bits);
        let first = if desktop_mode == 4 && third {
            angle(0x504d2b0)?
        } else {
            view.fov
        };
        let third_fov = if desktop_mode == 5 && !third {
            angle(0x504d300)?
        } else {
            view.fov
        };
        let projection = render::base_projection(view.fov, third, desktop_mode, first, third_fov)?;
        let mut engine = self.engine;
        render::copy_capture_state(&mut engine, view.pipeline, private, false).ok()?;
        engine.set_stage_enabled(ui, 0);
        engine.set_stage_enabled(clean, 1);
        Some(PhotoView {
            lens,
            pipeline: private,
            target: view.target,
            fov: projection.vertical_fov,
            aspect: projection.aspect,
            pose: None,
            shot: None,
        })
    }
}

fn adjusted_pose(pose: *const Pose, options: &PhotoOptions) -> Option<Pose> {
    let bytes = memory::read::<64>(pose.cast()).ok()?;
    let matrix = std::array::from_fn(|i| floats(&bytes[i * 16..i * 16 + 16]));
    Pose(matrix)
        .from_eye(options.origin.unwrap_or([0.0; 3]))
        .map(|pose| pose.rolled(options.roll))
}

extern "system" fn submit(
    context: usize,
    mode: u32,
    first: u8,
    second: u8,
    third: u8,
    mask: i64,
    last: i32,
    caller: usize,
) -> u64 {
    let original: Submit = unsafe { std::mem::transmute(SUBMIT.load(Ordering::Acquire)) };
    let tracked = CAPTURE
        .get()
        .filter(|capture| caller.checked_sub(capture.base) == Some(SUBMIT_RETURN))
        .and_then(|capture| THIS_DRAW.get().map(|id| (capture, id)));
    if let Some((capture, DrawId::Preview(id))) = tracked
        && let Ok(mut state) = capture.state.lock()
    {
        // Observe render returns only during this native submission, even if
        // it processes unrelated commands before it returns the exact ticket.
        state.preview.draw.track_preview_submission(id);
        capture.refresh_dispatch_work(&state, Instant::now());
    }
    let ticket = unsafe { original(context, mode, first, second, third, mask, last) };
    if let Some((capture, id)) = tracked
        && let Ok(mut state) = capture.state.lock()
    {
        let now = Instant::now();
        match id {
            DrawId::Photo(id) => state.shots.submit(id, now, context, ticket),
            DrawId::Preview(id) => state.preview.draw.submit(id, now, context, ticket),
        }
        capture.refresh_dispatch_work(&state, now);
    }
    ticket
}

extern "system" fn dispatch(command: usize) {
    let original: Dispatch = unsafe { std::mem::transmute(DISPATCH.load(Ordering::Acquire)) };
    let capture = CAPTURE.get();
    let drawing = capture.and_then(|capture| capture.begin_dispatch(command));
    unsafe { original(command) };
    if let Some(completion) = drawing
        && let Some(capture) = capture
        && let Ok(mut state) = capture.state.lock()
    {
        match completion {
            RenderCompletion::Draw(id, corrected) => {
                let _ = state.stage.restore(&mut capture.engine.clone());
                state.executing = false;
                match id {
                    DrawId::Photo(id) => state.shots.finish_dispatch(id, corrected),
                    DrawId::Preview(id) => state.preview.draw.finish_dispatch(id, corrected),
                }
            }
            RenderCompletion::ObservedPreview(observation) => {
                state.finish_preview_observation(observation);
            }
        }
        capture.refresh_dispatch_work(&state, Instant::now());
    }
}

impl Capture {
    // Every writer publishes this hint while holding state.
    fn refresh_dispatch_work(&self, state: &State, now: Instant) {
        let pending = state.stage.is_pending()
            || state.shots.awaiting_dispatch(now)
            || state.preview.draw.awaiting_dispatch(now)
            || state.preview.draw.awaiting_uncorrected_dispatch();
        self.dispatch_work.store(pending, Ordering::Release);
    }

    fn begin_dispatch(&self, command: usize) -> Option<RenderCompletion> {
        if command == 0 || !self.dispatch_work.load(Ordering::Acquire) {
            return None;
        }
        let mut state = self.state.lock().ok()?;
        let now = Instant::now();
        let drawing = (|| {
            let bytes = memory::read::<8>(command.checked_add(8)? as *const u8).ok()?;
            let ticket = u64::from_le_bytes(bytes);
            let mut engine = self.engine;
            if state.executing
                || state.stage.is_pending() && state.stage.restore(&mut engine).is_err()
            {
                return state
                    .observe_preview_dispatch(ticket)
                    .map(RenderCompletion::ObservedPreview);
            }
            let adjusted = photo_ui::game()
                .and_then(photo_ui::Game::scene)
                .and_then(|scene| {
                    state
                        .shots
                        .begin_dispatch(scene, now, ticket)
                        .map(|(id, draw)| (DrawId::Photo(id), draw))
                        .or_else(|| {
                            state
                                .preview
                                .draw
                                .begin_dispatch(scene, now, ticket)
                                .map(|(id, draw)| (DrawId::Preview(id), draw))
                        })
                });
            let Some((id, draw)) = adjusted else {
                return state
                    .observe_preview_dispatch(ticket)
                    .map(RenderCompletion::ObservedPreview);
            };
            let (source, stage) = (draw.source, draw.stage);
            Some(state.own_stage_for_dispatch(id, |stage_state| {
                stage_state
                    .activate(&mut engine, source, stage, draw.focus, draw.lens_flare)
                    .is_ok()
            }))
        })();
        self.refresh_dispatch_work(&state, now);
        drawing
    }
}

extern "system" fn save(ui: usize) -> usize {
    let original: Save = unsafe { std::mem::transmute(SAVE.load(Ordering::Acquire)) };
    let capture = CAPTURE.get();
    let id = capture.and_then(|capture| capture.state.lock().ok()?.shots.begin_save(ui));
    let previous = THIS_SAVE.replace(id);
    let result = unsafe { original(ui) };
    THIS_SAVE.set(previous);
    if let (Some(capture), Some(id)) = (capture, id)
        && let Ok(mut state) = capture.state.lock()
    {
        state.shots.finish_save(id);
        capture.refresh_dispatch_work(&state, Instant::now());
    }
    result
}

extern "system" fn readback(
    texture: usize,
    data: usize,
    level: i32,
    layer: i32,
    flag: i32,
    caller: usize,
) -> usize {
    let original: Readback = unsafe { std::mem::transmute(READBACK.load(Ordering::Acquire)) };
    let result = unsafe { original(texture, data, level, layer, flag) };
    if let Some(capture) = CAPTURE.get()
        && caller.checked_sub(capture.base) == Some(READBACK_RETURN)
        && (level, layer, flag) == (0, 0, 0)
        && texture != 0
        && let Some(id) = THIS_SAVE.get()
    {
        // This stock caller allocates the buffer from the texture format and
        // dimensions, then synchronously reads mip 0, layer 0 before encoding.
        unsafe { capture.complete(id, texture, data) };
    }
    result
}

impl Capture {
    fn reserve_shutter(&self, game: &photo_ui::Game, scene: usize, ui: usize) -> bool {
        let Some(target) = u32_at(ui + 0x70).filter(|target| *target != 0) else {
            return false;
        };
        let texture = unsafe { (self.engine.resolve)(target, 0) };
        if texture == 0 {
            return false;
        }
        let Some(options) = self.options(game, scene, ui) else {
            return false;
        };
        let Ok(mut state) = self.state.lock() else {
            return false;
        };
        state.shots.reserve(scene, ui, texture, options).is_some()
    }

    fn options(&self, game: &photo_ui::Game, scene: usize, ui: usize) -> Option<PhotoOptions> {
        let (mut options, include_address) = self.optics(game, ui)?;
        if include_address {
            options.effects.address = self.address(scene);
        }
        Some(options)
    }

    fn optics(&self, game: &photo_ui::Game, ui: usize) -> Option<(PhotoOptions, bool)> {
        let (settings, origin) = game.camera()?;
        Some((
            PhotoOptions {
                effects: PhotoEffects {
                    address: None,
                    vignette: game.vignette_percent(ui).unwrap_or(0),
                },
                origin,
                fov: settings.vertical_fov,
                roll: photo_lens::roll(),
                focus: photo_lens::focus().selector(),
                lens_flare: photo_lens::lens_flare(),
            },
            self.art.is_some() && game.menu_visible(ui) && settings.options.include_glyphs,
        ))
    }

    /// Only called from the verified stock save window, which owns the readback.
    unsafe fn complete(&self, id: ShotId, texture: usize, data: usize) {
        let Ok(mut state) = self.state.lock() else {
            return;
        };
        let outcome = state.shots.readback(id, texture);
        drop(state);
        let effects = match outcome {
            ShotReadback::Corrected(options) => options.effects,
            ShotReadback::Unrelated => return,
            ShotReadback::Uncorrected => {
                openvr_frame::notify_photo(
                    c"Photo correction did not complete. The game will save its uncorrected image.",
                );
                return;
            }
        };
        let stamp = match (&self.art, effects.address) {
            (Some(art), Some((glyphs, label))) => art.prepare_stamp(&glyphs, &label),
            _ => None,
        };
        // The owner and readback call site were verified in the native hooks.
        unsafe {
            super::readback::apply(texture, data, self.size, effects.vignette, stamp.as_ref())
        };
    }

    fn address(&self, scene: usize) -> Option<(String, String)> {
        #[repr(C, align(16))]
        struct Point([f32; 4]);
        type Compact = unsafe extern "system" fn(*mut [u16; 6]) -> usize;
        type Transform = unsafe extern "system" fn(u32, *mut Pose);
        type Planet = unsafe extern "system" fn(usize, *const Point) -> usize;
        type Galaxy = unsafe extern "system" fn(i32, u8, *mut u8, *mut u8) -> usize;
        let mut compact = [0u16; 6];
        let system = pointer(scene + 0x72b6b0)?;
        let node = u32_at(scene + 0x72cf60)?;
        let position = if valid_node(node) {
            let transform: Transform = unsafe { std::mem::transmute(self.base + TRANSFORM) };
            let mut pose = Pose([[0.0; 4]; 4]);
            unsafe { transform(node, &mut pose) };
            pose.0[3]
        } else {
            let lanes: [f32; 8] =
                floats(&memory::read::<32>((scene + 0x72d1c0) as *const u8).ok()?);
            std::array::from_fn(|index| lanes[index] + lanes[index + 4])
        };
        if !position.iter().all(|value| value.is_finite()) {
            return None;
        }
        let (get_compact, get_planet, get_galaxy): (Compact, Planet, Galaxy) = unsafe {
            (
                std::mem::transmute::<usize, Compact>(self.base + COMPACT_ADDRESS),
                std::mem::transmute::<usize, Planet>(self.base + PLANET_FOR_POINT),
                std::mem::transmute::<usize, Galaxy>(self.base + GALAXY_NAME),
            )
        };
        unsafe { get_compact(&mut compact) };
        let planet = unsafe { get_planet(system, &Point(position)) };
        if planet == 0 {
            return None;
        }
        let index = u16::from_le_bytes(memory::read((planet + 0x50) as *const u8).ok()?);
        let (mut name, mut fallback) = ([0u8; 128], [0u8; 128]);
        unsafe {
            get_galaxy(
                i32::from(compact[5]),
                1,
                name.as_mut_ptr(),
                fallback.as_mut_ptr(),
            )
        };
        let selected = if name[0] != 0 { &name } else { &fallback };
        let length = selected.iter().position(|byte| *byte == 0)?;
        let label = std::str::from_utf8(&selected[..length]).ok()?.to_owned();
        (!label.is_empty()).then(|| (portal_glyphs(compact, index), label))
    }
}

pub(crate) unsafe fn install(
    base: usize,
    assets: &Path,
    game_data: &Path,
    size: Size,
) -> io::Result<()> {
    let renderer = game_data.join("MODS/NMSVR_FinePhotoMode_Rust");
    if !renderer.join(PHOTO_RESOURCE).is_file() || !renderer.join(BASE_THUMBNAIL_RESOURCE).is_file()
    {
        return Err(io::Error::other(
            "Prepared photo and base pipelines are missing",
        ));
    }
    for (after, target) in [
        (SIZE_RETURN, SIZE_FN),
        (PHOTO_RETURN, DRAW_FN),
        (BASE_RETURN, DRAW_FN),
        (SUBMIT_RETURN, SUBMIT_FN),
        (READBACK_RETURN, READBACK_FN),
        (SCREENSHOT_QUEUE_RETURN, SCREENSHOT_QUEUE),
        (QUEUE_SCREENSHOT_RETURN, QUEUE_SCREENSHOT),
        (UPDATE_SCREENSHOTS_RETURN, UPDATE_SCREENSHOTS),
    ] {
        let call = memory::read::<5>((base + after - 5) as *const u8)?;
        if call[0] != 0xe8
            || after.checked_add_signed(i32::from_le_bytes(call[1..].try_into().unwrap()) as isize)
                != Some(target)
        {
            return Err(io::Error::other(
                "A stock photo call site did not match the supported build",
            ));
        }
    }
    let capture = Capture {
        base,
        size,
        resource: CString::new(PHOTO_RESOURCE).map_err(io::Error::other)?,
        art: AddressArt::load(assets, size).ok(),
        engine: unsafe { Engine::for_build(base) },
        photo: Resource::default(),
        base_thumbnail: Resource::default(),
        preview: Preview::new(
            size,
            renderer.join(crate::settings::PREVIEW_RESOURCE).is_file(),
        ),
        dispatch_work: AtomicBool::new(false),
        state: Mutex::new(State::default()),
    };
    unsafe {
        hooks::install(&[
            Hook {
                target: base + SIZE_FN,
                detour: capture_allocate as *const () as usize,
                original: &ALLOCATE,
            },
            Hook {
                target: base + SHUTTER_FN,
                detour: shutter as *const () as usize,
                original: &SHUTTER,
            },
            Hook {
                target: base + DRAW_FN,
                detour: capture_draw as *const () as usize,
                original: &DRAW,
            },
            Hook {
                target: base + SUBMIT_FN,
                detour: capture_submit as *const () as usize,
                original: &SUBMIT,
            },
            Hook {
                target: base + DISPATCH_FN,
                detour: dispatch as *const () as usize,
                original: &DISPATCH,
            },
            Hook {
                target: base + READBACK_FN,
                detour: capture_readback as *const () as usize,
                original: &READBACK,
            },
            Hook {
                target: base + SAVE_FN,
                detour: save as *const () as usize,
                original: &SAVE,
            },
            preview::update_hook(base),
        ])
    }?;
    CAPTURE
        .set(capture)
        .map_err(|_| io::Error::other("Photo capture already initialized"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::capture::apply_vignette;
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::System::LibraryLoader::{DONT_RESOLVE_DLL_REFERENCES, LoadLibraryExW};

    #[test]
    fn observing_an_uncorrected_preview_preserves_the_stage_owner() {
        let mut state = State {
            executing: true,
            ..State::default()
        };
        let now = Instant::now();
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
        let preview = &mut state.preview.draw;
        let shot = preview.reserve(1, 2, 3, options).unwrap();
        let draw = DrawPlan {
            source: 4,
            stage: Stage {
                pipeline: 5,
                index: 0,
            },
            focus: 0,
            lens_flare: false,
        };
        assert_eq!(preview.queue(1, 3, 6, now, draw), Some(shot));
        preview.submit(shot, now, 6, 7);
        assert!(state.observe_preview_dispatch(99).is_none());
        assert!(matches!(
            state.observe_preview_dispatch(7),
            Some(PreviewObservation::Submitted(id)) if id == shot
        ));
        state.finish_preview_observation(PreviewObservation::Submitted(shot));
        assert!(state.executing);
        assert!(state.preview.draw.readback_is_safe());
        assert_eq!(state.preview.draw.begin_save(2), Some(shot));
        assert!(matches!(
            state.preview.draw.readback(shot, 3),
            ShotReadback::Uncorrected
        ));
        state.preview.draw.finish_save(shot);
        assert!(!state.preview.draw.is_active());
    }

    #[test]
    fn failed_stage_activation_keeps_its_restore_owner_until_dispatch_returns() {
        let mut state = State::default();
        let shot = ShotLifecycle::<(), ()>::default()
            .reserve(1, 2, 3, ())
            .unwrap();
        assert!(matches!(
            state.own_stage_for_dispatch(DrawId::Preview(shot), |_| false),
            RenderCompletion::Draw(DrawId::Preview(id), false) if id == shot
        ));
        assert!(state.executing);
    }

    #[test]
    #[ignore = "requires a supported game and an installed staging directory"]
    fn installs_capture_hooks_and_stamps_the_matching_save_buffer() {
        let game = std::env::var_os("NMSVR_TEST_EXE").unwrap();
        crate::game_build::verify(Path::new(&game)).unwrap();
        let root = std::path::PathBuf::from(std::env::var_os("NMSVR_TEST_STAGE").unwrap());
        let package = root.join("Binaries/NMSVR_FinePhotoMode_Rust");
        let size =
            Size::parse(&std::fs::read_to_string(package.join("dll-photo-size.txt")).unwrap())
                .unwrap();
        let game: Vec<u16> = game.encode_wide().chain(Some(0)).collect();
        // The game is loaded as a PE image without running any game code.
        let mapped = unsafe {
            LoadLibraryExW(
                game.as_ptr(),
                std::ptr::null_mut(),
                DONT_RESOLVE_DLL_REFERENCES,
            )
        };
        assert!(!mapped.is_null(), "{}", io::Error::last_os_error());
        unsafe {
            install(
                mapped as usize,
                &package.join("vr_photo/assets"),
                &root.join("GAMEDATA"),
                size,
            )
        }
        .unwrap();
        for original in [
            &ALLOCATE, &SHUTTER, &DRAW, &SUBMIT, &DISPATCH, &READBACK, &SAVE,
        ] {
            assert_ne!(original.load(Ordering::Acquire), 0);
        }
        let capture = CAPTURE.get().unwrap();
        let mut texture = [0u8; 0x18];
        texture[1] = 10;
        texture[0x10..0x14].copy_from_slice(&size.width().to_le_bytes());
        texture[0x14..0x18].copy_from_slice(&size.height().to_le_bytes());
        let target = texture.as_ptr() as usize;
        let record = |vignette| {
            let mut state = capture.state.lock().unwrap();
            let now = Instant::now();
            let options = PhotoOptions {
                effects: PhotoEffects {
                    address: Some(("0123456789AB".into(), "ユークリッド銀河".into())),
                    vignette,
                },
                origin: None,
                fov: 60.0,
                roll: 0.0,
                focus: 0,
                lens_flare: false,
            };
            let id = state.shots.reserve(1, 2, target, options).unwrap();
            let draw = DrawPlan {
                source: 1,
                stage: Stage {
                    pipeline: 2,
                    index: 1,
                },
                focus: 0,
                lens_flare: false,
            };
            assert_eq!(state.shots.queue(1, target, 3, now, draw), Some(id));
            state.shots.submit(id, now, 3, 100);
            assert!(state.shots.begin_dispatch(1, now, 100).is_some());
            state.shots.finish_dispatch(id, true);
            assert_eq!(state.shots.begin_save(2), Some(id));
            id
        };
        let finish = |id| capture.state.lock().unwrap().shots.finish_save(id);
        let id = record(0);
        exit();
        let mut pixels = vec![0u8; size.width() as usize * size.height() as usize * 8];
        let data = pixels.as_mut_ptr() as usize;
        unsafe { capture.complete(id, target + 1, data) };
        assert!(pixels.iter().all(|&byte| byte == 0));
        unsafe { capture.complete(id, target, data) };
        let mut expected = vec![0; pixels.len()];
        assert!(capture.art.as_ref().unwrap().stamp(
            &mut expected,
            size,
            "0123456789AB",
            "ユークリッド銀河"
        ));
        assert!(pixels == expected);
        assert!(
            pixels
                .as_chunks::<8>()
                .0
                .iter()
                .all(|pixel| pixel[6] == 0 && pixel[7] == 0)
        );
        pixels.fill(0);
        unsafe { capture.complete(id, target, data) };
        assert!(pixels.iter().all(|&byte| byte == 0));
        finish(id);

        let id = record(100);
        // An inaccessible readback address skips the overlay without an access violation.
        unsafe { capture.complete(id, target, 1) };
        finish(id);

        let pixel = [0x00, 0x3c, 0x00, 0x3c, 0x00, 0x3c, 0x00, 0x38];
        for chunk in pixels.as_chunks_mut::<8>().0 {
            *chunk = pixel;
        }
        let id = record(75);
        let mut expected = pixels.clone();
        apply_vignette(&mut expected, size, 75);
        assert!(capture.art.as_ref().unwrap().stamp(
            &mut expected,
            size,
            "0123456789AB",
            "ユークリッド銀河"
        ));
        // Exiting photo mode must keep the effect assigned to this readback.
        exit();
        unsafe { capture.complete(id, target, data) };
        assert!(pixels == expected);
    }
}
