use std::{ffi::c_void, io::Cursor, ptr};

use ash::vk;
use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleA, GetProcAddress};

use crate::display_geometry::{self, Eye, Frame};

use super::Preview;

const MAX_STEREO_IMAGES: usize = 3;
const COLOR: vk::ImageSubresourceRange = vk::ImageSubresourceRange {
    aspect_mask: vk::ImageAspectFlags::COLOR,
    base_mip_level: 0,
    level_count: 1,
    base_array_layer: 0,
    layer_count: 1,
};
const LAYER: vk::ImageSubresourceLayers = vk::ImageSubresourceLayers {
    aspect_mask: vk::ImageAspectFlags::COLOR,
    mip_level: 0,
    base_array_layer: 0,
    layer_count: 1,
};

#[derive(Clone, Copy)]
pub(super) struct StereoImage {
    pub image: vk::Image,
    pub device: vk::Device,
    pub physical: vk::PhysicalDevice,
    pub width: u32,
    pub height: u32,
}

impl StereoImage {
    pub fn supported(self) -> bool {
        self.image != vk::Image::null()
            && self.device != vk::Device::null()
            && self.physical != vk::PhysicalDevice::null()
            && self.width.is_multiple_of(2)
            && (2..=8192).contains(&self.width)
            && (2..=8192).contains(&self.height)
    }
}

#[derive(Debug)]
pub(super) enum Error {
    MissingLoader,
    NoMemory,
    Shader,
    TooManyStereoImages,
    Vulkan(vk::Result),
}

impl From<vk::Result> for Error {
    fn from(result: vk::Result) -> Self {
        Self::Vulkan(result)
    }
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::MissingLoader => f.write_str("The game did not expose the Vulkan loader"),
            Self::NoMemory => f.write_str("No compatible device-local memory"),
            Self::TooManyStereoImages => f.write_str("Unexpected number of game stereo images"),
            Self::Shader => f.write_str("Invalid photo display shader"),
            Self::Vulkan(result) => write!(f, "Vulkan result {}", result.as_raw()),
        }
    }
}
impl std::error::Error for Error {}

pub(super) struct Gpu {
    device: ash::Device,
    key: StereoImage,
    memory: vk::PhysicalDeviceMemoryProperties,
    pass: vk::RenderPass,
    layout: vk::PipelineLayout,
    frame: vk::Pipeline,
    panel: vk::Pipeline,
    descriptor_layout: vk::DescriptorSetLayout,
    descriptors: vk::DescriptorPool,
    sampler: vk::Sampler,
    attachments: Vec<Attachment>,
    preview: Option<PreviewTarget>,
}

struct Attachment {
    image: vk::Image,
    view: vk::ImageView,
    framebuffer: vk::Framebuffer,
    width: u32,
    height: u32,
}

struct Image {
    handle: vk::Image,
    memory: vk::DeviceMemory,
    view: vk::ImageView,
    device: ash::Device,
}

impl Drop for Image {
    fn drop(&mut self) {
        // The caller only drops unsubmitted allocations or resources whose
        // uses have completed on the owning queue.
        unsafe {
            if self.view != vk::ImageView::null() {
                self.device.destroy_image_view(self.view, None);
            }
            self.device.destroy_image(self.handle, None);
            if self.memory != vk::DeviceMemory::null() {
                self.device.free_memory(self.memory, None);
            }
        }
    }
}

struct UploadBuffer {
    handle: vk::Buffer,
    memory: vk::DeviceMemory,
    device: ash::Device,
}

impl Drop for UploadBuffer {
    fn drop(&mut self) {
        unsafe {
            self.device.destroy_buffer(self.handle, None);
            if self.memory != vk::DeviceMemory::null() {
                self.device.free_memory(self.memory, None);
            }
        }
    }
}

struct PreviewTarget {
    image: Image,
    buffer: UploadBuffer,
    descriptor: vk::DescriptorSet,
    extent: vk::Extent3D,
    serial: Option<u64>,
}

