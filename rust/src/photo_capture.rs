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
    address::{AddressArt, Stamp},
    caller::with_caller,
    capture::{DispatchTicket, PendingReadback, Pose, Vignette, portal_glyphs},
    hooks::{self, Hook},
    memory, openvr_frame,
    optics::{DOF_VARIABLE, FLARE_VARIABLE},
    photo_lens,
    photo_ui::{self, PHOTO_UI},
    render::{self, PHOTO_STAGE, PhotoStage, Scene, Stage},
    settings::{BASE_THUMBNAIL_RESOURCE, PHOTO_RESOURCE, Size},
};

const SIZE_FN: usize = 0x187a870;
const SHUTTER_FN: usize = 0x9915f0;
const DRAW_FN: usize = 0x2dfa350;
const SUBMIT_FN: usize = 0x187bb00;
const DISPATCH_FN: usize = 0x1904310;
const READBACK_FN: usize = 0x2e4bae0;
const SIZE_RETURN: usize = 0x98dcf8;
const PHOTO_RETURN: usize = 0x991964;
const BASE_RETURN: usize = 0x988c52;
const SUBMIT_RETURN: usize = 0x2dfa57c;
const READBACK_RETURN: usize = 0x99240e;
const STAGES: i32 = 0x384;
const ENABLED: i32 = 0x387;
const VARIABLES: i32 = 0x388;
const INTEGER: i32 = 0x389;

type Allocate =
    unsafe extern "system" fn(usize, usize, i32, i32, usize, u8, usize, u32, usize) -> usize;
type Shutter = unsafe extern "system" fn(usize);
type Draw =
    unsafe extern "system" fn(usize, u32, u32, *const Pose, f32, f32, u32, u8, u8, i32) -> usize;
type Submit = unsafe extern "system" fn(usize, u32, u8, u8, u8, i64, i32) -> u64;
type Dispatch = unsafe extern "system" fn(usize);
type Readback = unsafe extern "system" fn(usize, usize, i32, i32, i32) -> usize;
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
static READBACK: AtomicUsize = AtomicUsize::new(0);
thread_local! { static THIS_DRAW: Cell<Option<u64>> = const { Cell::new(None) }; }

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
    dispatch_work: AtomicBool,
    state: Mutex<State>,
}

#[derive(Default)]
struct State {
    next_shot: u64,
    trace: Option<Trace>,
    readback: Option<PendingReadback<PhotoEffects>>,
    stage: PhotoStage,
    executing: bool,
}

struct PhotoEffects {
    address: Option<(String, String)>,
    vignette: u8,
}

#[derive(Default)]
struct Resource {
    handle: AtomicU32,
    retry_at: Mutex<Option<Instant>>,
}

struct Trace {
    id: u64,
    context: usize,
    scene: usize,
    texture: usize,
    source: u32,
    stage: Stage,
    focus: i32,
    lens_flare: bool,
    ticket: DispatchTicket,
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
                find_stage: std::mem::transmute::<usize, Find>(base + 0x1c4090),
                find_variable: std::mem::transmute::<usize, Find>(base + 0x1c4160),
                count: std::mem::transmute::<usize, Count>(base + 0x187da90),
                get: std::mem::transmute::<usize, Get>(base + 0x187db00),
                set: std::mem::transmute::<usize, Set>(base + 0x187dba0),
                lens: std::mem::transmute::<usize, Lens>(base + 0x1886e80),
                resolve: std::mem::transmute::<usize, Resolve>(base + 0x1881950),
                acquire: std::mem::transmute::<usize, Acquire>(base + 0x187cbb0),
                ready: std::mem::transmute::<usize, Ready>(base + 0x187ce70),
                camera_mode: std::mem::transmute::<usize, CameraMode>(base + 0x38c680),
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
    if resource.handle.load(Ordering::Acquire) != 0 {
        return;
    }
    let Ok(mut retry_at) = resource.retry_at.try_lock() else {
        return;
    };
    let now = Instant::now();
    if resource.handle.load(Ordering::Acquire) != 0 || retry_at.is_some_and(|until| until > now) {
        return;
    }
    *retry_at = Some(now + Duration::from_secs(5));

