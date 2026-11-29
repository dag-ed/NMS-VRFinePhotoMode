// User-mode OpenVR input fixture for the project's isolated SteamVR registry.
// Reads two poses and Touch button states from the private fixture directory.
#include <windows.h>
#include <openvr_driver.h>
#include <array>
#include <cmath>
#include <cstdio>
#include <cstring>
#ifdef NMS_PHOTO_VIRTUAL_DISPLAY
#include <chrono>
#include <thread>
#endif

using namespace vr;
struct State {
    double x, y, z, yaw, pitch, roll;
    float trigger, grip, joy_x, joy_y;
    int first, second, stick;
};

DriverPose_t pose_from(const State& s) {
    DriverPose_t p{};
    p.qWorldFromDriverRotation.w = p.qDriverFromHeadRotation.w = 1;
    double k = 3.141592653589793 / 360.;
    double cy = cos(s.yaw*k), sy = sin(s.yaw*k), cp = cos(s.pitch*k), sp = sin(s.pitch*k);
    double cr = cos(s.roll*k), sr = sin(s.roll*k);
    p.qRotation = {cy*cp*cr+sy*sp*sr, cy*sp*cr+sy*cp*sr, sy*cp*cr-cy*sp*sr, cy*cp*sr-sy*sp*cr};
    p.vecPosition[0] = s.x; p.vecPosition[1] = s.y; p.vecPosition[2] = s.z;
    p.result = TrackingResult_Running_OK;
    p.poseIsValid = p.deviceIsConnected = true;
    return p;
}

constexpr float refresh_hz = 90.f;

class Head final : public ITrackedDeviceServerDriver, public IVRDisplayComponent
#ifdef NMS_PHOTO_VIRTUAL_DISPLAY
                 , public IVRVirtualDisplay
#endif
{
public:
    State s{};
    TrackedDeviceIndex_t id = k_unTrackedDeviceIndexInvalid;
    VRInputComponentHandle_t proximity{};
    EVRInitError Activate(uint32_t index) override {
        id=index;
        auto c = VRProperties()->TrackedDeviceToPropertyContainer(id);
        VRProperties()->SetStringProperty(c, Prop_ModelNumber_String, "NMS Photo Test HMD");
        VRProperties()->SetStringProperty(c, Prop_RenderModelName_String, "generic_hmd");
        VRProperties()->SetUint64Property(c, Prop_CurrentUniverseId_Uint64, 271485);
        VRProperties()->SetFloatProperty(c, Prop_UserIpdMeters_Float, .064f);
        VRProperties()->SetFloatProperty(c, Prop_DisplayFrequency_Float, refresh_hz);
        VRProperties()->SetFloatProperty(c, Prop_SecondsFromVsyncToPhotons_Float, .011f);
        VRProperties()->SetBoolProperty(c, Prop_IsOnDesktop_Bool, IsDisplayOnDesktop());
        VRProperties()->SetBoolProperty(c, Prop_HasDisplayComponent_Bool, true);
#ifdef NMS_PHOTO_VIRTUAL_DISPLAY
        VRProperties()->SetBoolProperty(c, Prop_HasVirtualDisplayComponent_Bool, true);
#endif
        VRProperties()->SetBoolProperty(c, Prop_ContainsProximitySensor_Bool, true);
        VRDriverInput()->CreateBooleanComponent(c, "/proximity", &proximity);
        VRDriverInput()->UpdateBooleanComponent(proximity, true, 0);
        return VRInitError_None;
    }
    void Deactivate() override { id=k_unTrackedDeviceIndexInvalid; }
    void EnterStandby() override {}
    void* GetComponent(const char* name) override {
#ifdef NMS_PHOTO_VIRTUAL_DISPLAY
        if (!strcmp(name, IVRVirtualDisplay_Version)) return static_cast<IVRVirtualDisplay*>(this);
#endif
        return !strcmp(name, IVRDisplayComponent_Version) ? static_cast<IVRDisplayComponent*>(this) : nullptr;
    }
    void DebugRequest(const char*, char* out, uint32_t n) override { if (n) *out=0; }
    DriverPose_t GetPose() override { return pose_from(s); }
#ifdef NMS_PHOTO_VIRTUAL_DISPLAY
    // SteamVR still presents to this fixture. Supply a stable frame clock
    // without requiring a display or exporting the compositor's backbuffer.
    using Clock = std::chrono::steady_clock;
    const Clock::time_point epoch = Clock::now();
    double seconds() const {
        return std::chrono::duration<double>(Clock::now() - epoch).count();
    }
    void Present(const PresentInfo_t*, uint32_t) override {}
    void WaitForPresent() override {
        const double next = (std::floor(seconds() * refresh_hz) + 1.0) / refresh_hz;
        std::this_thread::sleep_until(epoch + std::chrono::duration_cast<Clock::duration>(
            std::chrono::duration<double>(next)));
    }
    bool GetTimeSinceLastVsync(float* seconds_since, uint64_t* frame) override {
        const double now = seconds();
        *frame = static_cast<uint64_t>(now * refresh_hz);
        *seconds_since = static_cast<float>(now - *frame / static_cast<double>(refresh_hz));
        return true;
    }
    bool IsDisplayOnDesktop() override { return false; }
#else
    bool IsDisplayOnDesktop() override { return true; }
#endif
    bool IsDisplayRealDisplay() override { return false; }
    void GetWindowBounds(int32_t* x,int32_t* y,uint32_t* w,uint32_t* h) override {
        *x=*y=0; *w=1512; *h=840;
    }
    void GetRecommendedRenderTargetSize(uint32_t* w,uint32_t* h) override { *w=1512; *h=1680; }
    void GetEyeOutputViewport(EVREye e,uint32_t* x,uint32_t* y,uint32_t* w,uint32_t* h) override {
        *x=e==Eye_Left?0:756; *y=0; *w=756; *h=840;
    }
    void GetProjectionRaw(EVREye,float* l,float* r,float* t,float* b) override { *l=*t=-1; *r=*b=1; }
    DistortionCoordinates_t ComputeDistortion(EVREye,float u,float v) override {
        return {{u,v},{u,v},{u,v}};
    }
    bool ComputeInverseDistortion(HmdVector2_t* p,EVREye,uint32_t,float u,float v) override {
        p->v[0]=u; p->v[1]=v; return true;
    }
};

