// ---- text -------------------------------------------------------------------
cbuffer Quad : register(b0)
{
    float4 qPos[4];
    float4 qUv;       // u0 v0 u1 v1
    float4 qBlur01;   // motion blur at corners 0 and 1
    float4 qBlur23;
    float4 qColA;
    float4 qColB;
    float4 qMisc;     // alpha, softness, margin x, margin y
    float4 qTex;      // width, height of the texture (or shape), kind of fill
};
Texture2D tex0 : register(t0);
SamplerState samp : register(s0);
SamplerState sharp : register(s1);

struct TextV
{
    float4 pos : SV_Position;
    float2 q : TEXCOORD0;
    float2 blur : TEXCOORD1;
};

TextV vs_text(uint id : SV_VertexID)
{
    TextV o;
    float2 c = float2(id & 1, id >> 1);
    float2 blur[4] = { qBlur01.xy, qBlur01.zw, qBlur23.xy, qBlur23.zw };
    o.pos = qPos[id];
    o.q = c + (c * 2.0 - 1.0) * qMisc.zw;
    o.blur = blur[id];
    return o;
}

float coverage(float2 q, float lod)
{
    float2 inside = step(0.0, q) * step(q, 1.0);
    float2 uv = lerp(qUv.xy, qUv.zw, saturate(q));
    return tex0.SampleLevel(samp, uv, lod).r * inside.x * inside.y;
}

// Rectangles and discs with smooth edges at any size.
float shape(TextV i)
{
    float2 w = fwidth(i.q) + abs(i.blur) * 0.8 + 1e-6;
    if (qMisc.y > 0.05) w += exp2(qMisc.y) / qTex.xy;
    if (qTex.z > 1.5)
    {
        float r = length(i.q - 0.5) * 2.0;
        return saturate((1.0 - r) / max(w.x, w.y) * 0.5 + 0.5);
    }
    float2 d = min(i.q, 1.0 - i.q) / w + 0.5;
    return saturate(d.x) * saturate(d.y);
}

float4 ps_text(TextV i) : SV_Target
{
    float2 size = (qUv.zw - qUv.xy) * qTex.xy;       // rectangle size in texels
    float2 dx = ddx(i.q) * size, dy = ddy(i.q) * size;
    float travel = length(i.blur * size);
    float soft = qMisc.y;
    float2 gx = ddx(i.q) * (qUv.zw - qUv.xy), gy = ddy(i.q) * (qUv.zw - qUv.xy);
    float a = 0.0;
    [branch] if (qTex.z > 0.5)
    {
        a = shape(i);
    }
    else [branch] if (travel < 1.5 && soft < 0.05)
    {
        // Four samples inside the pixel keep slanted and tiny letters crisp yet smooth.
        const float2 spot[4] = { float2(0.125, 0.375), float2(-0.375, 0.125), float2(0.375, -0.125), float2(-0.125, -0.375) };
        for (int k = 0; k < 4; k++)
        {
            float2 q = i.q + ddx(i.q) * spot[k].x + ddy(i.q) * spot[k].y;
            float2 inside = step(0.0, q) * step(q, 1.0);
            a += tex0.SampleGrad(sharp, lerp(qUv.xy, qUv.zw, saturate(q)), gx * 0.6, gy * 0.6).r * inside.x * inside.y;
        }
        a *= 0.25;
    }
    else
    {
        float fit = max(0.0, 0.5 * log2(max(max(dot(dx, dx), dot(dy, dy)), 1e-6)) - 0.4);
        const int N = 24;
        float lod = max(fit, max(soft - 1.6, log2(max(travel / N, 1.0))));
        float radius = soft > 0.05 ? exp2(soft) : 0.0;
        for (int k = 0; k < N; k++)
        {
            float f = (k + 0.5) / N;
            float s, c;
            sincos(k * 2.399963, s, c);
            float2 disc = float2(c, s) * sqrt(f) * radius / size;
            a += coverage(i.q + i.blur * (f - 0.5) + disc, lod);
        }
        a /= N;
    }
    float3 col = lerp(qColA.rgb, qColB.rgb, saturate(i.q.x));
    a *= qMisc.x;
    return float4(col * a, a);
}

