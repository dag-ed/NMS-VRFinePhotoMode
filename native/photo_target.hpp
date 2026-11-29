#pragma once
#include <vulkan/vulkan_raii.hpp>
#include <algorithm>
#include <array>
#include <cmath>
#include <cstdint>
#include <cstring>
#include <stdexcept>
#include <string>
#include <vector>

namespace nms_photo {
using Vec3 = std::array<float, 3>;

// Camera-local axes in world coordinates. The caller supplies an orthonormal
// basis. Positive camera Z is forward, positive world-up projects toward row 0.
struct Camera {
    Vec3 origin{}, right{1, 0, 0}, up{0, 1, 0}, forward{0, 0, 1};
    float verticalFovRadians = 1.04719755f;

    using ClipRows = std::array<std::array<float, 4>, 4>;
    ClipRows clipFromWorld(vk::Extent2D extent, float nearZ, float farZ) const {
        if (!extent.width || !extent.height || !(nearZ > 0 && farZ > nearZ) ||
            !(verticalFovRadians > 0 && verticalFovRadians < 3.14159265f))
            throw std::invalid_argument("Invalid photo camera projection");
        auto row = [&](Vec3 axis, float scale, float offset = 0.f) -> std::array<float, 4> {
            float translation = -(origin[0]*axis[0] + origin[1]*axis[1] + origin[2]*axis[2]);
            return {scale*axis[0], scale*axis[1], scale*axis[2], scale*translation + offset};
        };
        float focal = 1.f / std::tan(verticalFovRadians / 2);
        float depth = farZ / (farZ - nearZ);
        return {row(right, focal * extent.height / extent.width), row(up, -focal),
                row(forward, depth, -nearZ * depth), row(forward, 1.f)};
    }
};

inline uint32_t memoryType(const vk::PhysicalDeviceMemoryProperties& memory,
                           uint32_t allowed, vk::MemoryPropertyFlags required) {
    for (uint32_t i = 0; i < memory.memoryTypeCount; ++i) {
        if ((allowed & (1u << i)) && (memory.memoryTypes[i].propertyFlags & required) == required)
            return i;
    }
    throw std::runtime_error("No compatible Vulkan memory type for capture");
}

// One mono exposure. GPU objects referenced by draw must survive until this
// function returns. Integration with the game's scene renderer is pending.
// Call on a thread that owns or externally synchronizes the supplied queue.
template<class Draw>
std::vector<uint8_t> capture(const vk::raii::PhysicalDevice& gpu, const vk::raii::Device& device,
        const vk::raii::Queue& queue, uint32_t family, const Camera& camera, vk::Extent2D extent, Draw draw) {
    constexpr auto format = vk::Format::eR8G8B8A8Unorm;
    constexpr auto colorUsage = vk::ImageUsageFlagBits::eColorAttachment | vk::ImageUsageFlagBits::eTransferSrc;
    constexpr auto depthUsage = vk::ImageUsageFlagBits::eDepthStencilAttachment;
    auto depthFormat = vk::Format::eD32Sfloat;
    if (!(gpu.getFormatProperties(depthFormat).optimalTilingFeatures & vk::FormatFeatureFlagBits::eDepthStencilAttachment))
        depthFormat = vk::Format::eD16Unorm;
    auto colorCaps = gpu.getImageFormatProperties(format, vk::ImageType::e2D, vk::ImageTiling::eOptimal, colorUsage, {});
    auto depthCaps = gpu.getImageFormatProperties(depthFormat, vk::ImageType::e2D, vk::ImageTiling::eOptimal, depthUsage, {});
    auto limits = gpu.getProperties().limits;
    uint32_t maxWidth = (std::min)({limits.maxFramebufferWidth, limits.maxViewportDimensions[0], colorCaps.maxExtent.width, depthCaps.maxExtent.width});
    uint32_t maxHeight = (std::min)({limits.maxFramebufferHeight, limits.maxViewportDimensions[1], colorCaps.maxExtent.height, depthCaps.maxExtent.height});
    if (!extent.width || !extent.height || extent.width > maxWidth || extent.height > maxHeight)
        throw std::invalid_argument("Capture dimensions exceed the supported range (1.." + std::to_string(maxWidth) +
                                    " by 1.." + std::to_string(maxHeight) + ")");
    const uint64_t bytes = uint64_t(extent.width) * extent.height * 4;
    if (bytes > colorCaps.maxResourceSize || bytes > std::vector<uint8_t>().max_size())
        throw std::length_error("Capture exceeds single image or readback size limit");
    const auto memory = gpu.getMemoryProperties();
    // Bound memory must outlive its image/buffer.
    vk::raii::DeviceMemory imageMemory{nullptr}, depthMemory{nullptr}, stagingMemory{nullptr};
    vk::raii::Image image(device, vk::ImageCreateInfo{{}, vk::ImageType::e2D, format,
        {extent.width, extent.height, 1}, 1, 1, vk::SampleCountFlagBits::e1,
        vk::ImageTiling::eOptimal, colorUsage});
    vk::raii::Image depthImage(device, vk::ImageCreateInfo{{}, vk::ImageType::e2D, depthFormat,
        {extent.width, extent.height, 1}, 1, 1, vk::SampleCountFlagBits::e1, vk::ImageTiling::eOptimal, depthUsage});
    vk::raii::Buffer staging(device, vk::BufferCreateInfo{{}, bytes, vk::BufferUsageFlagBits::eTransferDst});
    std::array<vk::DeviceSize, VK_MAX_MEMORY_HEAPS> heapUsed{};
    auto allocation = [&](auto& resource, vk::MemoryPropertyFlags flags) {
        auto req = resource.getMemoryRequirements();
        auto type = memoryType(memory, req.memoryTypeBits, flags);
        auto heap = memory.memoryTypes[type].heapIndex;
        if (req.size > memory.memoryHeaps[heap].size - heapUsed[heap])
            throw std::length_error("Capture exceeds the selected Vulkan memory heap");
        heapUsed[heap] += req.size;
        return vk::MemoryAllocateInfo{req.size, type};
    };
    auto colorAllocation = allocation(image, vk::MemoryPropertyFlagBits::eDeviceLocal);
    auto depthAllocation = allocation(depthImage, vk::MemoryPropertyFlagBits::eDeviceLocal);
    auto stagingAllocation = allocation(staging, vk::MemoryPropertyFlagBits::eHostVisible | vk::MemoryPropertyFlagBits::eHostCoherent);
    imageMemory = device.allocateMemory(colorAllocation);
    depthMemory = device.allocateMemory(depthAllocation);
    stagingMemory = device.allocateMemory(stagingAllocation);
    image.bindMemory(*imageMemory, 0);
    depthImage.bindMemory(*depthMemory, 0);
    staging.bindMemory(*stagingMemory, 0);

    vk::ImageSubresourceRange colorRange{vk::ImageAspectFlagBits::eColor, 0, 1, 0, 1};
    auto view = device.createImageView({{}, *image, vk::ImageViewType::e2D, format, {}, colorRange});
    auto depthView = device.createImageView({{}, *depthImage, vk::ImageViewType::e2D, depthFormat, {},
        {vk::ImageAspectFlagBits::eDepth, 0, 1, 0, 1}});
    vk::AttachmentDescription attachment{{}, format, vk::SampleCountFlagBits::e1,
        vk::AttachmentLoadOp::eClear, vk::AttachmentStoreOp::eStore,
        vk::AttachmentLoadOp::eDontCare, vk::AttachmentStoreOp::eDontCare,
        vk::ImageLayout::eUndefined, vk::ImageLayout::eColorAttachmentOptimal};
    vk::AttachmentReference color{0, vk::ImageLayout::eColorAttachmentOptimal};
    vk::AttachmentDescription depthAttachment{{}, depthFormat, vk::SampleCountFlagBits::e1,
        vk::AttachmentLoadOp::eClear, vk::AttachmentStoreOp::eDontCare,
        vk::AttachmentLoadOp::eDontCare, vk::AttachmentStoreOp::eDontCare,
        vk::ImageLayout::eUndefined, vk::ImageLayout::eDepthStencilAttachmentOptimal};
    std::array descriptions{attachment, depthAttachment};
    vk::AttachmentReference depthRef{1, vk::ImageLayout::eDepthStencilAttachmentOptimal};
    vk::SubpassDescription subpass{{}, vk::PipelineBindPoint::eGraphics, {}, color, {}, &depthRef};
    auto pass = device.createRenderPass({{}, descriptions, subpass});
    std::array views{*view, *depthView};
    auto framebuffer = device.createFramebuffer({{}, *pass, views, extent.width, extent.height, 1});
    auto pool = device.createCommandPool({vk::CommandPoolCreateFlagBits::eTransient, family});
    auto commands = device.allocateCommandBuffers({*pool, vk::CommandBufferLevel::ePrimary, 1});
    auto& cmd = commands.front();
    cmd.begin({vk::CommandBufferUsageFlagBits::eOneTimeSubmit});
    vk::ClearValue background{vk::ClearColorValue{std::array<float, 4>{0, 0, 0, 1}}};
    std::array clears{background, vk::ClearValue{vk::ClearDepthStencilValue{1, 0}}};
    cmd.beginRenderPass({*pass, *framebuffer, {{0, 0}, extent}, clears}, vk::SubpassContents::eInline);
    draw(cmd, *pass, camera, extent);
    cmd.endRenderPass();
    vk::ImageMemoryBarrier toCopy{vk::AccessFlagBits::eColorAttachmentWrite,
        vk::AccessFlagBits::eTransferRead, vk::ImageLayout::eColorAttachmentOptimal,
        vk::ImageLayout::eTransferSrcOptimal, VK_QUEUE_FAMILY_IGNORED, VK_QUEUE_FAMILY_IGNORED,
        *image, colorRange};
    cmd.pipelineBarrier(vk::PipelineStageFlagBits::eColorAttachmentOutput,
        vk::PipelineStageFlagBits::eTransfer, {}, {}, {}, toCopy);
    vk::BufferImageCopy copy{0, 0, 0, {vk::ImageAspectFlagBits::eColor, 0, 0, 1},
        {0, 0, 0}, {extent.width, extent.height, 1}};
    cmd.copyImageToBuffer(*image, vk::ImageLayout::eTransferSrcOptimal, *staging, copy);
    vk::MemoryBarrier hostRead{vk::AccessFlagBits::eTransferWrite, vk::AccessFlagBits::eHostRead};
    cmd.pipelineBarrier(vk::PipelineStageFlagBits::eTransfer, vk::PipelineStageFlagBits::eHost,
                        {}, hostRead, {}, {});
    cmd.end();
    auto fence = device.createFence({});
    queue.submit(vk::SubmitInfo{{}, {}, *cmd}, *fence);
    if (device.waitForFences(*fence, true, UINT64_MAX) != vk::Result::eSuccess)
        throw std::runtime_error("Capture fence did not signal");
    std::vector<uint8_t> pixels(bytes);
    std::memcpy(pixels.data(), stagingMemory.mapMemory(0, bytes), bytes);
    stagingMemory.unmapMemory();
    return pixels;
}
}
