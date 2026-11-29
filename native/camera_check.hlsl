// Near panel is submitted FIRST. Only depth testing can keep it in front.
struct CameraTransform {
    float4 clipX, clipY, clipZ, clipW;
};
[[vk::push_constant]] ConstantBuffer<CameraTransform> view;

struct Vertex {
    float4 position : SV_Position;
    float3 color : COLOR0;
};

Vertex vsMain(uint vertex : SV_VertexID) {
    static const float2 corners[6] = {
        float2(-1, -1), float2(1, -1), float2(1, 1),
        float2(-1, -1), float2(1, 1), float2(-1, 1)
    };
    bool nearPanel = vertex < 6;
    bool marker = vertex >= 12;
    float2 corner = corners[vertex % 6] * (marker ? 0.12 : (nearPanel ? 0.32 : 0.65));
    if (marker) corner += float2(0.55, 0.9);
    float4 world = float4(corner, marker ? 4.0 : (nearPanel ? 3.0 : 8.0), 1);
    Vertex output;
    output.position = float4(dot(view.clipX, world), dot(view.clipY, world),
                             dot(view.clipZ, world), dot(view.clipW, world));
    output.color = marker ? float3(0, 1, 0) : (nearPanel ? float3(0, 0, 1) : float3(1, 0, 0));
    return output;
}

float4 psMain(Vertex input) : SV_Target {
    return float4(input.color, 1);
}
