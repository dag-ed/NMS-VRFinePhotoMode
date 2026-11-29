#pragma once

namespace nms_photo {

using Handle = unsigned int;
constexpr Handle invalid_node = 0x7ffff;

inline bool valid_node(Handle node) {
    return (node >> 19) != 0 && (node & invalid_node) != invalid_node;
}

// Called by the scene owner on its update thread, with the matching scene
// still alive. Removal queues a subtree for the engine to retire.
struct NodeApi {
    Handle* (*add_group)(Handle*, Handle parent, const char* name);
    Handle* (*add_camera)(Handle*, Handle parent, const char* name, Handle pipeline);
    void (*remove_node)(Handle node, bool option);
};

class PhotoNodes {
public:
    PhotoNodes() = default;
    PhotoNodes(const PhotoNodes&) = delete;
    PhotoNodes& operator=(const PhotoNodes&) = delete;

    bool open(const NodeApi& api, Handle scene_root, Handle pipeline) {
        if (!valid_node(scene_root) || !pipeline) return false;
        if (valid_node(camera_)) return root_ == scene_root && pipeline_ == pipeline;

        Handle group = invalid_node;
        api.add_group(&group, scene_root, "NMSPhotoGroup");
        if (!valid_node(group)) return false;
        Handle camera = invalid_node;
        api.add_camera(&camera, group, "NMSPhotoCamera", pipeline);
        if (!valid_node(camera)) {
            api.remove_node(group, false);
            return false;
        }
        root_ = scene_root;
        pipeline_ = pipeline;
        group_ = group;
        camera_ = camera;
        return true;
    }

    // Call before scene teardown, after the last photo render has completed.
    void close(const NodeApi& api) {
        const Handle owned_group = group_;
        group_ = camera_ = root_ = invalid_node;
        pipeline_ = 0;
        if (valid_node(owned_group)) api.remove_node(owned_group, false);
    }

    Handle group() const { return group_; }
    Handle camera() const { return camera_; }

private:
    Handle root_ = invalid_node;
    Handle pipeline_ = 0;
    Handle group_ = invalid_node;
    Handle camera_ = invalid_node;
};

} // namespace nms_photo
