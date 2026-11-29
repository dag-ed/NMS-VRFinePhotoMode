#include "photo_target.hpp"
#include <algorithm>
#include <charconv>
#include <filesystem>
#include <iostream>
#include <string_view>
#include <wincodec.h>
#include <wrl/client.h>
#include "camera_vs.h"
#include "camera_ps.h"
#pragma comment(lib, "windowscodecs.lib")
#pragma comment(lib, "ole32.lib")

using namespace nms_photo;
using Microsoft::WRL::ComPtr;

static void require(HRESULT result) {
    if (FAILED(result)) throw std::runtime_error("Windows PNG encoder failed: " + std::to_string(result));
}

static void encodePng(const std::filesystem::path& path, vk::Extent2D size, const std::vector<uint8_t>& rgba) {
    ComPtr<IWICImagingFactory> factory;
    require(CoCreateInstance(CLSID_WICImagingFactory, nullptr, CLSCTX_INPROC_SERVER,
                             IID_PPV_ARGS(&factory)));
    ComPtr<IWICStream> stream;
    require(factory->CreateStream(&stream));
    require(stream->InitializeFromFilename(path.c_str(), GENERIC_WRITE));
    ComPtr<IWICBitmapEncoder> encoder;
    require(factory->CreateEncoder(GUID_ContainerFormatPng, nullptr, &encoder));
    require(encoder->Initialize(stream.Get(), WICBitmapEncoderNoCache));
    ComPtr<IWICBitmapFrameEncode> frame;
    require(encoder->CreateNewFrame(&frame, nullptr));
    require(frame->Initialize(nullptr));
    require(frame->SetSize(size.width, size.height));
    auto format = GUID_WICPixelFormat32bppBGRA;
    require(frame->SetPixelFormat(&format));
    if (format != GUID_WICPixelFormat32bppBGRA) throw std::runtime_error("Unexpected WIC pixel format");
    const UINT stride = size.width * 4;
    std::vector<uint8_t> row(stride);
    for (uint32_t y = 0; y < size.height; ++y) {
        std::memcpy(row.data(), rgba.data() + size_t(y) * stride, stride);
        for (size_t i = 0; i < stride; i += 4) std::swap(row[i], row[i + 2]);
        require(frame->WritePixels(1, stride, stride, row.data()));
    }
    require(frame->Commit());
    require(encoder->Commit());
}

static void savePng(const std::filesystem::path& path, vk::Extent2D size, const std::vector<uint8_t>& rgba) {
    wchar_t temp[MAX_PATH]{};
    if (!GetTempFileNameW(path.parent_path().c_str(), L"nms", 0, temp))
        throw std::system_error(GetLastError(), std::system_category(), "Create temporary PNG");
    try {
        encodePng(temp, size, rgba);
        if (!MoveFileExW(temp, path.c_str(), MOVEFILE_REPLACE_EXISTING))
            throw std::system_error(GetLastError(), std::system_category(), "Publish PNG");
    } catch (...) {
        DeleteFileW(temp);
        throw;
    }
}

template<size_t N>
static auto shader(const vk::raii::Device& device, const unsigned char (&bytes)[N]) {
    static_assert(N % 4 == 0);
    std::array<uint32_t, N / 4> words;
    std::memcpy(words.data(), bytes, N);
    return device.createShaderModule({{}, N, words.data()});
}

static auto panelPipeline(const vk::raii::Device& device, vk::PipelineLayout layout, vk::RenderPass pass) {
    auto vertex = shader(device, photo_vs);
    auto fragment = shader(device, photo_ps);
    std::array stages{vk::PipelineShaderStageCreateInfo{{}, vk::ShaderStageFlagBits::eVertex, *vertex, "vsMain"},
                      vk::PipelineShaderStageCreateInfo{{}, vk::ShaderStageFlagBits::eFragment, *fragment, "psMain"}};
    vk::PipelineVertexInputStateCreateInfo inputs{};
    vk::PipelineInputAssemblyStateCreateInfo assembly{{}, vk::PrimitiveTopology::eTriangleList};
    vk::PipelineViewportStateCreateInfo viewport{};
    viewport.setViewportCount(1).setScissorCount(1);
    vk::PipelineRasterizationStateCreateInfo raster{};
    raster.setLineWidth(1.f);
    vk::PipelineMultisampleStateCreateInfo samples{};
    vk::PipelineDepthStencilStateCreateInfo depth{{}, true, true, vk::CompareOp::eLess};
    vk::PipelineColorBlendAttachmentState output{};
    output.setColorWriteMask(vk::ColorComponentFlagBits::eR | vk::ColorComponentFlagBits::eG |
                             vk::ColorComponentFlagBits::eB | vk::ColorComponentFlagBits::eA);
    vk::PipelineColorBlendStateCreateInfo blend{{}, false, vk::LogicOp::eCopy, output};
    std::array dynamicStates{vk::DynamicState::eViewport, vk::DynamicState::eScissor};
    vk::PipelineDynamicStateCreateInfo dynamic{{}, dynamicStates};
    return device.createGraphicsPipeline(nullptr, {{}, stages, &inputs, &assembly, nullptr, &viewport,
        &raster, &samples, &depth, &blend, &dynamic, layout, pass});
}