class Hand final : public ITrackedDeviceServerDriver {
public:
    bool right;
    TrackedDeviceIndex_t id = k_unTrackedDeviceIndexInvalid;
    State s{};
    std::array<VRInputComponentHandle_t, 9> input{};
    explicit Hand(bool side) : right(side) { s.x = side ? 0.18 : -0.18; s.y = -0.15; s.z = -0.30; }
    EVRInitError Activate(uint32_t index) override {
        id = index;
        auto c = VRProperties()->TrackedDeviceToPropertyContainer(id);
        VRProperties()->SetStringProperty(c, Prop_ModelNumber_String, "NMS Photo Test Hand");
        VRProperties()->SetStringProperty(c, Prop_ControllerType_String, "oculus_touch");
        VRProperties()->SetStringProperty(c, Prop_InputProfilePath_String, "{oculus}/input/touch_profile.json");
        VRProperties()->SetStringProperty(c, Prop_RenderModelName_String, right ? "oculus_quest2_controller_right" : "oculus_quest2_controller_left");
        VRProperties()->SetInt32Property(c, Prop_ControllerRoleHint_Int32, right ? TrackedControllerRole_RightHand : TrackedControllerRole_LeftHand);
        VRProperties()->SetInt32Property(c, Prop_ControllerHandSelectionPriority_Int32, 10);
        const char* axes[] = {"/input/trigger/value","/input/grip/value","/input/joystick/x","/input/joystick/y"};
        for (int i = 0; i < 4; ++i)
            VRDriverInput()->CreateScalarComponent(c, axes[i], &input[i], VRScalarType_Absolute,
                i < 2 ? VRScalarUnits_NormalizedOneSided : VRScalarUnits_NormalizedTwoSided);
        const char* buttons[] = {right ? "/input/a/click" : "/input/x/click",
                                 right ? "/input/b/click" : "/input/y/click", "/input/joystick/click"};
        for (int i = 0; i < 3; ++i)
            VRDriverInput()->CreateBooleanComponent(c, buttons[i], &input[i+4]);
        VRDriverInput()->CreateHapticComponent(c, "/output/haptic", &input[7]);
        VRDriverInput()->CreateBooleanComponent(c, "/input/joystick/touch", &input[8]);
        return VRInitError_None;
    }
    void Deactivate() override { id = k_unTrackedDeviceIndexInvalid; }
    void EnterStandby() override {}
    void* GetComponent(const char*) override { return nullptr; }
    void DebugRequest(const char*, char* out, uint32_t n) override { if (n) *out = 0; }
    DriverPose_t GetPose() override { return pose_from(s); }
    void update() {
        if (id == k_unTrackedDeviceIndexInvalid) return;
        auto p = GetPose();
        VRServerDriverHost()->TrackedDevicePoseUpdated(id, p, sizeof(p));
        float axes[] = {s.trigger,s.grip,s.joy_x,s.joy_y};
        int buttons[] = {s.first,s.second,s.stick};
        for (int i = 0; i < 4; ++i) VRDriverInput()->UpdateScalarComponent(input[i], axes[i], 0);
        for (int i = 0; i < 3; ++i) VRDriverInput()->UpdateBooleanComponent(input[i+4], buttons[i] != 0, 0);
        VRDriverInput()->UpdateBooleanComponent(input[8], s.joy_x!=0 || s.joy_y!=0, 0);
    }
};