impl Gpu {
    /// The caller supplies live Vulkan handles from the verified game.
    pub unsafe fn new(texture: StereoImage) -> Result<Self, Error> {
        let module = unsafe { GetModuleHandleA(c"vulkan-1.dll".as_ptr().cast()) };
        if module.is_null() {
            return Err(Error::MissingLoader);
        }
        let proc_addr = unsafe { GetProcAddress(module, c"vkGetDeviceProcAddr".as_ptr().cast()) }
            .ok_or(Error::MissingLoader)?;
        let get_memory = unsafe {
            GetProcAddress(
                module,
                c"vkGetPhysicalDeviceMemoryProperties".as_ptr().cast(),
            )
        }
        .ok_or(Error::MissingLoader)?;
        let get_proc: vk::PFN_vkGetDeviceProcAddr = unsafe { std::mem::transmute(proc_addr) };
        let get_memory: vk::PFN_vkGetPhysicalDeviceMemoryProperties =
            unsafe { std::mem::transmute(get_memory) };
        let device = unsafe {
            ash::Device::load_with(
                |name| {
                    get_proc(texture.device, name.as_ptr())
                        .map_or(ptr::null(), |f| f as *const c_void)
                },
                texture.device,
            )
        };
        let mut memory = vk::PhysicalDeviceMemoryProperties::default();
        unsafe { get_memory(texture.physical, &mut memory) };
        let mut gpu = Self {
            device,
            key: texture,
            memory,
            pass: vk::RenderPass::null(),
            layout: vk::PipelineLayout::null(),
            frame: vk::Pipeline::null(),
            panel: vk::Pipeline::null(),
            descriptor_layout: vk::DescriptorSetLayout::null(),
            descriptors: vk::DescriptorPool::null(),
            sampler: vk::Sampler::null(),
            attachments: Vec::new(),
            preview: None,
        };
        unsafe {
            gpu.create_draw_resources()?;
        }
        Ok(gpu)
    }

    pub fn device(&self) -> vk::Device {
        self.key.device
    }

    pub fn matches(&self, source: StereoImage) -> bool {
        source.device == self.key.device && source.physical == self.key.physical
    }

    /// Records into the game's graphics command buffer after its final VR
    /// transition. The native submit and synchronization remain in charge.
    pub unsafe fn compose(
        &mut self,
        command: vk::CommandBuffer,
        source: StereoImage,
        eyes: [Eye; 2],
        frame: Option<Frame>,
        preview: Option<&Preview>,
    ) -> Result<(), Error> {
        let framebuffer = unsafe { self.framebuffer(source)? };
        if let Some(preview) = preview
            && self.preview.is_none()
        {
            self.preview = Some(unsafe {
                self.create_preview((preview.size.width(), preview.size.height()))?
            });
        }
        let preview = preview.filter(|preview| {
            self.preview.as_ref().is_some_and(|target| {
                target.extent.width == preview.size.width()
                    && target.extent.height == preview.size.height()
            })
        });
        if let (Some(preview), Some(target)) = (preview, self.preview.as_ref())
            && target.serial != Some(preview.serial)
        {
            unsafe { self.record_upload(command, target, preview) };
            if let Some(target) = self.preview.as_mut() {
                target.serial = Some(preview.serial);
            }
        }
        unsafe { self.record_frame(command, source, framebuffer, eyes, frame, preview) };
        Ok(())
    }

    /// Called before the game destroys an image, after its deferred queue
    /// has retired submissions referring to the image.
    pub unsafe fn release_attachment(&mut self, image: vk::Image) {
        if let Some(index) = self
            .attachments
            .iter()
            .position(|entry| entry.image == image)
        {
            let entry = self.attachments.swap_remove(index);
            unsafe {
                self.device.destroy_framebuffer(entry.framebuffer, None);
                self.device.destroy_image_view(entry.view, None);
            }
        }
    }

    fn memory_type(&self, compatible: u32) -> Result<u32, Error> {
        (0..self.memory.memory_type_count)
            .find(|index| {
                compatible & (1 << index) != 0
                    && self.memory.memory_types[*index as usize]
                        .property_flags
                        .contains(vk::MemoryPropertyFlags::DEVICE_LOCAL)
            })
            .ok_or(Error::NoMemory)
    }