// ---- backgrounds --------------------------------------------------------------
cbuffer Back : register(b1)
{
    float4 bMisc;     // time, aspect ratio, 1 = top to bottom fade, 1 = light page
    float4 bFlow[5];  // dark, main, bright, two other cover colours
};

struct BackV
{
    float4 pos : SV_Position;
    float2 uv : TEXCOORD0;
};

BackV vs_back(uint id : SV_VertexID)
{
    BackV o;
    o.uv = float2((id << 1) & 2, id & 2);
    o.pos = float4(o.uv * float2(2, -2) + float2(-1, 1), 0, 1);
    return o;
}

float noise(float2 p)
{
    return frac(52.9829189 * frac(dot(floor(p), float2(0.06711056, 0.00583715)))) - 0.5;
}

// Soft pools of the cover's colours drifting through each other. Drawn small (it
// has no fine detail) and scaled up, so it costs almost nothing.
float pool(float2 p, float2 at, float size)
{
    float2 d = (p - at) / size;
    return exp(-dot(d, d));
}

float4 ps_flow(BackV i) : SV_Target
{
    float t = bMisc.x * 0.30;
    float wide = clamp(bMisc.y, 0.6, 2.4);
    float2 p = (i.uv - 0.5) * float2(wide, 1.0);
    // Bend space a little so the pools stretch into folds instead of plain blobs.
    p += 0.13 * float2(sin(2.6 * p.y + t * 0.9), cos(2.2 * p.x - t * 0.8));
    p += 0.07 * float2(sin(4.1 * p.y - t * 0.7 + 1.7), cos(3.7 * p.x + t * 1.0 + 0.6));
    float2 r = float2(wide * 0.46, 0.42);
    float a0 = pool(p, r * float2(cos(t * 0.53), sin(t * 0.61)), 0.62);
    float a1 = pool(p, r * float2(cos(t * 0.47 + 2.3), sin(t * 0.39 + 1.9)), 0.52);
    float a2 = pool(p, r * float2(cos(t * 0.41 + 4.4), sin(t * 0.55 + 3.8)), 0.48);
    float a3 = pool(p, r * float2(sin(t * 0.33 + 0.8), cos(t * 0.45 + 2.6)) * 0.8, 0.34);
    float3 c = lerp(bFlow[0].rgb, bFlow[1].rgb, saturate(a0 * 1.25));
    c = lerp(c, bFlow[3].rgb, saturate(a1 * 1.05));
    c = lerp(c, bFlow[4].rgb, saturate(a2 * 0.95));
    c = lerp(c, bFlow[2].rgb, saturate(a3 * 0.85));
    // The fade: dark above, glowing below, with a slow swell.
    float y = saturate(i.uv.y + 0.10 * sin(2.2 * p.x + t * 1.3) + 0.05 * sin(t * 1.9));
    float3 f = lerp(bFlow[0].rgb * 0.72, bFlow[1].rgb, smoothstep(0.05, 0.75, y));
    f = lerp(f, bFlow[3].rgb, smoothstep(0.55, 1.15, y) * 0.8);
    return float4(lerp(c, f, bMisc.z), 1);
}

float4 ps_up(BackV i) : SV_Target
{
    float3 c = tex0.SampleLevel(samp, i.uv, 0).rgb;
    float2 d = i.uv - 0.5;
    c *= 1.0 - lerp(0.22, 0.05, bMisc.w) * dot(d, d);
    c += noise(i.pos.xy + frac(bMisc.x * 7.13) * 64.0) * 0.014;   // hides banding
    return float4(c, 1);
}
