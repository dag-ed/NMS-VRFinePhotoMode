use std::{
    ffi::c_void,
    io,
    ptr::null_mut,
    sync::{
        Mutex,
        atomic::{AtomicUsize, Ordering},
    },
};

use minhook_sys::{
    MH_ApplyQueued, MH_CreateHook, MH_DisableHook, MH_ERROR_ALREADY_INITIALIZED, MH_Initialize,
    MH_OK, MH_QueueDisableHook, MH_QueueEnableHook, MH_RemoveHook,
};

static INSTALL: Mutex<()> = Mutex::new(());

pub struct Hook {
    pub target: usize,
    pub detour: usize,
    pub original: &'static AtomicUsize,
}

pub unsafe fn install(hooks: &[Hook]) -> io::Result<()> {
    unsafe { install_with_apply(hooks, || MH_ApplyQueued()) }
}

unsafe fn install_with_apply(hooks: &[Hook], apply: impl FnOnce() -> i32) -> io::Result<()> {
    let _guard = INSTALL
        .lock()
        .map_err(|_| io::Error::other("Hook installation lock failed"))?;
    let initialized = unsafe { MH_Initialize() };
    if !matches!(initialized, MH_OK | MH_ERROR_ALREADY_INITIALIZED) {
        return Err(status("initialization", initialized));
    }
    let mut created = 0;
    let mut published = false;
    let result = (|| {
        for hook in hooks {
            let mut original: *mut c_void = null_mut();
            let code = unsafe { MH_CreateHook(hook.target as _, hook.detour as _, &mut original) };
            if code != MH_OK {
                return Err(status("creation", code));
            }
            created += 1;
            hook.original.store(original as usize, Ordering::Release);
        }
        for hook in hooks {
            let code = unsafe { MH_QueueEnableHook(hook.target as _) };
            if code != MH_OK {
                return Err(status("queue", code));
            }
        }
        published = true;
        let code = apply();
        if code != MH_OK {
            return Err(status("enable", code));
        }
        Ok(())
    })();
    if result.is_err() {
        for hook in hooks[..created].iter().rev() {
            // ApplyQueued can resume threads after enabling only part of the
            // batch. A detour that entered can still call its trampoline.
            unsafe {
                if published {
                    MH_QueueDisableHook(hook.target as _);
                    MH_DisableHook(hook.target as _);
                } else if MH_RemoveHook(hook.target as _) == MH_OK {
                    hook.original.store(0, Ordering::Release);
                }
            }
        }
    }
    result
}

fn status(step: &str, code: i32) -> io::Error {
    io::Error::other(format!("MinHook {step} failed ({code})"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use minhook_sys::MH_ERROR_MEMORY_PROTECT;
    use std::hint::black_box;

    type Stock = unsafe extern "system" fn(u32) -> u32;
    static ORIGINAL: AtomicUsize = AtomicUsize::new(0);

    #[inline(never)]
    extern "system" fn stock(value: u32) -> u32 {
        black_box(value).wrapping_add(7)
    }

    extern "system" fn detour(value: u32) -> u32 {
        let original: Stock = unsafe { std::mem::transmute(ORIGINAL.load(Ordering::Acquire)) };
        (unsafe { original(value) }).wrapping_add(1)
    }

    #[test]
    fn failed_activation_detaches_hooks_and_keeps_the_published_trampoline() {
        let hook = Hook {
            target: stock as *const () as usize,
            detour: detour as *const () as usize,
            original: &ORIGINAL,
        };
        let call = black_box(stock as Stock);
        let result = unsafe {
            install_with_apply(&[hook], || {
                assert_eq!(MH_ApplyQueued(), MH_OK);
                assert_eq!(call(10), 18);
                MH_ERROR_MEMORY_PROTECT
            })
        };
        assert!(result.is_err());
        assert_eq!(unsafe { call(10) }, 17);
        let target = stock as *const () as *mut c_void;
        // The hook still exists, so a callback already in progress can finish.
        assert_eq!(unsafe { MH_QueueDisableHook(target) }, MH_OK);
        assert_eq!(detour(10), 18);
        assert_eq!(unsafe { MH_RemoveHook(target) }, MH_OK);
    }
}