    unsafe fn image(
        &self,
        extent: vk::Extent3D,
        format: vk::Format,
        usage: vk::ImageUsageFlags,
    ) -> Result<Image, Error> {
        let device = &self.device;
        let handle = unsafe {
            device.create_image(
                &vk::ImageCreateInfo::default()
                    .image_type(vk::ImageType::TYPE_2D)
                    .format(format)
                    .extent(extent)
                    .mip_levels(1)
                    .array_layers(1)
                    .samples(vk::SampleCountFlags::TYPE_1)
                    .tiling(vk::ImageTiling::OPTIMAL)
                    .usage(usage)
                    .sharing_mode(vk::SharingMode::EXCLUSIVE),
                None,
            )
        }?;
        let mut result = Image {
            handle,
            memory: vk::DeviceMemory::null(),
            view: vk::ImageView::null(),
            device: device.clone(),
        };
        unsafe {
            let requirements = device.get_image_memory_requirements(handle);
            result.memory = device.allocate_memory(
                &vk::MemoryAllocateInfo::default()
                    .allocation_size(requirements.size)
                    .memory_type_index(self.memory_type(requirements.memory_type_bits)?),
                None,
            )?;
            device.bind_image_memory(handle, result.memory, 0)?;
            result.view = device.create_image_view(
                &vk::ImageViewCreateInfo::default()
                    .image(handle)
                    .view_type(vk::ImageViewType::TYPE_2D)
                    .format(format)
                    .subresource_range(COLOR),
                None,
            )?;
        }
        Ok(result)
    }

    unsafe fn framebuffer(&mut self, source: StereoImage) -> Result<vk::Framebuffer, Error> {
        if let Some(entry) = self
            .attachments
            .iter()
            .find(|entry| entry.image == source.image)
        {
            return if (entry.width, entry.height) == (source.width, source.height) {
                Ok(entry.framebuffer)
            } else {
                Err(Error::TooManyStereoImages)
            };
        }
        if self.attachments.len() >= MAX_STEREO_IMAGES {
            return Err(Error::TooManyStereoImages);
        }
        let device = &self.device;
        let view = unsafe {
            device.create_image_view(
                &vk::ImageViewCreateInfo::default()
                    .image(source.image)
                    .view_type(vk::ImageViewType::TYPE_2D)
                    .format(vk::Format::R8G8B8A8_UNORM)
                    .subresource_range(COLOR),
                None,
            )?
        };
        let result = unsafe {
            device.create_framebuffer(
                &vk::FramebufferCreateInfo::default()
                    .render_pass(self.pass)
                    .attachments(&[view])
                    .width(source.width)
                    .height(source.height)
                    .layers(1),
                None,
            )
        };
        match result {
            Ok(framebuffer) => {
                self.attachments.push(Attachment {
                    image: source.image,
                    view,
                    framebuffer,
                    width: source.width,
                    height: source.height,
                });
                Ok(framebuffer)
            }
            Err(error) => {
                unsafe { device.destroy_image_view(view, None) };
                Err(error.into())
            }
        }
    }

