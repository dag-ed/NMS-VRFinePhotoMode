// Test-only entry points for exercising the native component in Unicorn.
#include "../native/photo_nodes.hpp"
#include "../native/shutter_pose.hpp"

using namespace nms_photo;
static PhotoNodes nodes;

extern "C" __declspec(dllexport) bool open_photo(const NodeApi* api, Handle root, Handle pipeline) {
    return nodes.open(*api, root, pipeline);
}

extern "C" __declspec(dllexport) void close_photo(const NodeApi* api) {
    nodes.close(*api);
}

extern "C" __declspec(dllexport) Handle photo_camera() { return nodes.camera(); }
extern "C" __declspec(dllexport) Handle photo_group() { return nodes.group(); }

// This emulator-only DLL is linked without a CRT or an entry point.
extern "C" { int _fltused = 0; }
extern "C" __declspec(dllexport) void translated_photo(
    const ShutterPose* source, ShutterPose* destination, const float* local_x) {
    *destination = offset_shutter(*source, *local_x);
}
