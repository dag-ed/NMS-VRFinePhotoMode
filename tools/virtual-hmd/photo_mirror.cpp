// Capture the virtual SteamVR compositor eye for the local photo agent.
#include <windows.h>
#include <d3d11.h>
#include <dxgi.h>
#include <wrl/client.h>
#include <openvr.h>
#include <algorithm>
#include <array>
#include <cmath>
#include <cstdio>
#include <cstring>
#include <iostream>
#include <string>
#include <vector>

using Microsoft::WRL::ComPtr;

bool named_device(vr::IVRSystem& system, vr::TrackedDeviceIndex_t index, const char* name) {
    char serial[64]{};
    system.GetStringTrackedDeviceProperty(index, vr::Prop_SerialNumber_String, serial, sizeof(serial));
    return std::strcmp(serial, name) == 0;
}

bool valid_pose(const vr::TrackedDevicePose_t& pose) {
    if (!pose.bDeviceIsConnected || !pose.bPoseIsValid) return false;
    for (const auto& row : pose.mDeviceToAbsoluteTracking.m) {
        for (float value : row) if (!std::isfinite(value)) return false;
    }
    return true;
}

void write_pointing(std::ostream& json, vr::IVRSystem& system) {
    // hands.txt updates the private driver's uncalibrated coordinate system.
    // Use the same space for positions that will be sent back to that driver.
    std::array<vr::TrackedDevicePose_t, vr::k_unMaxTrackedDeviceCount> poses{};
    system.GetDeviceToAbsoluteTrackingPose(vr::TrackingUniverseRawAndUncalibrated, 0.f,
                                           poses.data(), static_cast<uint32_t>(poses.size()));
    const auto& head = poses[vr::k_unTrackedDeviceIndex_Hmd];
    if (!valid_pose(head) || !named_device(system, vr::k_unTrackedDeviceIndex_Hmd, "NMSPhotoHmd")) {
        json << "null";
        return;
    }
    float left, right, top, bottom;
    system.GetProjectionRaw(vr::Eye_Left, &left, &right, &top, &bottom);
    const auto eye = system.GetEyeToHeadTransform(vr::Eye_Left);
    if (!std::isfinite(left) || !std::isfinite(right) || !std::isfinite(top) || !std::isfinite(bottom)) {
        json << "null";
        return;
    }
    float eye_to_tracking[3][4]{};
    for (int row = 0; row < 3; ++row) {
        const auto& h = head.mDeviceToAbsoluteTracking.m[row];
        for (int col = 0; col < 4; ++col) {
            const float value = h[0] * eye.m[0][col] + h[1] * eye.m[1][col] + h[2] * eye.m[2][col]
                                + (col == 3 ? h[3] : 0.f);
            if (!std::isfinite(value)) {
                json << "null";
                return;
            }
            eye_to_tracking[row][col] = value;
        }
    }
    json << "{\"projection\":[" << left << ',' << right << ',' << top << ',' << bottom
         << "],\"eye_to_tracking\":[";
    for (int row = 0; row < 3; ++row) {
        if (row) json << ',';
        const auto& m = eye_to_tracking[row];
        json << '[' << m[0] << ',' << m[1] << ',' << m[2] << ',' << m[3] << ']';
    }
    json << "],\"hands\":{";
    bool first = true;
    for (vr::TrackedDeviceIndex_t index = 1; index < poses.size(); ++index) {
        if (!valid_pose(poses[index])) continue;
        const char* hand = named_device(system, index, "NMSPhotoLeft") ? "left" :
                           named_device(system, index, "NMSPhotoRight") ? "right" : nullptr;
        if (!hand) continue;
        const auto& m = poses[index].mDeviceToAbsoluteTracking.m;
        if (!first) json << ',';
        json << '"' << hand << "\":[" << m[0][3] << ',' << m[1][3] << ',' << m[2][3] << ']';
        first = false;
    }
    json << "}}";
}

struct MirrorView {
    vr::IVRCompositor* compositor;
    ID3D11ShaderResourceView* view = nullptr;
    ~MirrorView() { if (view) compositor->ReleaseMirrorTextureD3D11(view); }
};

class EyeCapture {
public:
    bool initialize(vr::IVRSystem& system) {
        int index = -1;
        system.GetDXGIOutputInfo(&index);
        ComPtr<IDXGIFactory1> factory;
        ComPtr<IDXGIAdapter1> adapter;
        return index >= 0 && SUCCEEDED(CreateDXGIFactory1(IID_PPV_ARGS(&factory))) &&
               SUCCEEDED(factory->EnumAdapters1(index, &adapter)) &&
               SUCCEEDED(D3D11CreateDevice(adapter.Get(), D3D_DRIVER_TYPE_UNKNOWN, nullptr, 0,
                                           nullptr, 0, D3D11_SDK_VERSION, &device, nullptr, &context));
    }

