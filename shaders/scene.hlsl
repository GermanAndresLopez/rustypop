// The device: physically based materials under a photo studio (a prefiltered cube of light panels) and one key light with a shadow.
// The output is sRGB-encoded and premultiplied, ready for the compositor.

cbuffer Frame : register(b0) {
    row_major float4x4 view_proj;
    row_major float4x4 light_view_proj;
    float3 eye;
    float exposure;
    float3 key_dir;
    float key_power;
    float4 sh[9]; // the studio's diffuse light
};

cbuffer Draw : register(b1) {
    row_major float4x4 world;
    row_major float4x4 normal_world;
    float4 color;    // linear, and the opacity
    float4 material; // roughness, metalness, clear coat, its roughness
    float4 flags;    // x: draws the plain colour, without light
};

TextureCube studio : register(t0);
Texture2D shadow_map : register(t1);
SamplerState linear_clamp : register(s0);
SamplerComparisonState shadow_compare : register(s1);

static const float PI = 3.14159265;
static const float LAST_MIP = 5;

struct Surface {
    float4 position : SV_Position;
    float3 world_pos : TEXCOORD0;
    float3 normal : TEXCOORD1;
};

Surface vs_model(float3 position : POSITION, float3 normal : NORMAL) {
    Surface o;
    float4 w = mul(world, float4(position, 1));
    o.position = mul(view_proj, w);
    o.world_pos = w.xyz;
    o.normal = mul((float3x3)normal_world, normal);
    return o;
}

float4 vs_depth(float3 position : POSITION) : SV_Position {
    return mul(light_view_proj, mul(world, float4(position, 1)));
}

float3 to_srgb(float3 c) {
    c = saturate(c);
    return lerp(12.92 * c, 1.055 * pow(max(c, 1e-6), 1 / 2.4) - 0.055, step(0.0031308, c));
}

// The ACES fit by Stephen Hill, with the scale the reference uses.
float3 tone_map(float3 c) {
    const float3x3 in_m = { 0.59719, 0.35458, 0.04823, 0.07600, 0.90834, 0.01566, 0.02840, 0.13383, 0.83777 };
    const float3x3 out_m = { 1.60475, -0.53108, -0.07367, -0.10208, 1.10813, -0.00605, -0.00327, -0.07276, 1.07602 };
    c = mul(in_m, c * exposure / 0.6);
    c = (c * (c + 0.0245786) - 0.000090537) / (c * (0.983729 * c + 0.4329510) + 0.238081);
    return saturate(mul(out_m, c));
}

float3 diffuse_light(float3 n) {
    float3 e = sh[0].rgb * 0.282095
        + (sh[1].rgb * n.y + sh[2].rgb * n.z + sh[3].rgb * n.x) * 0.488603
        + (sh[4].rgb * n.x * n.y + sh[5].rgb * n.y * n.z + sh[7].rgb * n.x * n.z) * 1.092548
        + sh[6].rgb * 0.315392 * (3 * n.z * n.z - 1)
        + sh[8].rgb * 0.546274 * (n.x * n.x - n.y * n.y);
    return max(e, 0);
}

// How much of the reflected light a rough surface returns (Karis).
float2 reflectance(float roughness, float nv) {
    const float4 c0 = { -1, -0.0275, -0.572, 0.022 };
    const float4 c1 = { 1, 0.0425, 1.04, -0.04 };
    float4 r = roughness * c0 + c1;
    float a = min(r.x * r.x, exp2(-9.28 * nv)) * r.x + r.y;
    return float2(-1.04, 1.04) * a + r.zw;
}

float3 key_specular(float3 f0, float roughness, float nl, float nv, float nh, float vh) {
    float a = max(roughness * roughness, 0.002);
    float a2 = a * a;
    float d = nh * nh * (a2 - 1) + 1;
    float vis = 0.5 / max(nl * sqrt(a2 + (1 - a2) * nv * nv) + nv * sqrt(a2 + (1 - a2) * nl * nl), 1e-5);
    float3 f = f0 + (1 - f0) * exp2((-5.55473 * vh - 6.98316) * vh);
    return f * vis * a2 / (PI * d * d);
}

float key_shadow(float3 p, float3 n) {
    float4 q = mul(light_view_proj, float4(p + n * 0.018, 1));
    float2 uv = q.xy * float2(0.5, -0.5) + 0.5;
    if (any(uv != saturate(uv))) return 1;
    float sum = 0;
    [unroll] for (int y = -2; y <= 2; y++)
        [unroll] for (int x = -2; x <= 2; x++)
            sum += shadow_map.SampleCmpLevelZero(shadow_compare, uv + float2(x, y) * (1.6 / 1024), q.z - 0.0006);
    return sum / 25;
}

float4 ps_model(Surface i) : SV_Target {
    if (flags.x > 0) return float4(to_srgb(color.rgb) * color.a, color.a);

    float3 n = normalize(i.normal);
    float3 v = normalize(eye - i.world_pos);
    float3 r = reflect(-v, n);
    float nv = max(dot(n, v), 1e-3);
    float3 h = normalize(key_dir + v);
    float nl = saturate(dot(n, key_dir)), nh = saturate(dot(n, h)), vh = saturate(dot(v, h));

    // Curved edges on few pixels would sparkle: the change of the normal between pixels adds roughness.
    float3 dn = abs(ddx(n)) + abs(ddy(n));
    float bend = min(max(max(dn.x, dn.y), dn.z), 0.3);
    float roughness = min(max(material.x, 0.04) + bend, 1);
    float3 albedo = color.rgb * (1 - material.y);
    float3 f0 = lerp(0.04, color.rgb, material.y);

    float key = nl > 0 ? key_power * nl * key_shadow(i.world_pos, n) : 0;
    float2 ab = reflectance(roughness, nv);
    float3 lit = albedo * (diffuse_light(n) + key / PI);
    lit += studio.SampleLevel(linear_clamp, r, roughness * LAST_MIP).rgb * (f0 * ab.x + ab.y);
    lit += key * key_specular(f0, roughness, nl, nv, nh, vh);

    if (material.z > 0) {
        float coat_rough = min(max(material.w, 0.04) + bend, 1);
        float fresnel = 0.04 + 0.96 * pow(1 - nv, 5);
        float2 coat = reflectance(coat_rough, nv);
        float3 shine = studio.SampleLevel(linear_clamp, r, coat_rough * LAST_MIP).rgb * (0.04 * coat.x + coat.y)
            + key * key_specular(0.04, coat_rough, nl, nv, nh, vh);
        lit = lit * (1 - material.z * fresnel) + material.z * shine;
    }
    return float4(to_srgb(tone_map(lit)) * color.a, color.a);
}

struct Ground {
    float4 position : SV_Position;
    float2 at : TEXCOORD0;
};

// The soft dark spot under the device. `world` places a square of side one.
Ground vs_ground(uint id : SV_VertexID) {
    Ground o;
    o.at = float2(id & 1, id >> 1) * 2 - 1;
    o.position = mul(view_proj, mul(world, float4(o.at.x * 0.5, 0, o.at.y * 0.5, 1)));
    return o;
}

float4 ps_ground(Ground i) : SV_Target {
    float d = length(i.at);
    float a = d < 0.45 ? lerp(0.62, 0.24, d / 0.45) : lerp(0.24, 0, saturate((d - 0.45) / 0.55));
    return float4(0, 0, 0, a * color.a);
}