    unsafe fn create_preview(&self, (width, height): (u32, u32)) -> Result<PreviewTarget, Error> {
        let extent = vk::Extent3D {
            width,
            height,
            depth: 1,
        };
        let image = unsafe {
            self.image(
                extent,
                vk::Format::R8G8B8A8_UNORM,
                vk::ImageUsageFlags::TRANSFER_DST | vk::ImageUsageFlags::SAMPLED,
            )
        }?;
        let device = &self.device;
        let handle = unsafe {
            device.create_buffer(
                &vk::BufferCreateInfo::default()
                    .size(u64::from(width) * u64::from(height) * 4)
                    .usage(vk::BufferUsageFlags::TRANSFER_DST | vk::BufferUsageFlags::TRANSFER_SRC)
                    .sharing_mode(vk::SharingMode::EXCLUSIVE),
                None,
            )
        }?;
        let mut buffer = UploadBuffer {
            handle,
            memory: vk::DeviceMemory::null(),
            device: device.clone(),
        };
        let layout = [self.descriptor_layout];
        let descriptor;
        unsafe {
            let requirements = device.get_buffer_memory_requirements(handle);
            buffer.memory = device.allocate_memory(
                &vk::MemoryAllocateInfo::default()
                    .allocation_size(requirements.size)
                    .memory_type_index(self.memory_type(requirements.memory_type_bits)?),
                None,
            )?;
            device.bind_buffer_memory(handle, buffer.memory, 0)?;
            descriptor = device.allocate_descriptor_sets(
                &vk::DescriptorSetAllocateInfo::default()
                    .descriptor_pool(self.descriptors)
                    .set_layouts(&layout),
            )?[0];
            let images = [vk::DescriptorImageInfo::default()
                .image_view(image.view)
                .image_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)];
            let samplers = [vk::DescriptorImageInfo::default().sampler(self.sampler)];
            device.update_descriptor_sets(
                &[
                    vk::WriteDescriptorSet::default()
                        .dst_set(descriptor)
                        .dst_binding(0)
                        .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                        .image_info(&images),
                    vk::WriteDescriptorSet::default()
                        .dst_set(descriptor)
                        .dst_binding(1)
                        .descriptor_type(vk::DescriptorType::SAMPLER)
                        .image_info(&samplers),
                ],
                &[],
            );
        }
        Ok(PreviewTarget {
            image,
            buffer,
            descriptor,
            extent,
            serial: None,
        })
    }

    unsafe fn create_draw_resources(&mut self) -> Result<(), Error> {
        let device = &self.device;
        let context = vk::ShaderStageFlags::FRAGMENT;
        let bindings = [
            vk::DescriptorSetLayoutBinding::default()
                .binding(0)
                .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                .descriptor_count(1)
                .stage_flags(context),
            vk::DescriptorSetLayoutBinding::default()
                .binding(1)
                .descriptor_type(vk::DescriptorType::SAMPLER)
                .descriptor_count(1)
                .stage_flags(context),
        ];
        let pool_sizes = [
            vk::DescriptorPoolSize {
                ty: vk::DescriptorType::SAMPLED_IMAGE,
                descriptor_count: 1,
            },
            vk::DescriptorPoolSize {
                ty: vk::DescriptorType::SAMPLER,
                descriptor_count: 1,
            },
        ];
        let attachments = [vk::AttachmentDescription::default()
            .format(vk::Format::R8G8B8A8_UNORM)
            .samples(vk::SampleCountFlags::TYPE_1)
            .load_op(vk::AttachmentLoadOp::LOAD)
            .store_op(vk::AttachmentStoreOp::STORE)
            .initial_layout(vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL)
            .final_layout(vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL)];
        let color = [vk::AttachmentReference::default()
            .attachment(0)
            .layout(vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL)];
        let subpasses = [vk::SubpassDescription::default()
            .pipeline_bind_point(vk::PipelineBindPoint::GRAPHICS)
            .color_attachments(&color)];
        unsafe {
            self.descriptor_layout = device.create_descriptor_set_layout(
                &vk::DescriptorSetLayoutCreateInfo::default().bindings(&bindings),
                None,
            )?;
            self.descriptors = device.create_descriptor_pool(
                &vk::DescriptorPoolCreateInfo::default()
                    .pool_sizes(&pool_sizes)
                    .max_sets(1),
                None,
            )?;
            self.sampler = device.create_sampler(
                &vk::SamplerCreateInfo::default()
                    .min_filter(vk::Filter::LINEAR)
                    .mag_filter(vk::Filter::LINEAR)
                    .address_mode_u(vk::SamplerAddressMode::CLAMP_TO_EDGE)
                    .address_mode_v(vk::SamplerAddressMode::CLAMP_TO_EDGE),
                None,
            )?;
            let sets = [self.descriptor_layout];
            let ranges = [vk::PushConstantRange::default()
                .stage_flags(vk::ShaderStageFlags::VERTEX)
                .size(128)];
            self.layout = device.create_pipeline_layout(
                &vk::PipelineLayoutCreateInfo::default()
                    .set_layouts(&sets)
                    .push_constant_ranges(&ranges),
                None,
            )?;
            self.pass = device.create_render_pass(
                &vk::RenderPassCreateInfo::default()
                    .attachments(&attachments)
                    .subpasses(&subpasses),
                None,
            )?;
            self.frame = self.pipeline(
                (c"FrameVS", include_bytes!("FrameVS.spv")),
                (c"FramePS", include_bytes!("FramePS.spv")),
            )?;
            self.panel = self.pipeline(
                (c"PreviewVS", include_bytes!("PreviewVS.spv")),
                (c"PreviewPS", include_bytes!("PreviewPS.spv")),
            )?;
        }
        Ok(())
    }

    unsafe fn pipeline(
        &self,
        vs: (&std::ffi::CStr, &[u8]),
        ps: (&std::ffi::CStr, &[u8]),
    ) -> Result<vk::Pipeline, Error> {
        let device = &self.device;
        let code =
            |bytes: &[u8]| ash::util::read_spv(&mut Cursor::new(bytes)).map_err(|_| Error::Shader);
        let vs_code = code(vs.1)?;
        let ps_code = code(ps.1)?;
        let vertex = unsafe {
            device.create_shader_module(&vk::ShaderModuleCreateInfo::default().code(&vs_code), None)
        }?;
        let fragment = match unsafe {
            device.create_shader_module(&vk::ShaderModuleCreateInfo::default().code(&ps_code), None)
        } {
            Ok(shader) => shader,
            Err(error) => {
                unsafe { device.destroy_shader_module(vertex, None) };
                return Err(error.into());
            }
        };
        let stages = [
            vk::PipelineShaderStageCreateInfo::default()
                .module(vertex)
                .name(vs.0)
                .stage(vk::ShaderStageFlags::VERTEX),
            vk::PipelineShaderStageCreateInfo::default()
                .module(fragment)
                .name(ps.0)
                .stage(vk::ShaderStageFlags::FRAGMENT),
        ];
        let vertices = vk::PipelineVertexInputStateCreateInfo::default();
        let input = vk::PipelineInputAssemblyStateCreateInfo::default()
            .topology(vk::PrimitiveTopology::TRIANGLE_LIST);
        let viewport = vk::PipelineViewportStateCreateInfo::default()
            .viewport_count(1)
            .scissor_count(1);
        let raster = vk::PipelineRasterizationStateCreateInfo::default()
            .polygon_mode(vk::PolygonMode::FILL)
            .cull_mode(vk::CullModeFlags::NONE)
            .line_width(1.0);
        let samples = vk::PipelineMultisampleStateCreateInfo::default()
            .rasterization_samples(vk::SampleCountFlags::TYPE_1);
        let attachment = [vk::PipelineColorBlendAttachmentState::default()
            .color_write_mask(vk::ColorComponentFlags::RGBA)];
        let blend = vk::PipelineColorBlendStateCreateInfo::default().attachments(&attachment);
        let states = [vk::DynamicState::VIEWPORT, vk::DynamicState::SCISSOR];
        let dynamic = vk::PipelineDynamicStateCreateInfo::default().dynamic_states(&states);
        let info = [vk::GraphicsPipelineCreateInfo::default()
            .stages(&stages)
            .vertex_input_state(&vertices)
            .input_assembly_state(&input)
            .viewport_state(&viewport)
            .rasterization_state(&raster)
            .multisample_state(&samples)
            .color_blend_state(&blend)
            .dynamic_state(&dynamic)
            .layout(self.layout)
            .render_pass(self.pass)
            .subpass(0)];
        let pipelines = unsafe {
            let pipelines =
                device.create_graphics_pipelines(vk::PipelineCache::null(), &info, None);
            device.destroy_shader_module(fragment, None);
            device.destroy_shader_module(vertex, None);
            pipelines
        };
        match pipelines {
            Ok(pipelines) => Ok(pipelines[0]),
            Err((pipelines, result)) => {
                for pipeline in pipelines
                    .into_iter()
                    .filter(|pipeline| *pipeline != vk::Pipeline::null())
                {
                    unsafe {
                        device.destroy_pipeline(pipeline, None);
                    }
                }
                Err(result.into())
            }
        }
    }

    unsafe fn record_upload(
        &self,
        command: vk::CommandBuffer,
        target: &PreviewTarget,
        preview: &Preview,
    ) {
        let device = &self.device;
        let initialized = target.serial.is_some();
        let (old_layout, access, stage) = if initialized {
            (
                vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL,
                vk::AccessFlags::SHADER_READ,
                vk::PipelineStageFlags::FRAGMENT_SHADER | vk::PipelineStageFlags::TRANSFER,
            )
        } else {
            (
                vk::ImageLayout::UNDEFINED,
                vk::AccessFlags::empty(),
                vk::PipelineStageFlags::TOP_OF_PIPE,
            )
        };
        let buffer = vk::BufferMemoryBarrier::default()
            .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
            .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
            .buffer(target.buffer.handle)
            .size(vk::WHOLE_SIZE);
        let prior_read = [buffer
            .src_access_mask(vk::AccessFlags::TRANSFER_READ)
            .dst_access_mask(vk::AccessFlags::TRANSFER_WRITE)];
        let buffer_barriers = if initialized { &prior_read[..] } else { &[] };
        let before = [image_barrier(
            target.image.handle,
            old_layout,
            vk::ImageLayout::TRANSFER_DST_OPTIMAL,
            access,
            vk::AccessFlags::TRANSFER_WRITE,
        )];
        let after_update = [buffer
            .src_access_mask(vk::AccessFlags::TRANSFER_WRITE)
            .dst_access_mask(vk::AccessFlags::TRANSFER_READ)];
        let region = [vk::BufferImageCopy::default()
            .image_subresource(LAYER)
            .image_extent(target.extent)];
        let after_copy = [image_barrier(
            target.image.handle,
            vk::ImageLayout::TRANSFER_DST_OPTIMAL,
            vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL,
            vk::AccessFlags::TRANSFER_WRITE,
            vk::AccessFlags::SHADER_READ,
        )];
        unsafe {
            device.cmd_pipeline_barrier(
                command,
                stage,
                vk::PipelineStageFlags::TRANSFER,
                vk::DependencyFlags::empty(),
                &[],
                buffer_barriers,
                &before,
            );
            // vkCmdUpdateBuffer copies these bytes while recording. Each
            // command accepts at most 64 KiB and a multiple of four bytes.
            for (index, chunk) in preview.rgba.chunks(65_536).enumerate() {
                device.cmd_update_buffer(
                    command,
                    target.buffer.handle,
                    (index * 65_536) as u64,
                    chunk,
                );
            }
            device.cmd_pipeline_barrier(
                command,
                vk::PipelineStageFlags::TRANSFER,
                vk::PipelineStageFlags::TRANSFER,
                vk::DependencyFlags::empty(),
                &[],
                &after_update,
                &[],
            );
            device.cmd_copy_buffer_to_image(
                command,
                target.buffer.handle,
                target.image.handle,
                vk::ImageLayout::TRANSFER_DST_OPTIMAL,
                &region,
            );
            device.cmd_pipeline_barrier(
                command,
                vk::PipelineStageFlags::TRANSFER,
                vk::PipelineStageFlags::FRAGMENT_SHADER,
                vk::DependencyFlags::empty(),
                &[],
                &[],
                &after_copy,
            );
        }
    }

    unsafe fn record_frame(
        &self,
        command: vk::CommandBuffer,
        source: StereoImage,
        framebuffer: vk::Framebuffer,
        eyes: [Eye; 2],
        frame: Option<Frame>,
        preview: Option<&Preview>,
    ) {
        let device = &self.device;
        // The native transition was recorded first. Load its existing
        // contents, then restore the transfer-source layout for SteamVR.
        let draw = [image_barrier(
            source.image,
            vk::ImageLayout::TRANSFER_SRC_OPTIMAL,
            vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL,
            vk::AccessFlags::MEMORY_READ | vk::AccessFlags::MEMORY_WRITE,
            vk::AccessFlags::COLOR_ATTACHMENT_READ | vk::AccessFlags::COLOR_ATTACHMENT_WRITE,
        )];
        let to_submit = [image_barrier(
            source.image,
            vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL,
            vk::ImageLayout::TRANSFER_SRC_OPTIMAL,
            vk::AccessFlags::COLOR_ATTACHMENT_WRITE,
            vk::AccessFlags::TRANSFER_READ,
        )];
        let area = vk::Rect2D {
            offset: vk::Offset2D::default(),
            extent: vk::Extent2D {
                width: source.width,
                height: source.height,
            },
        };
        let render = vk::RenderPassBeginInfo::default()
            .render_pass(self.pass)
            .framebuffer(framebuffer)
            .render_area(area);
        unsafe {
            device.cmd_pipeline_barrier(
                command,
                vk::PipelineStageFlags::ALL_COMMANDS,
                vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT,
                vk::DependencyFlags::empty(),
                &[],
                &[],
                &draw,
            );
            device.cmd_begin_render_pass(command, &render, vk::SubpassContents::INLINE);
            let eye_width = source.width / 2;
            for (index, eye) in eyes.into_iter().enumerate() {
                let x = index as u32 * eye_width;
                let viewport = vk::Viewport {
                    x: x as f32,
                    y: 0.0,
                    width: eye_width as f32,
                    height: source.height as f32,
                    min_depth: 0.0,
                    max_depth: 1.0,
                };
                let scissor = vk::Rect2D {
                    offset: vk::Offset2D { x: x as i32, y: 0 },
                    extent: vk::Extent2D {
                        width: eye_width,
                        height: source.height,
                    },
                };
                device.cmd_set_viewport(command, 0, &[viewport]);
                device.cmd_set_scissor(command, 0, &[scissor]);
                if let (Some(preview), Some(target)) = (preview, self.preview.as_ref())
                    && let Some(corners) =
                        display_geometry::preview(preview.aspect, preview.roll, eye)
                {
                    let vertices = std::array::from_fn(|index| {
                        corners.get(index).copied().unwrap_or_default()
                    });
                    device.cmd_bind_descriptor_sets(
                        command,
                        vk::PipelineBindPoint::GRAPHICS,
                        self.layout,
                        0,
                        &[target.descriptor],
                        &[],
                    );
                    self.draw(command, self.panel, &vertices, 6);
                }
                if let Some(vertices) = frame.and_then(|frame| frame.vertices(eye)) {
                    self.draw(command, self.frame, &vertices, 24);
                }
            }
            device.cmd_end_render_pass(command);
            device.cmd_pipeline_barrier(
                command,
                vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT,
                vk::PipelineStageFlags::TRANSFER,
                vk::DependencyFlags::empty(),
                &[],
                &[],
                &to_submit,
            );
        }
    }

    unsafe fn draw(
        &self,
        command: vk::CommandBuffer,
        pipeline: vk::Pipeline,
        vertices: &[[f32; 4]; 8],
        count: u32,
    ) {
        // A Rust array of f32 has no padding and temporarily exposes the
        // exact 128 bytes of the Vulkan vertex push constants.
        let bytes = unsafe {
            std::slice::from_raw_parts(vertices.as_ptr().cast::<u8>(), size_of_val(vertices))
        };
        unsafe {
            self.device
                .cmd_bind_pipeline(command, vk::PipelineBindPoint::GRAPHICS, pipeline);
            self.device.cmd_push_constants(
                command,
                self.layout,
                vk::ShaderStageFlags::VERTEX,
                0,
                bytes,
            );
            self.device.cmd_draw(command, count, 1, 0, 0);
        }
    }
}

