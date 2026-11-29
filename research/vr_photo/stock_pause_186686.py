"""Build-checked native desktop pause decision shared by the supported stock cameras."""
import ctypes as C
from hashlib import sha256


DECISION = 0x98D904
DECISION_SIZE = 0xC8
STOCK_DIGEST = "a0992082786d1987cc656ca4e8dc0716dd6138c3196a01da93199be92e30712a"
# The stock VR-only jump skips the desktop decision after all session checks.
# A zero displacement makes either device take the normal fall-through path.
VR_SKIP_DISTANCE = 0x98D999 - DECISION
STOCK_DISTANCE = 0x32


def install_on_photo_entry(base):
    """Called on the photo UI's transition from inactive, before its update resumes."""
    start = base + DECISION
    original = C.string_at(start, DECISION_SIZE)
    stock = bytearray(original)
    stock[VR_SKIP_DISTANCE] = STOCK_DISTANCE
    if sha256(stock).hexdigest() != STOCK_DIGEST or original[VR_SKIP_DISTANCE] not in (0, STOCK_DISTANCE):
        raise ValueError("Native photo pause decision does not match the supported build")
    if original[VR_SKIP_DISTANCE] == 0:
        return
    target = start + VR_SKIP_DISTANCE

    kernel = C.WinDLL("kernel32", use_last_error=True)
    protect = kernel.VirtualProtect
    protect.argtypes = [C.c_void_p, C.c_size_t, C.c_uint32, C.POINTER(C.c_uint32)]
    protect.restype = C.c_int
    flush = kernel.FlushInstructionCache
    flush.argtypes = [C.c_void_p, C.c_void_p, C.c_size_t]
    flush.restype = C.c_int
    prior = C.c_uint32()
    # Change one branch displacement in the running image.
    if not protect(target, 1, 0x80, C.byref(prior)):  # PAGE_EXECUTE_WRITECOPY
        raise C.WinError(C.get_last_error())
    try:
        C.c_uint8.from_address(target).value = 0
        if C.c_uint8.from_address(target).value != 0 or not flush(-1, target, 1):
            raise RuntimeError("Native photo pause decision verification failed")
        if not protect(target, 1, prior.value, C.byref(prior)):
            raise C.WinError(C.get_last_error())
    except BaseException:
        try:
            C.c_uint8.from_address(target).value = STOCK_DISTANCE
            if not flush(-1, target, 1):
                raise C.WinError(C.get_last_error())
        finally:
            if not protect(target, 1, prior.value, C.byref(prior)):
                raise C.WinError(C.get_last_error())
        raise
