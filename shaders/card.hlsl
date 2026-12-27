// The card's body with its two soft shadows, drawn over the whole (otherwise transparent) window.

cbuffer Card : register(b0) {
    float4 rect;     // x, y, width, height in pixels
    float4 fill;     // sRGB, straight alpha
    float4 edge;     // a hairline inside the outline, sRGB, straight alpha
    float radius;
    float scale;     // pixels per logical pixel
    float far_dark;  // how dark the large and the small shadow are
    float near_dark;
};

float4 vs_card(uint id : SV_VertexID) : SV_Position {
    float2 p = float2((id << 1) & 2, id & 2);
    return float4(p * float2(2, -2) + float2(-1, 1), 0, 1);
}

float outline(float2 p, float grow, float dy) {
    float2 half_size = rect.zw * 0.5 + grow;
    float r = max(radius + grow, 0);
    float2 q = abs(p - rect.xy - rect.zw * 0.5 - float2(0, dy)) - half_size + r;
    return length(max(q, 0)) + min(max(q.x, q.y), 0) - r;
}

// The falloff of a blurred edge: close to the error function.
float shadow(float d, float sigma) {
    return 1 / (1 + exp(1.7 * d / sigma));
}

float4 ps_card(float4 at : SV_Position) : SV_Target {
    float2 p = at.xy;
    float d = outline(p, 0, 0);
    float body = saturate(0.5 - d);
    float line_in = saturate(0.5 - d) - saturate(0.5 - (d + max(1, scale)));

    float a = far_dark * shadow(outline(p, -12 * scale, 28 * scale), 30 * scale);
    a = a + (1 - a) * near_dark * shadow(outline(p, 0, 6 * scale), 8 * scale);
    // To nothing at the window's edge, and a little noise against bands.
    a = saturate(a - 0.004 + (frac(52.9829189 * frac(dot(p, float2(0.06711056, 0.00583715)))) - 0.5) / 255);

    float3 c = lerp(fill.rgb, edge.rgb, edge.a * line_in);
    float alpha = body * fill.a;
    return float4(c * alpha, alpha + a * (1 - body));
}

cbuffer Picture : register(b1) {
    float4 place;    // where the device's picture goes, in pixels
    float2 window;
    float pixel;     // how many pixels each of its own takes
    float unused;
};

Texture2D picture : register(t0);

float4 vs_picture(uint id : SV_VertexID) : SV_Position {
    float2 p = (place.xy + float2(id & 1, id >> 1) * place.zw) / window;
    return float4(p * float2(2, -2) + float2(-1, 1), 0, 1);
}

float4 ps_picture(float4 at : SV_Position) : SV_Target {
    return picture.Load(int3((at.xy - place.xy) / pixel, 0));
}