static uint32_t dimension(std::string_view arg) {
    uint32_t result{};
    auto parsed = std::from_chars(arg.data(), arg.data() + arg.size(), result);
    if (parsed.ec != std::errc{} || parsed.ptr != arg.data() + arg.size() || !result)
        throw std::invalid_argument("Width and height must be positive integers");
    return result;
}

int wmain(int argc, wchar_t** argv) try {
    if (argc != 2 && argc != 4) throw std::runtime_error("Usage: camera_check OUTPUT_DIRECTORY [WIDTH HEIGHT]");
    vk::Extent2D size{1920, 1080};
    if (argc == 4) size = vk::Extent2D{dimension(std::filesystem::path(argv[2]).u8string()),
                                       dimension(std::filesystem::path(argv[3]).u8string())};
    MEMORYSTATUSEX memory{sizeof(MEMORYSTATUSEX)};
    if (!GlobalMemoryStatusEx(&memory))
        throw std::system_error(GetLastError(), std::system_category(), "Query available host memory");
    if (size.height > (std::min)(memory.ullAvailPhys, memory.ullAvailPageFile) / 8 / size.width)
        throw std::length_error("Not enough available host memory for two RGBA exposures");
    vk::raii::Context ctx;
    vk::ApplicationInfo app{"NMS photo camera check", 1, "standalone test", 1, VK_API_VERSION_1_0};
    vk::raii::Instance instance(ctx, vk::InstanceCreateInfo{{}, &app});
    auto devices = instance.enumeratePhysicalDevices();
    auto gpu = std::find_if(devices.begin(), devices.end(), [](const auto& d) {
        return d.getProperties().deviceType == vk::PhysicalDeviceType::eDiscreteGpu; });
    if (gpu == devices.end()) gpu = devices.begin();
    if (gpu == devices.end()) throw std::runtime_error("No Vulkan device");
    auto families = gpu->getQueueFamilyProperties();
    auto graphics = std::find_if(families.begin(), families.end(), [](const auto& f) {
        return bool(f.queueFlags & vk::QueueFlagBits::eGraphics); });
    if (graphics == families.end()) throw std::runtime_error("No graphics queue");
    uint32_t family = static_cast<uint32_t>(graphics - families.begin());
    float priority = 1;
    vk::DeviceQueueCreateInfo queueInfo{{}, family, 1, &priority};
    vk::raii::Device device(*gpu, vk::DeviceCreateInfo{{}, queueInfo});
    auto queue = device.getQueue(family, 0);
    vk::PushConstantRange range{vk::ShaderStageFlagBits::eVertex, 0, sizeof(Camera::ClipRows)};
    auto layout = device.createPipelineLayout({{}, {}, range});
    vk::raii::Pipeline pipeline{nullptr};
    auto drawPanels = [&](const vk::raii::CommandBuffer& cmd, vk::RenderPass pass, const Camera& view, vk::Extent2D extent) {
        if (!*pipeline) pipeline = panelPipeline(device, *layout, pass);
        cmd.bindPipeline(vk::PipelineBindPoint::eGraphics, *pipeline);
        cmd.setViewport(0, vk::Viewport{0, 0, float(extent.width), float(extent.height), 0, 1});
        cmd.setScissor(0, vk::Rect2D{{0, 0}, extent});
        auto rows = view.clipFromWorld(extent, 0.1f, 100.f);
        cmd.pushConstants<Camera::ClipRows>(*layout, vk::ShaderStageFlagBits::eVertex, 0, rows);
        cmd.draw(18, 1, 0, 0);
    };
    Camera camera;
    auto center = capture(*gpu, device, queue, family, camera, size, drawPanels);
    if (center != capture(*gpu, device, queue, family, camera, size, drawPanels))
        throw std::runtime_error("Repeated exposure from a fixed pose changed");
    camera.origin[0] += 0.9f;
    auto moved = capture(*gpu, device, queue, family, camera, size, drawPanels);
    size_t visible = 0;
    for (size_t i = 0; i < center.size(); i += 4) {
        if (center[i] == 255) throw std::runtime_error("Background panel visible before moving");
        if (moved[i] == 255) ++visible;
    }
    // The far panel may legitimately move outside a very narrow or subpixel view.
    if (size.height >= 64 && size.width >= size.height / 2 && visible == 0)
        throw std::runtime_error("Camera movement did not reveal the far panel");
    std::filesystem::path directory(argv[1]);
    std::filesystem::create_directories(directory);
    require(CoInitializeEx(nullptr, COINIT_MULTITHREADED));
    savePng(directory / "center.png", size, center);
    savePng(directory / "moved.png", size, moved);
    CoUninitialize();
    std::cout << gpu->getProperties().deviceName.data() << " | " << size.width << "x" << size.height << " | revealed red pixels: "
              << visible << "\n";
    return 0;
} catch (const std::exception& error) {
    std::cerr << error.what() << "\n";
    return 1;
}
