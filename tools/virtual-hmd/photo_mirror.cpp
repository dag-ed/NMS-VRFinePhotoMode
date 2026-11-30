// Capture the virtual SteamVR compositor eye for the local photo agent.
#include <windows.h>
#include <d3d11.h>
#include <dxgi.h>
#include <wrl/client.h>
#include <openvr.h>
#include <algorithm>
#include <cstdio>
#include <cstring>
#include <iostream>
#include <string>
#include <vector>

using Microsoft::WRL::ComPtr;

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
        if (active && !dashboard && request == "\"capture\"") {
            if (const char* failure = eye.capture(*compositor, argv[2])) {
                std::cout << "{\"error\":\"" << failure << "\"}" << std::endl;
                continue;
            }
        }
        std::cout << std::boolalpha << "{\"active\":" << active << ",\"dashboard\":" << dashboard
                  << ",\"width\":" << eye.width << ",\"height\":" << eye.height << '}' << std::endl;
    }
}