impl Drop for Gpu {
    fn drop(&mut self) {
        // Either initialization failed before recording commands or the
        // game's device is retiring after all its submissions have completed.
        let device = &self.device;
        unsafe {
            for entry in &self.attachments {
                device.destroy_framebuffer(entry.framebuffer, None);
                device.destroy_image_view(entry.view, None);
            }
            if self.frame != vk::Pipeline::null() {
                device.destroy_pipeline(self.frame, None);
            }
            if self.panel != vk::Pipeline::null() {
                device.destroy_pipeline(self.panel, None);
            }
            if self.pass != vk::RenderPass::null() {
                device.destroy_render_pass(self.pass, None);
            }
            if self.layout != vk::PipelineLayout::null() {
                device.destroy_pipeline_layout(self.layout, None);
            }
            if self.descriptors != vk::DescriptorPool::null() {
                device.destroy_descriptor_pool(self.descriptors, None);
            }
            if self.sampler != vk::Sampler::null() {
                device.destroy_sampler(self.sampler, None);
            }
            if self.descriptor_layout != vk::DescriptorSetLayout::null() {
                device.destroy_descriptor_set_layout(self.descriptor_layout, None);
            }
        }
    }
}

fn image_barrier(
    image: vk::Image,
    old: vk::ImageLayout,
    new: vk::ImageLayout,
    src: vk::AccessFlags,
    dst: vk::AccessFlags,
) -> vk::ImageMemoryBarrier<'static> {
    vk::ImageMemoryBarrier::default()
        .image(image)
        .subresource_range(COLOR)
        .old_layout(old)
        .new_layout(new)
        .src_access_mask(src)
        .dst_access_mask(dst)
        .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
        .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
}
