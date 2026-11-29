// Split a verified left-hand menu binding while retaining its short press.
#include <windows.h>
#include <openvr.h>
#include <MinHook.h>
#include <cstring>
#include <mutex>
#include "photo_button.hpp"

namespace {
using namespace vr;
using Update = EVRInputError (*)(IVRInput*, VRActiveActionSet_t*, uint32_t, uint32_t);
using Digital = EVRInputError (*)(IVRInput*, VRActionHandle_t, InputDigitalActionData_t*, uint32_t, VRInputValueHandle_t);
IVRInput* input{};
IVRSystem* system_api{};
Update original_update{};
Digital original_digital{};
VRInputValueHandle_t left{};
const PhotoButtonBinding* binding_profile{};
struct Control {
    VRActionHandle_t action{};
    PhotoButton button{};
    bool captured{};
    VRInputValueHandle_t origin{};
};
Control controls[2];
std::mutex state_lock;
ULONGLONG requested{}, last_pump{}, last_update{};
bool installed{};

bool matches_menu_binding(VRActionHandle_t action, VRInputValueHandle_t origin) {
    InputOriginInfo_t source{};
    if (input->GetOriginTrackedDeviceInfo(origin, &source, sizeof source) || source.devicePath != left)
        return false;
    char type[128]{};
    ETrackedPropertyError error{};
    system_api->GetStringTrackedDeviceProperty(source.trackedDeviceIndex, Prop_ControllerType_String, type, sizeof type, &error);
    if (error || std::strcmp(type, binding_profile->controller)) return false;
    InputBindingInfo_t bindings[16]{};
    uint32_t count{};
    if (input->GetActionBindingInfo(action, bindings, sizeof bindings[0], 16, &count) || count > 16) return false;
    bool found = false;
    for (uint32_t i = 0; i < count; ++i) {
        const auto& binding = bindings[i];
        if (std::strcmp(binding.rchDevicePathName, "/user/hand/left")) continue;
        if (std::strcmp(binding.rchInputPathName, binding_profile->input_path)
            || std::strcmp(binding.rchModeName, "button") || std::strcmp(binding.rchSlotName, "click")) return false;
        found = true;
    }
    return found;
}

EVRInputError update(IVRInput* caller, VRActiveActionSet_t* sets, uint32_t size, uint32_t count) {
    auto error = original_update(caller, sets, size, count);
    if (caller != input) return error;
    std::lock_guard<std::mutex> lock(state_lock);
    const auto now = GetTickCount64();
    const bool stalled = now - last_pump > 400 || (last_update && now - last_update > 400);
    last_update = now;
    if (stalled || error) requested = 0;
    for (auto& control : controls) {
        InputDigitalActionData_t raw{};
        if (error || original_digital(input, control.action, &raw, sizeof raw, left) || !raw.bActive) {
            if (control.captured) control.button.interrupt();
            continue;
        }
        if (!control.captured && raw.bState && raw.bChanged && matches_menu_binding(control.action, raw.activeOrigin)) {
            control.captured = true;
            control.origin = raw.activeOrigin;
        }
        if (!control.captured) continue;
        if (stalled) control.button.interrupt();
        const bool was_interrupted = control.button.interrupted;
        if (control.button.update(raw.bState, now)) requested = now;
        // Consume the release snapshot as well; never expose a lone release
        // edge for a press we intercepted before a stall or action-set switch.
        if (!was_interrupted && !control.button.down && !control.button.menu && !control.button.changed)
            control.captured = false;
    }
    return error;
}

EVRInputError digital(IVRInput* caller, VRActionHandle_t action, InputDigitalActionData_t* data, uint32_t size, VRInputValueHandle_t device) {
    auto error = original_digital(caller, action, data, size, device);
    if (error || caller != input || !data || !data->bActive || (device && device != left)) return error;
    for (auto& control : controls) {
        if (action != control.action) continue;
        std::lock_guard<std::mutex> lock(state_lock);
        if (control.captured && (!data->bState || !data->activeOrigin || data->activeOrigin == control.origin)) {
            data->bState = control.button.menu;
            data->bChanged = control.button.changed;
            data->activeOrigin = control.origin;
            data->fUpdateTime = 0.f;
        }
    }
    return error;
}
}

extern "C" __declspec(dllexport) int install_photo_button() {
    if (installed) return 1;
    auto dll = GetModuleHandleW(L"openvr_api.dll");
    auto get = dll ? reinterpret_cast<decltype(&vr::VR_GetGenericInterface)>(GetProcAddress(dll, "VR_GetGenericInterface")) : nullptr;
    if (!get) return 0;
    vr::EVRInitError error{};
    input = static_cast<vr::IVRInput*>(get(vr::IVRInput_Version, &error));
    system_api = static_cast<vr::IVRSystem*>(get(vr::IVRSystem_Version, &error));
    if (!input || !system_api || input->GetInputSourceHandle("/user/hand/left", &left)) return 0;
    auto hand = system_api->GetTrackedDeviceIndexForControllerRole(vr::TrackedControllerRole_LeftHand);
    char controller[128]{};
    vr::ETrackedPropertyError property{};
    system_api->GetStringTrackedDeviceProperty(hand, vr::Prop_ControllerType_String, controller, sizeof controller, &property);
    binding_profile = property ? nullptr : photo_button_binding(controller);
    if (!binding_profile
        || input->GetActionHandle(binding_profile->on_foot, &controls[0].action)
        || input->GetActionHandle(binding_profile->in_ship, &controls[1].action)) return 0;
    auto init = MH_Initialize();
    if (init != MH_OK && init != MH_ERROR_ALREADY_INITIALIZED) return -1;
    // IVRInput_011 slots 4 and 5 are UpdateActionState and GetDigitalActionData.
    auto table = *reinterpret_cast<void***>(input);
    if (MH_CreateHook(table[4], reinterpret_cast<void*>(&update), reinterpret_cast<void**>(&original_update)) != MH_OK) return -1;
    if (MH_CreateHook(table[5], reinterpret_cast<void*>(&digital), reinterpret_cast<void**>(&original_digital)) != MH_OK) {
        MH_RemoveHook(table[4]);
        return -1;
    }
    if (MH_EnableHook(table[5]) != MH_OK || MH_EnableHook(table[4]) != MH_OK) {
        MH_RemoveHook(table[4]);
        MH_RemoveHook(table[5]);
        return -1;
    }
    installed = true;
    return 1;
}

extern "C" __declspec(dllexport) int take_photo_button() {
    std::lock_guard<std::mutex> lock(state_lock);
    last_pump = GetTickCount64();
    const bool pending = requested && last_pump - requested <= 400;
    requested = 0;
    return pending;
}
