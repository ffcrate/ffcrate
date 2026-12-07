#include <metal_stdlib>
using namespace metal;

// Paired with FFMaterialUniforms in the native Metal bridge.
struct MaterialUniforms {
    float4 primary;
    float4 secondary;
    uint2 size;
    uint stride;
    uint effect;
    float time;
    float strength;
    float2 padding;
};

static float gaussian(float x) {
    return exp(-x * x);
}

static float cell_noise(uint2 pixel) {
    uint hash = (pixel.x * 1664525u) ^ (pixel.y * 1013904223u);
    hash = (hash ^ (hash >> 16)) * 2246822519u;
    return float(hash & 255u) / 255.0 - 0.5;
}

static float4 base_color(float2 uv, constant MaterialUniforms &m) {
    float slope = smoothstep(0.0, 1.0, dot(uv, float2(0.38, 0.62)));
    return mix(m.primary, m.secondary, slope);
}

static float4 light_over(float4 base, float3 light, float alpha) {
    float a = alpha + (1.0 - alpha) * base.a;
    float3 rgb = (light * alpha + base.rgb * base.a * (1.0 - alpha)) / max(a, 0.0001);
    return float4(rgb, a);
}

static float4 sheen(float2 uv, constant MaterialUniforms &m) {
    float4 base = base_color(uv, m);
    float center = 0.58 + 0.45 * sin(m.time * 1.65);
    float diagonal = (uv.x + uv.y * 0.43 - center);
    float broad = gaussian(diagonal * 4.0) * 0.15;
    float stripe = gaussian(diagonal * 15.0) * 0.19;
    float edge = gaussian(uv.y * 12.0) * 0.15;
    return light_over(base, float3(1.0, 0.99, 0.98), saturate((broad + stripe + edge) * m.strength));
}

static float4 glass(float2 uv, constant MaterialUniforms &m) {
    float4 base = base_color(uv, m);
    float2 p = (uv - float2(0.28 + 0.13 * sin(m.time * 0.8), -0.24)) * float2(1.36, 0.93);
    float wash = exp(-dot(p, p) * 1.65) * 0.17;
    float edge = gaussian(uv.y * 8.0) * 0.09;
    // The soft tint is translucent, so app content remains visible behind it.
    return light_over(base, float3(0.94, 0.97, 1.0), saturate((wash + edge) * m.strength));
}

static float4 orbits(float2 uv, constant MaterialUniforms &m) {
    float4 base = base_color(uv, m);
    float2 center = float2(0.62, 0.61);
    float aspect = clamp(float(m.size.x) / float(m.size.y), 0.4, 3.8);
    float2 p = (uv - center) * float2(aspect, 1.0);
    float dark = 1.0 - smoothstep(0.28, 0.68, dot(base.rgb, float3(0.21, 0.72, 0.07)));
    float3 lilac = mix(float3(0.70, 0.52, 0.89), float3(0.81, 0.65, 1.0), dark);
    float3 aqua = mix(float3(0.28, 0.57, 0.77), float3(0.40, 0.89, 1.0), dark);
    float3 rose = mix(float3(0.84, 0.48, 0.72), float3(1.0, 0.56, 0.86), dark);
    float3 color = mix(base.rgb, lilac, saturate(exp(-dot(p, p) * 2.3) * (0.16 + 0.15 * dark) * m.strength));

    constexpr float3 axisScale = float3(0.28, 0.43, 0.58);
    constexpr float3 axisTiltX = float3(0.946, 0.984, 0.961);
    constexpr float3 axisTiltY = float3(-0.324, 0.179, -0.276);
    constexpr float3 phase = float3(0.25, 2.15, 4.34);
    constexpr float3 velocity = float3(0.71, -0.49, 0.31);
    float3 tones[3] = {lilac, aqua, rose};
    float pixel = 1.0 / float(m.size.y);

    for (uint index = 0; index < 3; ++index) {
        float2 diagonal = float2(axisTiltX[index], axisTiltY[index]);
        float2 q = float2(dot(p, diagonal), dot(p, float2(-diagonal.y, diagonal.x)));
        float2 axes = axisScale[index] * float2(1.18 + aspect * 0.38, 0.50);
        float distance = abs(length(q / axes) - 1.0) * axes.y;
        float line = gaussian(distance / max(pixel, 0.0015)) * (0.32 + 0.26 * dark);
        float halo = gaussian(distance * 102.0) * (0.06 + 0.08 * dark);
        color = mix(color, tones[index], saturate((line + halo) * m.strength));

        float theta = phase[index] + m.time * velocity[index];
        float2 body = float2(cos(theta), sin(theta)) * axes;
        float size = 0.010 + 0.0025 * float(index);
        float radius = length(q - body);
        float globe = 1.0 - smoothstep(size - pixel, size + pixel, radius);
        float glow = gaussian(radius / (size * 2.7)) * (0.34 + 0.18 * dark);
        color = mix(color, tones[index], saturate((globe * 0.92 + glow) * m.strength));
        float lit = gaussian(length(q - body + float2(size * 0.28, size * 0.3)) / (size * 0.62));
        color = mix(color, float3(1.0, 0.96, 1.0), lit * globe * saturate(m.strength * 0.72));
    }

    return float4(color, base.a);
}