    const char* capture(vr::IVRCompositor& compositor, const wchar_t* file) {
        MirrorView mirror{&compositor};
        if (compositor.GetMirrorTextureD3D11(vr::Eye_Left, device.Get(), reinterpret_cast<void**>(&mirror.view)) ||
            !mirror.view) return "left mirror texture unavailable";

        ComPtr<ID3D11Resource> resource;
        mirror.view->GetResource(&resource);
        ComPtr<ID3D11Texture2D> texture;
        if (!resource || FAILED(resource.As(&texture))) return "unexpected mirror resource";

        D3D11_TEXTURE2D_DESC description{};
        texture->GetDesc(&description);
        bool rgba = description.Format == DXGI_FORMAT_R8G8B8A8_TYPELESS ||
                    description.Format == DXGI_FORMAT_R8G8B8A8_UNORM ||
                    description.Format == DXGI_FORMAT_R8G8B8A8_UNORM_SRGB;
        bool bgra = description.Format == DXGI_FORMAT_B8G8R8A8_TYPELESS ||
                    description.Format == DXGI_FORMAT_B8G8R8A8_UNORM ||
                    description.Format == DXGI_FORMAT_B8G8R8A8_UNORM_SRGB;
        if ((!rgba && !bgra) || !description.Width || !description.Height ||
            description.Width > 4096 || description.Height > 4096 || description.SampleDesc.Count != 1 ||
            description.ArraySize != 1 || description.MipLevels != 1) return "unsupported mirror dimensions or format";

        if (!staging || width != description.Width || height != description.Height || format != description.Format) {
            description.Usage = D3D11_USAGE_STAGING;
            description.BindFlags = description.MiscFlags = 0;
            description.CPUAccessFlags = D3D11_CPU_ACCESS_READ;
            ComPtr<ID3D11Texture2D> resized;
            if (FAILED(device->CreateTexture2D(&description, nullptr, &resized))) return "could not allocate mirror readback";
            staging = std::move(resized);
            width = description.Width;
            height = description.Height;
            format = description.Format;
            row.resize(4 * width);
        }
        context->CopyResource(staging.Get(), resource.Get());
        D3D11_MAPPED_SUBRESOURCE mapped{};
        if (FAILED(context->Map(staging.Get(), 0, D3D11_MAP_READ, 0, &mapped))) return "could not read mirror texture";
        const bool written = write(file, mapped, rgba);
        context->Unmap(staging.Get(), 0);
        return written ? nullptr : "could not write mirror frame";
    }

    UINT width = 0, height = 0;

private:
    bool write(const wchar_t* path, const D3D11_MAPPED_SUBRESOURCE& image, bool rgba) {
        if (image.RowPitch < row.size()) return false;
        FILE* output = nullptr;
        if (_wfopen_s(&output, path, L"wb")) return false;
        BITMAPFILEHEADER file{};
        BITMAPINFOHEADER info{};
        info.biSize = sizeof(info);
        info.biWidth = static_cast<LONG>(width);
        info.biHeight = -static_cast<LONG>(height);
        info.biPlanes = 1;
        info.biBitCount = 32;
        file.bfType = 0x4d42;
        file.bfOffBits = sizeof(file) + sizeof(info);
        file.bfSize = file.bfOffBits + width * height * 4;
        bool ok = fwrite(&file, sizeof(file), 1, output) == 1 && fwrite(&info, sizeof(info), 1, output) == 1;
        const auto* data = static_cast<const unsigned char*>(image.pData);
        for (UINT y = 0; y < height && ok; ++y) {
            std::memcpy(row.data(), data + static_cast<size_t>(image.RowPitch) * y, row.size());
            if (rgba) for (UINT x = 0; x < width; ++x) std::swap(row[4 * x], row[4 * x + 2]);
            ok = fwrite(row.data(), row.size(), 1, output) == 1;
        }
        return fclose(output) == 0 && ok;
    }

    ComPtr<ID3D11Device> device;
    ComPtr<ID3D11DeviceContext> context;
    ComPtr<ID3D11Texture2D> staging;
    DXGI_FORMAT format = DXGI_FORMAT_UNKNOWN;
    std::vector<unsigned char> row;
};

int wmain(int argc, wchar_t** argv) {
    if (argc != 3) return 1;
    const auto expected = wcstoul(argv[1], nullptr, 10);
    if (!expected) return 1;
    vr::EVRInitError error = vr::VRInitError_None;
    auto* system = vr::VR_Init(&error, vr::VRApplication_Background);
    if (!system || error) {
        std::cout << "{\"error\":\"could not connect to SteamVR\"}" << std::endl;
        return 1;
    }
    struct Shutdown { ~Shutdown() { vr::VR_Shutdown(); } } shutdown;
    auto* compositor = vr::VRCompositor();
    auto* overlay = vr::VROverlay();
    EyeCapture eye;
    if (!compositor || !overlay || !eye.initialize(*system)) {
        std::cout << "{\"error\":\"SteamVR mirror initialization failed\"}" << std::endl;
        return 1;
    }
    for (std::string request; std::getline(std::cin, request);) {
        if (request != "\"capture\"" && request != "\"focus\"") {
            std::cout << "{\"error\":\"unknown mirror request\"}" << std::endl;
            continue;
        }
        const bool active = compositor->GetCurrentSceneFocusProcess() == expected;
        const bool dashboard = overlay->IsDashboardVisible();
        const bool capture = active && !dashboard && request == "\"capture\"";
        if (capture) {
            if (const char* failure = eye.capture(*compositor, argv[2])) {
                std::cout << "{\"error\":\"" << failure << "\"}" << std::endl;
                continue;
            }
        }
        std::cout << std::boolalpha << "{\"active\":" << active << ",\"dashboard\":" << dashboard
                  << ",\"width\":" << eye.width << ",\"height\":" << eye.height;
        if (capture) {
            std::cout << ",\"pointing\":";
            write_pointing(std::cout, *system);
        }
        std::cout << '}' << std::endl;
    }
    return 0;
}
