/// Windows x64 detours that append the original return address as a final argument.
/// Stack arguments remain in their ABI positions. The frame is described by SEH
/// metadata so Windows can unwind through the shim.
macro_rules! with_caller {
    ($name:ident, $handler:path, $space:literal, $caller:literal, [$($slot:literal),*],
        ($($arg:ty),*) -> $ret:ty) => {
        unsafe extern "system" { fn $name($(_: $arg),*) -> $ret; }
        std::arch::global_asm!(
            ".text", ".p2align 4", ".globl {bridge}", ".seh_proc {bridge}", "{bridge}:",
            "sub rsp, {frame}", ".seh_stackalloc {frame}", ".seh_endprologue",
            $(concat!("mov rax, [rsp + {frame} + ", stringify!($slot), " + 8]"),
              concat!("mov [rsp + ", stringify!($slot), "], rax"),)*
            "mov rax, [rsp + {frame}]", "mov [rsp + {caller}], rax",
            "call {handler}", "add rsp, {frame}", "ret", ".seh_endproc",
            bridge = sym $name, handler = sym $handler, frame = const $space, caller = const $caller,
        );
    };
}

pub(crate) use with_caller;

#[cfg(test)]
mod tests {
    extern "system" fn check(
        a: usize,
        b: f32,
        c: usize,
        d: f32,
        e: f32,
        f: usize,
        g: u8,
        caller: usize,
    ) -> usize {
        if (a, b, c, d, e, f, g) == (1, 2.5, 3, 4.5, 5.5, 6, 7) {
            caller
        } else {
            0
        }
    }
    with_caller!(test_caller, check, 72, 56, [32, 40, 48], (usize, f32, usize, f32, f32, usize, u8) -> usize);

    #[test]
    fn passes_mixed_stack_and_register_args_and_the_return_address() {
        let address = unsafe { test_caller(1, 2.5, 3, 4.5, 5.5, 6, 7) };
        let mut module = 0usize;
        let entry = unsafe {
            windows_sys::Win32::System::Diagnostics::Debug::RtlLookupFunctionEntry(
                test_caller as *const () as u64,
                (&mut module as *mut usize).cast(),
                std::ptr::null_mut(),
            )
        };
        assert!(!entry.is_null());
        assert!(address > module);
        assert_eq!(unsafe { test_caller(2, 2.5, 3, 4.5, 5.5, 6, 7) }, 0);
    }
}
