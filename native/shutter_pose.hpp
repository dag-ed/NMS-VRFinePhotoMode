#pragma once

namespace nms_photo {

// The stock desktop shutter copies four packed vectors. A local translation
// is composed across all four lanes of the position vector by the scene graph.
struct alignas(16) ShutterPose {
    float right[4], up[4], forward[4], position[4];
};
static_assert(sizeof(ShutterPose) == 64);

inline ShutterPose offset_shutter(const ShutterPose& camera, float local_x) {
    ShutterPose photo = camera;
    if (local_x != 0.0f) {
        for (int lane = 0; lane < 4; ++lane) {
            photo.position[lane] += local_x * camera.right[lane];
        }
    }
    return photo;
}

} // namespace nms_photo