    let name = if base_thumbnail {
        c"PIPELINES/NMSVR_BASE_THUMBNAIL.BIN"
    } else {
        &capture.resource
    };
    let mut handle = 0;
    let mut scratch = [0u8; 64];
    unsafe { (capture.engine.acquire)(&mut handle, 8, name.as_ptr(), 0, 0, scratch.as_mut_ptr()) };
    resource.handle.store(handle, Ordering::Release);
}

pub(crate) fn exit() {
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
    fov: f32,
    aspect: f32,
    pose: Option<Pose>,
    shot: Option<u64>,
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
    let adjusted = capture.and_then(|capture| capture.photo_view(view, caller - capture.base));
    let mut arguments = view;
    if let Some(photo) = &adjusted {
        arguments.fov = photo.fov;
        arguments.aspect = photo.aspect;
        arguments.pipeline = photo.pipeline;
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
        let private = self.photo.handle.load(Ordering::Acquire);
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
        if state.stage.is_pending() {
            return None;
        }
        if caller == BASE_RETURN {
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
        let now = Instant::now();
        if state
            .trace
            .as_ref()
            .is_some_and(|trace| !trace.ticket.expired(now))
        {
            return None;
        }
        let lens = view.lens()?;
        let texture = unsafe { (self.engine.resolve)(view.target, 0) };
        if !state
            .readback
            .as_ref()
            .is_some_and(|shot| shot.scene == scene && shot.texture == texture)
        {
            return None;
        }
        let stage = self.ready_photo(view.pipeline)?;
        let (settings, origin) = game.camera()?;
        let pose = origin.and_then(|origin| {
            let bytes = memory::read::<64>(view.pose.cast()).ok()?;
            let matrix = std::array::from_fn(|i| floats(&bytes[i * 16..i * 16 + 16]));
            Pose(matrix)
                .from_eye(origin)
                .map(|pose| pose.rolled(photo_lens::roll()))
        });
        state.next_shot = state.next_shot.wrapping_add(1);
        let id = state.next_shot;
        state.trace = Some(Trace {
            id,
            context: view.context,
            scene,
            source: view.pipeline,
            texture,
            stage,
            focus: photo_lens::focus().selector(),
            lens_flare: photo_lens::lens_flare(),
            ticket: DispatchTicket::new(now),
        });
        self.refresh_dispatch_work(&state, now);
        Some(PhotoView {
            lens,
            pipeline: stage.pipeline,
            fov: settings.vertical_fov,
            aspect: self.size.aspect(),
            pose,
            shot: Some(id),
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
            fov: projection.vertical_fov,
            aspect: projection.aspect,
            pose: None,
            shot: None,
        })
    }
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
    let ticket = unsafe { original(context, mode, first, second, third, mask, last) };
    if let Some(capture) = CAPTURE.get()
        && caller.checked_sub(capture.base) == Some(SUBMIT_RETURN)
        && let Some(id) = THIS_DRAW.get()
        && let Ok(mut state) = capture.state.lock()
        && let Some(trace) = state
            .trace
            .as_mut()
            .filter(|trace| trace.id == id && trace.context + 8 == context)
    {
        let now = Instant::now();
        trace.ticket.submit(now, ticket);
        capture.refresh_dispatch_work(&state, now);
    }
    ticket
}

extern "system" fn dispatch(command: usize) {
    let original: Dispatch = unsafe { std::mem::transmute(DISPATCH.load(Ordering::Acquire)) };
    let capture = CAPTURE.get();
    let active = capture.is_some_and(|capture| capture.begin_dispatch(command));
    unsafe { original(command) };
    if active
        && let Some(capture) = capture
        && let Ok(mut state) = capture.state.lock()
    {
        let _ = state.stage.restore(&mut capture.engine.clone());
        state.executing = false;
        capture.refresh_dispatch_work(&state, Instant::now());
    }
}

impl Capture {
    // Every writer publishes this hint while holding state.
    fn refresh_dispatch_work(&self, state: &State, now: Instant) {
        let pending = state.stage.is_pending()
            || state
                .trace
                .as_ref()
                .is_some_and(|trace| trace.ticket.can_match(now));
        self.dispatch_work.store(pending, Ordering::Release);
    }

    fn begin_dispatch(&self, command: usize) -> bool {
        if command == 0 || !self.dispatch_work.load(Ordering::Acquire) {
            return false;
        }
        let Ok(mut state) = self.state.lock() else {
            return false;
        };
        if state.executing {
            return false;
        }
        let mut engine = self.engine;
        if state.stage.is_pending() && state.stage.restore(&mut engine).is_err() {
            return false;
        }
        let now = Instant::now();
        if let Some(trace) = &mut state.trace
            && trace.ticket.can_match(now)
            && let Some(address) = command.checked_add(8)
            && let Ok(bytes) = memory::read::<8>(address as *const u8)
            && photo_ui::game().and_then(|game| game.scene()) == Some(trace.scene)
            && trace.ticket.claim(now, u64::from_le_bytes(bytes), false)
        {
            let (source, stage) = (trace.source, trace.stage);
            for (key, value) in [
                (DOF_VARIABLE, trace.focus),
                (FLARE_VARIABLE, i32::from(trace.lens_flare)),
            ] {
                if let Some(index) = engine.variable_index(stage.pipeline, key) {
                    engine.set_variable(stage.pipeline, index, value);
                }
            }
            state.executing = state.stage.activate(&mut engine, source, stage).is_ok();
        }
        self.refresh_dispatch_work(&state, now);
        state.executing
    }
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
    {
        // This stock caller allocates the buffer from the texture format and
        // dimensions, then synchronously reads mip 0, layer 0 before encoding.
        unsafe { capture.complete(texture, data) };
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
        let address = if self.art.is_some()
            && game.menu_visible(ui)
            && game
                .camera()
                .is_some_and(|(settings, _)| settings.options.include_glyphs)
        {
            self.address(scene)
        } else {
            None
        };
        let effects = PhotoEffects {
            address,
            vignette: game.vignette_percent(ui).unwrap_or(0),
        };
        let Ok(mut state) = self.state.lock() else {
            return false;
        };
        PendingReadback::reserve(&mut state.readback, Instant::now(), scene, texture, effects)
    }

    /// Only called from the verified stock save window, which owns the readback.
    unsafe fn complete(&self, texture: usize, data: usize) {
        let Ok(mut state) = self.state.lock() else {
            return;
        };
        if state
            .trace
            .as_ref()
            .is_some_and(|trace| trace.texture == 0 || trace.texture == texture)
        {
            state.trace = None;
            self.refresh_dispatch_work(&state, Instant::now());
        }
        let effects = PendingReadback::take(&mut state.readback, Instant::now(), texture);
        drop(state);
        let Some(effects) = effects else {
            return;
        };
        if data == 0
            || (effects.address.is_none() && effects.vignette == 0)
            || texture.checked_add(0x18).is_none()
        {
            return;
        }
        let Ok(fields) = memory::read::<0x18>(texture as *const u8) else {
            return;
        };
        if fields[1] != 10
            || fields[0x10..0x14] != self.size.width().to_le_bytes()
            || fields[0x14..0x18] != self.size.height().to_le_bytes()
        {
            return;
        }
        let stamp = match (&self.art, effects.address) {
            (Some(art), Some((glyphs, label))) => art.prepare_stamp(&glyphs, &label),
            _ => None,
        };
        if effects.vignette != 0
            && unsafe { self.finish_vignette(data, effects.vignette, stamp.as_ref()) }
        {
            return;
        }
        if let Some(stamp) = stamp {
            // Format 10 allocates width * height * 8 bytes in this stock caller.
            // Copy only the overlay rows into owned memory and never borrow the
            // game's buffer as a Rust slice. Check all reads before any writes.
            let rows = stamp.rows();
            let mut pixels = Vec::new();
            for (offset, length) in rows {
                let Some(address) = data.checked_add(offset) else {
                    return;
                };
                let start = pixels.len();
                pixels.resize(start + length, 0);
                if memory::read_into(address, &mut pixels[start..]).is_err() {
                    return;
                }
            }
            let mut start = 0;
            for (y, (offset, length)) in stamp.rows().enumerate() {
                let row = &mut pixels[start..start + length];
                stamp.blend_row(y as u32, row);
                // The same address passed the checked addition and read above.
                if unsafe { memory::write(data + offset, row) }.is_err() {
                    return;
                }
                start += length;
            }
        }
    }

    /// Uses the same owned readback window as the glyph overlay.
    unsafe fn finish_vignette(&self, data: usize, percent: u8, stamp: Option<&Stamp>) -> bool {
        const SCRATCH_MAX: usize = 1024 * 1024;
        let width = self.size.width() as usize;
        let height = self.size.height() as usize;
        let stride = width * 8;
        let length = height * stride;
        if data.checked_add(length).is_none() {
            return false;
        }
        // The photo shaders write alpha 0.25 or 0.5. Only apply the effect
        // after this pass has removed the game's VR-specific vignette.
        let alpha = (height / 2 * width + width / 2) * 8 + 6;
        let Ok(marker) = memory::read::<2>((data + alpha) as *const u8) else {
            return false;
        };
        if !matches!(u16::from_le_bytes(marker), 0x3400 | 0x3800) {
            return false;
        }
        let strip_rows = height.min((SCRATCH_MAX / stride).max(1));
        let strip_bytes = strip_rows * stride;
        let mut scratch = Vec::new();
        if scratch.try_reserve_exact(strip_bytes).is_err() {
            return false;
        }
        scratch.resize(strip_bytes, 0);
        let vignette = Vignette::new(self.size, percent);
        let mut overlay_rows = stamp
            .into_iter()
            .flat_map(Stamp::rows)
            .enumerate()
            .peekable();
        for start in (0..length).step_by(strip_bytes) {
            let end = (start + strip_bytes).min(length);
            let pixels = &mut scratch[..end - start];
            if memory::read_into(data + start, pixels).is_err() {
                return start != 0;
            }
            vignette.apply_rows(start / stride, pixels);
            if let Some(stamp) = stamp {
                while overlay_rows
                    .peek()
                    .is_some_and(|&(_, (offset, _))| offset < end)
                {
                    let (y, (offset, length)) = overlay_rows.next().unwrap();
                    stamp.blend_row(
                        y as u32,
                        &mut pixels[offset - start..offset - start + length],
                    );
                }
            }
            if unsafe { memory::write(data + start, pixels) }.is_err() {
                // The write may have partially succeeded. Do not stamp the same pixels twice.
                return true;
            }
        }
        true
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
            let transform: Transform = unsafe { std::mem::transmute(self.base + 0x1883070) };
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
                std::mem::transmute::<usize, Compact>(self.base + 0x167d820),
                std::mem::transmute::<usize, Planet>(self.base + 0x2c8920),
                std::mem::transmute::<usize, Galaxy>(self.base + 0x1385aa0),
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
    #[ignore = "requires a supported game and an installed staging directory"]
    fn installs_capture_hooks_and_stamps_the_matching_save_buffer() {
        let game = std::env::var_os("NMSVR_TEST_EXE").unwrap();
        crate::pause::verify_build(Path::new(&game)).unwrap();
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
        for original in [&ALLOCATE, &SHUTTER, &DRAW, &SUBMIT, &DISPATCH, &READBACK] {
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
            assert!(PendingReadback::reserve(
                &mut state.readback,
                Instant::now(),
                1,
                target,
                PhotoEffects {
                    address: Some(("0123456789AB".into(), "ユークリッド銀河".into())),
                    vignette,
                }
            ));
        };
        record(0);
        exit();
        let mut pixels = vec![0u8; size.width() as usize * size.height() as usize * 8];
        let data = pixels.as_mut_ptr() as usize;
        unsafe { capture.complete(target + 1, data) };
        assert!(pixels.iter().all(|&byte| byte == 0));
        unsafe { capture.complete(target, data) };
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
        unsafe { capture.complete(target, data) };
        assert!(pixels.iter().all(|&byte| byte == 0));

        record(100);
        // An inaccessible readback address skips the overlay without an access violation.
        unsafe { capture.complete(target, 1) };

        let pixel = [0x00, 0x3c, 0x00, 0x3c, 0x00, 0x3c, 0x00, 0x38];
        for chunk in pixels.as_chunks_mut::<8>().0 {
            *chunk = pixel;
        }
        record(75);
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
        unsafe { capture.complete(target, data) };
        assert!(pixels == expected);
    }
}
