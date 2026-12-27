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
    float time;
    float snap;   // the retro style's coarse grid of corners, 0 for none
    float ink;    // 1: the hologram is dark, for a light card
    float unused;
};

cbuffer Draw : register(b1) {
    row_major float4x4 world;
    row_major float4x4 normal_world;
    float4 color;    // linear, and the opacity
    float4 material; // roughness, metalness, clear coat, its roughness
    float4 flags;    // plain colour without light, shows the screen, keys that go down, hard highlight (retro)
    float4 pattern;  // 0 none, 1 weave, 2 grille; repeats across and along; how much it mirrors (retro)
};

TextureCube studio : register(t0);
Texture2D shadow_map : register(t1);
Texture2D screen : register(t2);
SamplerState linear_clamp : register(s0);
SamplerComparisonState shadow_compare : register(s1);

static const float PI = 3.14159265;
static const float LAST_MIP = 5;

struct Surface {
    float4 position : SV_Position;
    float3 world_pos : TEXCOORD0;
    float3 normal : TEXCOORD1;
    float2 uv : TEXCOORD2;
};

float ease_out(float x) {
    return 1 - pow(1 - saturate(x), 4);
}

// Keys rise into their places and then go down in a wave. `uv` says where a key is.
float3 on_key(float3 p, float2 uv) {
    if (flags.z > 0) {
        float k = (time - 0.45) * 3.6 - uv.x - uv.y * 0.12;
        p.y += (1 - ease_out((time - 0.05 - uv.x * 0.06) / 0.4)) * 0.25 - (k > 0 && k < 1 ? 0.075 * sin(k * PI) : 0);
    }
    return p;
}

Surface vs_model(float3 position : POSITION, float3 normal : NORMAL, float2 uv : TEXCOORD) {
    Surface o;
    float4 w = mul(world, float4(on_key(position, uv), 1));
    o.position = mul(view_proj, w);
    if (snap > 0) {
        o.position.xy = floor(o.position.xy / o.position.w * snap + 0.5) / snap * o.position.w;
        // Moved corners tilt what is flat: a screen comes forward, not to sink into its glass.
        if (flags.y > 0) o.position.z -= 0.00015 * o.position.w;
    }
    o.world_pos = w.xyz;
    o.normal = mul((float3x3)normal_world, normal);
    o.uv = uv;
    return o;
}

float4 vs_depth(float3 position : POSITION, float3 normal : NORMAL, float2 uv : TEXCOORD) : SV_Position {
    return mul(light_view_proj, mul(world, float4(on_key(position, uv), 1)));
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

// How high the relief is, 0 to 1. Where its repeats are smaller than the pixels it fades to its mean.
float relief(float2 uv) {
    if (pattern.x == 0) return 1;
    float2 q = uv * pattern.yz * (pattern.x == 1 ? 4 : 1);
    float fine = saturate(max(fwidth(q.x), fwidth(q.y)) * 1.6 - 0.35);
    if (pattern.x == 1) {
        q.y += 0.5 * fmod(abs(floor(q.x)), 2);
        return lerp(saturate(1.15 - 1.5 * length(frac(q) - 0.5)), 0.6, fine);
    }
    float2 a = frac(q) - 0.25, b = frac(q) - 0.75;
    return lerp(smoothstep(0.15, 0.19, min(length(a), length(b))), 0.8, fine);
}

// What needs no light: lamps and screens.
bool unlit(Surface i, out float4 c) {
    c = float4(to_srgb(color.rgb) * color.a, color.a);
    if (flags.y > 0) c = screen.SampleLevel(linear_clamp, i.uv, 0) * color.a;
    return flags.x > 0 || flags.y > 0;
}

// Few colours, an ordered pattern between them, a hard highlight and light for each corner of a coarse model.
float4 ps_retro(Surface i) : SV_Target {
    float4 plain;
    if (unlit(i, plain)) return plain;
    float3 n = normalize(i.normal), v = normalize(eye - i.world_pos), h = normalize(key_dir + v);
    float grain = 0.8 + 0.2 * frac(sin(dot(floor(i.uv * 96), float2(12.9898, 78.233))) * 43758.5453);
    float3 base = color.rgb * grain;
    float key = key_power * saturate(dot(n, key_dir));
    float3 lit = base / PI * (key + 1.7 * lerp(float3(0.254, 0.246, 0.296), 1, n.y * 0.5 + 0.5));
    float3 tint = flags.w > 0 ? float3(0.624, 0.672, 0.791) : float3(0.030, 0.034, 0.045);
    float hard = flags.w > 0 ? 26 : 9;
    float3 f = tint + (1 - tint) * exp2((-5.55473 * saturate(dot(v, h)) - 6.98316) * saturate(dot(v, h)));
    lit += key * f * 0.25 * (hard * 0.5 + 1) / PI * pow(saturate(dot(n, h)), hard);
    lit = lerp(lit, studio.SampleLevel(linear_clamp, reflect(-v, n), 1).rgb, pattern.w);
    static const float order[16] = { 0, 8, 2, 10, 12, 4, 14, 6, 3, 11, 1, 9, 15, 7, 13, 5 };
    uint2 at = uint2(i.position.xy) % 4;
    return float4(floor(to_srgb(lit) * 20 + order[at.x + at.y * 4] / 16) / 20 * color.a, color.a);
}

// Bright edges, scan lines and a band that climbs.
float4 ps_hologram(Surface i) : SV_Target {
    if (flags.x > 0) return float4(to_srgb(color.rgb) * color.a, color.a);
    float f = pow(saturate(1 - abs(dot(normalize(i.normal), normalize(eye - i.world_pos)))), 1.7);
    float lines = 0.72 + 0.28 * sin(i.world_pos.y * 95 - time * 5);
    float band = 1 - smoothstep(0, 0.12, abs(frac(i.world_pos.y * 0.28 - time * 0.22) - 0.5));
    float3 c = lerp(color.rgb, color.rgb * color.rgb * color.rgb * 0.55, ink);
    c = lerp(c, 1, (f * 0.35 + band * 0.3) * (1 - ink));
    float a = saturate((0.05 + f * 0.72 + band * 0.16) * lines * (1 + ink * 0.55)) * color.a;
    return float4(to_srgb(c) * a, a);
}

float4 ps_model(Surface i) : SV_Target {
    float4 plain;
    if (unlit(i, plain)) return plain;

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
    float3 base = color.rgb * lerp(0.4, 1, relief(i.uv));
    float3 albedo = base * (1 - material.y);
    float3 f0 = lerp(0.04, base, material.y);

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
