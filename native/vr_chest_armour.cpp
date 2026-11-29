// NMS Steam 186923. Keep the equipped chest node in the local VR model.
#include <windows.h>
#include <intrin.h>
#include <cstdint>
#include <cstring>

namespace {
using VrQuery = bool (*)(void*);
constexpr uintptr_t local_table = 0x4b1ec78;
constexpr uintptr_t vr_query = 0x2debf0;
constexpr uintptr_t chest_return = 0x154eb37;
VrQuery original;
const void* chest_caller;

bool local_vr_query(void* player) {
    if (_ReturnAddress() == chest_caller) return false;
    return original(player);
}

int install(uint8_t* image) {
    // Only the local-player vtable is changed. Full-simulation network players
    // have their own vtable and may also request a hidden chest.
    auto slot = reinterpret_cast<void**>(image + local_table + 0x30);
    auto replacement = reinterpret_cast<void*>(&local_vr_query);
    auto expected = reinterpret_cast<void*>(image + vr_query);
    const uint8_t branch[] = {0x48,0x8b,0x0b,0x48,0x8b,0x01,0xff,0x50,0x30,
                              0x84,0xc0,0x74,0x3c,0x8b,0x53,0x38,0x4c,0x8d,
                              0x05,0x63,0x94,0x66,0x03};
    if (std::memcmp(image + chest_return - 9, branch, sizeof branch) ||
        std::memcmp(image + 0x4bb7fa8, "_Chest_", 8)) return 1;
    if (*slot == replacement) return 0;
    if (*slot != expected) return 2;
    // The game can retain the vtable entry until shutdown.
    HMODULE pinned{};
    if (!GetModuleHandleExW(GET_MODULE_HANDLE_EX_FLAG_PIN | GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS,
                            reinterpret_cast<LPCWSTR>(replacement), &pinned)) return 3;
    DWORD previous{};
    if (!VirtualProtect(slot, sizeof(*slot), PAGE_WRITECOPY, &previous)) return 4;
    original = reinterpret_cast<VrQuery>(expected);
    chest_caller = image + chest_return;
    void* found = InterlockedCompareExchangePointer(slot, replacement, expected);
    DWORD ignored{};
    if (!VirtualProtect(slot, sizeof(*slot), previous, &ignored)) {
        InterlockedCompareExchangePointer(slot, expected, replacement);
        VirtualProtect(slot, sizeof(*slot), previous, &ignored);
        return 5;
    }
    return found == expected || found == replacement ? 0 : 2;
}
}

extern "C" __declspec(dllexport) int install_vr_chest_armour() {
    // The Python entry point verifies the exact game build before calling.
    auto game = GetModuleHandleW(L"NMS.exe");
    return game ? install(reinterpret_cast<uint8_t*>(game)) : 1;
}
