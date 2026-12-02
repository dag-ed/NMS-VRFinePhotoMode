struct Panel {
    float4 corners[8];
};

[[vk::push_constant]] ConstantBuffer<Panel> panel;

float4 FrameVS(uint vertex : SV_VertexID) : SV_Position {
    uint edge = vertex / 6;
    uint next = (edge + 1) % 4;
    uint indices[6] = {edge, next, next + 4, edge, next + 4, edge + 4};
    return panel.corners[indices[vertex % 6]];
}

float4 FramePS() : SV_Target {
    return float4(1, 1, 1, 1);
}

struct ImageVertex {
    float4 position : SV_Position;
    float2 uv : TEXCOORD0;
};

ImageVertex PreviewVS(uint vertex : SV_VertexID) {
    uint indices[6] = {0, 1, 2, 0, 2, 3};
    float2 uv[4] = {float2(0, 0), float2(1, 0), float2(1, 1), float2(0, 1)};
    uint corner = indices[vertex];
    ImageVertex result;
    result.position = panel.corners[corner];
    result.uv = uv[corner];
    return result;
}

[[vk::binding(0, 0)]] Texture2D<float4> image;
[[vk::binding(1, 0)]] SamplerState image_sampler;

float4 PreviewPS(ImageVertex vertex) : SV_Target {
    return float4(image.Sample(image_sampler, vertex.uv).rgb, 1);
}