static float4 aurora(float2 uv, constant MaterialUniforms &m) {
    float4 base = base_color(uv, m);
    float dark = 1.0 - smoothstep(0.30, 0.70, dot(base.rgb, float3(0.21, 0.72, 0.07)));
    float3 green = mix(float3(0.26, 0.72, 0.63), float3(0.35, 0.98, 0.75), dark);
    float3 blue = mix(float3(0.27, 0.57, 0.82), float3(0.42, 0.83, 1.0), dark);
    float3 mauve = mix(float3(0.70, 0.52, 0.86), float3(0.79, 0.55, 0.99), dark);
    float3 tones[3] = {green, blue, mauve};
    float3 color = base.rgb;
    float t = m.time * 0.36;
    float sweep = sin(uv.x * 4.0 + t) * 0.075;
    float sway = cos(uv.x * 12.0 - t * 0.77) * 0.040;
    float taper = 0.58 + 0.42 * sin(saturate((uv.x + 0.1) * 0.88) * M_PI_F);

    for (uint index = 0; index < 3; ++index) {
        float i = float(index);
        float ribbon = 0.57 + 0.086 * i + sweep + sway
            + sin(uv.x * 7.0 + t * 1.2 + i * 0.86) * (0.03 + i * 0.012);
        float distance = (uv.y - ribbon) / taper;
        float halo = gaussian(distance / 0.076) * (0.17 + 0.10 * dark);
        float edge = gaussian(distance / 0.022) * (0.17 + 0.15 * dark);
        float light = (halo + edge) * (0.73 + 0.27 * cos(uv.x * 13.0 + i + t));
        color = mix(color, tones[index], saturate(light * m.strength));
    }

    return float4(color, base.a);
}

static float4 foil(float2 uv, uint2 pixel, constant MaterialUniforms &m) {
    float diagonal = uv.x + uv.y * 0.51 - 0.75;
    float broad = gaussian(diagonal * 3.25);
    float stripe = gaussian((diagonal + 0.055) * 13.5);
    float3 silver = mix(m.primary.rgb, m.secondary.rgb, saturate(broad * 0.76 + stripe * 0.26));
    float3 tint = mix(float3(0.74, 0.92, 1.0), float3(1.0, 0.81, 0.95), uv.y);
    silver = mix(silver, tint, stripe * 0.13 * m.strength);
    float grain = cell_noise(pixel) * 0.074 + cell_noise(uint2(pixel.x / 8u, pixel.y)) * 0.031;
    return float4(saturate(silver + grain * m.strength), m.primary.a);
}

static float4 glow(float2 uv, constant MaterialUniforms &m) {
    float2 centered = uv * 2.0 - 1.0;
    float radius = length(centered);
    float falloff = gaussian(radius * 2.25) * (1.0 - smoothstep(0.49, 1.0, radius));
    return float4(m.primary.rgb, saturate(m.primary.a * falloff * m.strength));
}

static float4 dust(float2 uv, constant MaterialUniforms &m) {
    float light = 0.0;
    float halo = 0.0;
    for (uint index = 0; index < 11; ++index) {
        float seed = float(index);
        float angle = seed * 2.39996 + 0.33;
        float age = fract(m.time * (1.05 + 0.07 * float(index % 3)) + seed * 0.231);
        float2 position = 0.5 + float2(cos(angle), sin(angle)) * (0.10 + age * 0.31);
        position.y += age * age * 0.075;
        float2 distance = (uv - position) * float2(1.25, 0.9);
        float size = 0.010 + 0.005 * float(index % 3);
        float energy = smoothstep(0.0, 0.10, age) * (1.0 - smoothstep(0.27, 0.88, age));
        light += gaussian(length(distance) / size) * energy;
        halo += gaussian(length(distance) / (size * 2.45)) * energy * 0.23;
    }
    float3 rgb = mix(m.primary.rgb, m.secondary.rgb, saturate(light));
    return float4(rgb, saturate((light + halo) * m.strength));
}

kernel void ff_material(device uchar4 *pixels [[buffer(0)]],
                        constant MaterialUniforms &m [[buffer(1)]],
                        uint2 pixel [[thread_position_in_grid]]) {
    if (any(pixel >= m.size)) return;
    float2 uv = (float2(pixel) + 0.5) / float2(m.size);
    float4 color;
    switch (m.effect) {
    case 0: color = sheen(uv, m); break;
    case 1: color = glass(uv, m); break;
    case 2: color = orbits(uv, m); break;
    case 3: color = aurora(uv, m); break;
    case 4: color = foil(uv, pixel, m); break;
    case 5: color = glow(uv, m); break;
    case 6: color = dust(uv, m); break;
    default: color = base_color(uv, m); break;
    }

    // CoreGraphics consumes premultiplied BGRA. A sub-byte dither limits
    // banding in the large, nearly flat regions of wallpapers and glass.
    float noise = cell_noise(pixel) * (m.effect == 1 ? 2.0 : 1.0) / 255.0;
    color.rgb = saturate(color.rgb + noise) * color.a;
    pixels[pixel.y * m.stride + pixel.x] = uchar4(round(saturate(color.bgra) * 255.0));
}
