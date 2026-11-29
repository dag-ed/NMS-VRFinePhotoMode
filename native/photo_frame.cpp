// Headset-only photo guide. OpenVR owns stereo projection and lens distortion.
#include <windows.h>
#include <openvr.h>
#include <array>
#include <cmath>
#include <cstdint>

namespace {
using namespace vr;
template<class T> T* interface_for(const char* version) {
    HMODULE api = GetModuleHandleW(L"openvr_api.dll");
    if (!api) return nullptr;
    auto get = reinterpret_cast<decltype(&VR_GetGenericInterface)>(
        GetProcAddress(api, "VR_GetGenericInterface"));
    EVRInitError error = VRInitError_None;
    return get ? static_cast<T*>(get(version, &error)) : nullptr;
}
constexpr char key[] = "nms.vrphoto.finder";
constexpr float distance_m = 2.f;
constexpr unsigned w = 512, h = 288;
VROverlayHandle_t handle = k_ulOverlayHandleInvalid;
}

// Returns the selected eye and its origin in head coordinates, in metres.
extern "C" __declspec(dllexport) int photo_eye(float* origin) {
    auto system = interface_for<IVRSystem>(IVRSystem_Version);
    if (!system) return -1;
    EVREye eye = Eye_Left;
    if (auto settings = interface_for<IVRSettings>(IVRSettings_Version)) {
        EVRSettingsError error;
        int selected = settings->GetInt32("steamvr", "dominantEye", &error);
        if (error == VRSettingsError_None && selected == Eye_Right) eye = Eye_Right;
    }
    auto transform = system->GetEyeToHeadTransform(eye);
    for (int axis = 0; axis < 3; ++axis) {
        origin[axis] = transform.m[axis][3];
        if (!std::isfinite(origin[axis]) || std::abs(origin[axis]) > 0.2f) return -1;
    }
    return eye;
}

extern "C" __declspec(dllexport) int hide_frame() {
    if (!handle) return 0;
    auto overlay = interface_for<IVROverlay>(IVROverlay_Version);
    if (!overlay) return -1;
    auto error = overlay->DestroyOverlay(handle);
    if (error == VROverlayError_None || error == VROverlayError_InvalidHandle) handle = 0;
    return error;
}

extern "C" __declspec(dllexport) int show_frame(const float* origin, float vfov, float aspect) {
    auto overlay = interface_for<IVROverlay>(IVROverlay_Version);
    if (!overlay) return -1;
    if (auto error = hide_frame()) return error;
    auto error = overlay->CreateOverlay(key, "NMS photo frame", &handle);
    if (error) return error;

    // A transparent plane with an alternating dark/light outline. Its outside
    // edges coincide with the rays through the four corners of the saved image.
    static auto border = [] {
        std::array<uint32_t, w*h> rgba{};
        for (unsigned y=0; y<h; ++y) for (unsigned x=0; x<w; ++x) {
            if (x == 0 || y == 0 || x+1 == w || y+1 == h) rgba[y*w+x] = 0xef181818;
            else if (x == 1 || y == 1 || x+2 == w || y+2 == h) rgba[y*w+x] = 0xf0ffffff;
        }
        return rgba;
    }();
    HmdMatrix34_t plane = {{{1,0,0,origin[0]}, {0,1,0,origin[1]}, {0,0,1,origin[2]-distance_m}}};
    float width = 2.f * distance_m * std::tan(vfov * 0.00872664626f) * aspect;
    error = overlay->SetOverlayRaw(handle, border.data(), w,h,4);
    if (!error) error = overlay->SetOverlayTexelAspect(handle, aspect * h / w);
    if (!error) error = overlay->SetOverlayWidthInMeters(handle, width);
    if (!error) error = overlay->SetOverlayTransformTrackedDeviceRelative(handle, k_unTrackedDeviceIndex_Hmd, &plane);
    if (!error) error = overlay->ShowOverlay(handle);
    if (error) hide_frame();
    return error;
}
