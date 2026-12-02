//! Adapter for the game's HMD framebuffer transition at the end of VR rendering.
use std::{
    io,
    sync::{
        Mutex,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
};

use ash::vk::{self, Handle};

use crate::{
    caller::with_caller,
    game_build::edition_187408::display as game,
    hooks::{self, Hook},
    memory,
};

use super::{
    CONTENT, VISIBLE,
    vulkan::{Gpu, StereoImage},
};

static BASE: AtomicUsize = AtomicUsize::new(0);
static ORIGINAL: AtomicUsize = AtomicUsize::new(0);
static DESTROY_IMAGE: AtomicUsize = AtomicUsize::new(0);
static DESTROY_DEVICE: AtomicUsize = AtomicUsize::new(0);
static REPORTED: AtomicBool = AtomicBool::new(false);
static GPU: Mutex<Option<Gpu>> = Mutex::new(None);

type Transition = unsafe extern "system" fn(usize, vk::Image, usize, i32, u8, u32, u32, u8);
type CurrentVr = unsafe extern "system" fn() -> usize;

pub(crate) unsafe fn install(base: usize) -> io::Result<()> {
    BASE.store(base, Ordering::Release);
    unsafe {
        hooks::install(&[Hook {
            target: base + game::TRANSITION_IMAGE,
            detour: transition_hook as *const () as usize,
            original: &ORIGINAL,
        }])
    }
}

fn final_transition(caller: usize, layout: vk::ImageLayout, next: vk::ImageLayout) -> bool {
    caller == game::FINALIZE_VR_RETURN
        && layout == vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL
        && next == vk::ImageLayout::TRANSFER_SRC_OPTIMAL
}

with_caller!(transition_hook, transition, 72, 64, [32, 40, 48, 56],
    (usize, vk::Image, usize, i32, u8, u32, u32, u8) -> ());

#[allow(clippy::too_many_arguments)]
unsafe extern "system" fn transition(
    context: usize,
    image: vk::Image,
    state: usize,
    next: i32,
    depth: u8,
    mip: u32,
    levels: u32,
    force: u8,
    caller: usize,
) {
    let original: Transition = unsafe { std::mem::transmute(ORIGINAL.load(Ordering::Acquire)) };
    let base = BASE.load(Ordering::Relaxed);
    let caller = caller.wrapping_sub(base);
    let target = (caller == game::FINALIZE_VR_RETURN
        && VISIBLE.load(Ordering::Acquire)
        && depth == 0
        && mip == 0
        && levels == u32::MAX
        && force == 1)
        .then(|| target(base, context, state, image, caller, next))
        .flatten();
    unsafe { original(context, image, state, next, depth, mip, levels, force) };
    if let Some((command, target)) = target {
        unsafe { composite(base, command, target) };
    }
}

fn read_address(address: usize) -> Option<usize> {
    memory::read(address as *const u8)
        .ok()
        .map(usize::from_le_bytes)
}

fn target(
    base: usize,
    context: usize,
    state: usize,
    image: vk::Image,
    caller: usize,
    next: i32,
) -> Option<(vk::CommandBuffer, StereoImage)> {
    let layouts = read_address(state.checked_add(game::IMAGE_LAYOUTS)?)?;
    let old = i32::from_le_bytes(memory::read(layouts as *const u8).ok()?);
    if !final_transition(
        caller,
        vk::ImageLayout::from_raw(old),
        vk::ImageLayout::from_raw(next),
    ) || read_address(context.checked_add(game::PARENT_CONTEXT)?)? != 0
    {
        return None;
    }
    let command = vk::CommandBuffer::from_raw(read_address(context + game::COMMAND_BUFFER)? as u64);
    if command == vk::CommandBuffer::null() {
        return None;
    }
    // This is the same VR state getter called by the native render thread
    // before invoking the final transition. The stock stereo submission uses
    // these two float dimensions and a single-sample RGBA8 combined image.
    let current: CurrentVr = unsafe { std::mem::transmute(base + game::CURRENT_VR) };
    let extent = unsafe { current() }.checked_add(game::STEREO_EXTENT)?;
    let [w0, w1, w2, w3, h0, h1, h2, h3] = memory::read(extent as *const u8).ok()?;
    let width = f32::from_le_bytes([w0, w1, w2, w3]) as u32;
    let height = f32::from_le_bytes([h0, h1, h2, h3]) as u32;
    let target = StereoImage {
        image,
        device: vk::Device::from_raw(read_address(base + game::CURRENT_DEVICE)? as u64),
        physical: vk::PhysicalDevice::from_raw(read_address(base + game::PHYSICAL_DEVICE)? as u64),
        width,
        height,
    };
    target.supported().then_some((command, target))
}

unsafe fn composite(base: usize, command: vk::CommandBuffer, target: StereoImage) {
    let (eyes, frame, preview) = {
        let Ok(content) = CONTENT.try_lock() else {
            return;
        };
        let Some(eyes) = content.eyes else { return };
        (eyes, content.frame, content.preview.clone())
    };
    if frame.is_none() && preview.is_none() {
        return;
    }
    let Ok(mut gpu) = GPU.try_lock() else { return };
    // The supported build keeps these slots in writable, aligned native
    // dispatch data. A hook publishes its original before replacing a slot.
    // Guard allocations behind both lifetime hooks so none can become orphaned.
    if !unsafe { attach_destruction(base) } {
        return;
    }
    if gpu.is_none() {
        match unsafe { Gpu::new(target) } {
            Ok(created) => *gpu = Some(created),
            Err(error) => {
                report(error);
                return;
            }
        }
    }
    if let Some(gpu) = gpu.as_mut()
        && gpu.matches(target)
        && let Err(error) = unsafe { gpu.compose(command, target, eyes, frame, preview.as_deref()) }
    {
        report(error);
    }
}

fn report(error: super::vulkan::Error) {
    if !REPORTED.swap(true, Ordering::Relaxed) {
        crate::debug_error(
            "native Vulkan photo display unavailable",
            &io::Error::other(error),
        );
    }
}

unsafe fn attach_destruction(base: usize) -> bool {
    unsafe {
        attach_slot(
            base + game::DESTROY_IMAGE,
            &DESTROY_IMAGE,
            destroy_image as *const () as usize,
        ) && attach_slot(
            base + game::DESTROY_DEVICE,
            &DESTROY_DEVICE,
            destroy_device as *const () as usize,
        )
    }
}

unsafe fn attach_slot(address: usize, original: &AtomicUsize, replacement: usize) -> bool {
    let slot = unsafe { AtomicUsize::from_ptr(address as *mut usize) };
    let entry = slot.load(Ordering::Acquire);
    if entry == replacement {
        return true;
    }
    if entry == 0 || original.load(Ordering::Acquire) != 0 {
        return false;
    }
    original.store(entry, Ordering::Release);
    slot.compare_exchange(entry, replacement, Ordering::AcqRel, Ordering::Acquire)
        .is_ok()
}

unsafe extern "system" fn destroy_image(
    device: vk::Device,
    image: vk::Image,
    allocator: *const vk::AllocationCallbacks<'_>,
) {
    // The game's deferred destruction queue has already completed commands
    // referencing its image, including the photo pass in the same submission.
    if let Ok(mut state) = GPU.lock()
        && let Some(gpu) = state.as_mut().filter(|gpu| gpu.device() == device)
    {
        unsafe { gpu.release_attachment(image) };
    }
    let original: vk::PFN_vkDestroyImage =
        unsafe { std::mem::transmute(DESTROY_IMAGE.load(Ordering::Acquire)) };
    unsafe { original(device, image, allocator) };
}

unsafe extern "system" fn destroy_device(
    device: vk::Device,
    allocator: *const vk::AllocationCallbacks<'_>,
) {
    if let Ok(mut state) = GPU.lock()
        && state.as_ref().is_some_and(|gpu| gpu.device() == device)
    {
        // Vulkan requires the game to finish all work before destroying its device.
        drop(state.take());
    }
    let original: vk::PFN_vkDestroyDevice =
        unsafe { std::mem::transmute(DESTROY_DEVICE.load(Ordering::Acquire)) };
    unsafe { original(device, allocator) };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn draws_only_when_the_game_finalizes_the_stereo_image() {
        use vk::ImageLayout as L;
        assert!(final_transition(
            game::FINALIZE_VR_RETURN,
            L::SHADER_READ_ONLY_OPTIMAL,
            L::TRANSFER_SRC_OPTIMAL
        ));
        assert!(!final_transition(
            game::FINALIZE_VR_RETURN - 1,
            L::SHADER_READ_ONLY_OPTIMAL,
            L::TRANSFER_SRC_OPTIMAL
        ));
        assert!(!final_transition(
            game::FINALIZE_VR_RETURN,
            L::COLOR_ATTACHMENT_OPTIMAL,
            L::TRANSFER_SRC_OPTIMAL
        ));
        assert!(!final_transition(
            game::FINALIZE_VR_RETURN,
            L::SHADER_READ_ONLY_OPTIMAL,
            L::COLOR_ATTACHMENT_OPTIMAL
        ));
    }
}