class Provider final : public IServerTrackedDeviceProvider {
    std::array<Hand,2> hands = {Hand(false), Hand(true)};
    Head head;
    wchar_t file[MAX_PATH]{};
    ULONGLONG next_read = 0;
public:
    EVRInitError Init(IVRDriverContext* ctx) override {
        VR_INIT_SERVER_DRIVER_CONTEXT(ctx);
        const DWORD count = GetEnvironmentVariableW(L"NMS_PHOTO_TEST_HANDS", file, MAX_PATH);
        if (!count || count >= MAX_PATH) return VRInitError_Driver_Failed;
        VRServerDriverHost()->TrackedDeviceAdded("NMSPhotoHmd", TrackedDeviceClass_HMD, &head);
        for (auto& h : hands)
            VRServerDriverHost()->TrackedDeviceAdded(h.right ? "NMSPhotoRight" : "NMSPhotoLeft",
                                                     TrackedDeviceClass_Controller, &h);
        return VRInitError_None;
    }
    const char* const* GetInterfaceVersions() override { return k_InterfaceVersions; }
    bool ShouldBlockStandbyMode() override { return false; }
    void EnterStandby() override {}
    void LeaveStandby() override {}
    void Cleanup() override { VR_CLEANUP_SERVER_DRIVER_CONTEXT(); }
    void RunFrame() override {
        auto now = GetTickCount64();
        if (now >= next_read) {
            next_read = now + 40;
            FILE* f = nullptr;
            if (!_wfopen_s(&f, file, L"r")) {
                for (auto& h : hands) {
                    State t{};
                    if (fscanf_s(f,"%lf %lf %lf %lf %lf %lf %f %f %f %f %d %d %d",
                                 &t.x,&t.y,&t.z,&t.yaw,&t.pitch,&t.roll,&t.trigger,&t.grip,
                                 &t.joy_x,&t.joy_y,&t.first,&t.second,&t.stick) == 13) h.s=t;
                }
                State t{};
                if (fscanf_s(f,"%lf %lf %lf %lf %lf %lf",&t.x,&t.y,&t.z,&t.yaw,&t.pitch,&t.roll)==6)
                    head.s=t;
                fclose(f);
            }
        }
        for (auto& h : hands) h.update();
        if (head.id != k_unTrackedDeviceIndexInvalid) {
            auto p = head.GetPose();
            VRServerDriverHost()->TrackedDevicePoseUpdated(head.id, p, sizeof(p));
        }
    }
};

extern "C" __declspec(dllexport) void* HmdDriverFactory(const char* name, int* code) {
    static Provider provider;
    if (!strcmp(name, IServerTrackedDeviceProvider_Version)) return &provider;
    if (code) *code = VRInitError_Init_InterfaceNotFound;
    return nullptr;
}
