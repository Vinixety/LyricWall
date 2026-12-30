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
    float4 qTex;      // width, height of the texture (or shape), kind of fill, extra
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
    if (qTex.z > 1.5 && qTex.z < 2.5)
    {
        float r = length(i.q - 0.5) * 2.0;
        return saturate((1.0 - r) / max(w.x, w.y) * 0.5 + 0.5);
    }
    if (qTex.z > 4.5 && qTex.z < 5.5)
    {
        // Highlighter: a stripe with uneven edges that belongs to the page, so it
        // stays put while it gets longer.
        float2 p = i.q * qTex.xy / qTex.y;            // in stripe heights
        float k = qTex.w * 6.283;
        float up = sin(p.x * 1.9 + k) * 0.5 + sin(p.x * 4.7 + k * 2.3) * 0.3 + sin(p.x * 11.0 + k * 3.1) * 0.12;
        float low = sin(p.x * 2.3 + k * 1.7) * 0.5 + sin(p.x * 5.3 + k * 0.6) * 0.3 + sin(p.x * 9.0 + k * 2.2) * 0.12;
        float end = 0.05 * sin(p.y * 9.0 + k) + 0.03 * sin(p.y * 21.0 + k);
        float2 lo = float2(0.02 + end, 0.09 + 0.05 * up), hi = float2(qTex.x / qTex.y - 0.02 + end, 0.91 + 0.05 * low);
        float2 c = (lo + hi) * 0.5, h = max((hi - lo) * 0.5, 0.01);
        float round = min(0.24, min(h.x, h.y));
        float2 d = abs(p - c) - h + round;
        float dist = length(max(d, 0.0)) + min(max(d.x, d.y), 0.0) - round;
        float blur = length(i.blur * qTex.xy) / qTex.y;
        return saturate(0.5 - dist / (fwidth(p.y) + fwidth(p.x) * 0.5 + blur * 0.5 + 1e-5));
    }
    if (qTex.z > 3.5 && qTex.z < 4.5)
    {
        // Glowing line: a crisp core that fades into its glow.
        float d = abs(i.q.y - 0.5) * 2.0, core = qTex.w, px = fwidth(i.q.y) * 2.0 + 1e-5;
        float glow = saturate((1.0 - d) / max(1.0 - core, 0.001));
        return saturate(max(saturate((core - d) / px + 0.5), glow * glow * glow * 0.42));
    }
    if (qTex.z > 2.5)
    {
        // Round ends, or round corners. One of the lower corners can be sharp: 2 and more =
        // the right one, 4 and more = the left one.
        float2 h = qTex.xy * 0.5, from = (i.q - 0.5) * qTex.xy;
        float sharpened = floor(qTex.w * 0.5);
        float round = min(h.x, h.y) * (qTex.z > 3.5 ? qTex.w - 2.0 * sharpened : 1.0);
        if (sharpened > 0.5 && from.y > 0.0 && (from.x > 0.0) == (sharpened < 1.5)) round *= 0.22;
        float2 d = abs(from) - h + round;
        float dist = length(max(d, 0.0)) + min(max(d.x, d.y), 0.0) - round;
        float2 px = fwidth(i.q) * qTex.xy;
        float wide = max(px.x, px.y) + length(i.blur * qTex.xy) * 0.4 + (qMisc.y > 0.05 ? exp2(qMisc.y) : 0.0);
        return saturate(0.5 - dist / wide);
    }
    float2 d = min(i.q, 1.0 - i.q) / w + 0.5;
    return saturate(d.x) * saturate(d.y);
}

float2 chance(float3 c)
{
    return frac(sin(float2(dot(c, float3(12.9898, 78.233, 37.719)), dot(c, float3(39.346, 11.135, 83.155)))) * 43758.5453);
}

// Text in splinters: slanted cuts divide it into triangles. Some are filled, the others
// only show the letters' edges, and all of them can be pushed away from their places.
float4 shards(TextV i)
{
    float2 size = (qUv.zw - qUv.xy) * qTex.xy;       // in texels
    float2 page = size / size.y;                     // in text heights
    float seed = floor(qTex.w), full = frac(qTex.w), apart = qMisc.y, gap = qColB.a;
    float2 gx = ddx(i.q), gy = ddy(i.q);
    float texels = max(length(float2(gx.x, gy.x) * size.x), length(float2(gx.y, gy.y) * size.y));
    float travel = length(i.blur * size);
    // Fast ones need more samples for a blur without steps.
    int count = travel > 5.0 ? 24 : 8;
    const float2 spot[8] = { float2(0.06, -0.19), float2(-0.06, 0.19), float2(0.31, 0.06), float2(-0.19, -0.31), float2(-0.31, 0.31), float2(-0.44, -0.06), float2(0.19, 0.44), float2(0.44, -0.44) };
    float lod = max(0.0, max(log2(max(texels, 1e-3)) - 0.6, log2(max(travel / count, 1.0)) + (travel > 5.0 ? 0.5 : 0.0)));
    float2 pen = max(size.y * 0.0058, 1.25 * texels) / size;
    float solid = 0.0, edge = 0.0;
    [loop] for (int k = 0; k < count; k++)
    {
        float2 q = i.q + gx * spot[k % 8].x + gy * spot[k % 8].y + i.blur * ((k + 0.5) / count - 0.5);
        float2 p = q * page;
        float2 g = float2(dot(p, float2(3.4, 1.9)), dot(p, float2(-1.1, 3.1))) + seed * float2(0.37, 0.73);
        float2 r = chance(float3(floor(g), step(1.0, frac(g.x) + frac(g.y)) + seed * 0.31));
        float hollow = saturate(1.0 - abs(q.x - gap) * page.x / clamp(page.x * 0.42, 0.45, 1.15));
        q -= (r.yx - 0.5) * 2.0 * (apart + 0.035 * hollow * hollow) * float2(1.0, 0.7) / page;
        float c = coverage(q, lod);
        if (r.x * 0.55 + 0.45 * hollow < full) solid += c;
        else if (c > 0.004)
        {
            // What a smaller letter would leave over.
            float inner = c;
            [unroll] for (int n = 0; n < 6; n++)
            {
                float s, o;
                sincos(n * 1.0471976 + 0.3, s, o);
                inner = min(inner, coverage(q + float2(o, s) * pen, lod));
            }
            edge += c - inner;
        }
    }
    float a = (solid + edge) / count;
    float3 col = (qColA.rgb * solid + qColB.rgb * edge) / max(solid + edge, 1e-4);
    return float4(col, a);
}

// A record: grooves, a thin bright rim, and light that lies on it in a beam.
float4 record(TextV i)
{
    float2 d = (i.q - 0.5) * 2.0;
    float r = length(d), px = fwidth(r) + 1e-5, turn = atan2(d.x, -d.y);
    float disc = saturate((1.0 - r) / px + 0.5);
    float groove = 0.5 + 0.5 * sin(r * 520.0);
    groove = lerp(0.5, groove, saturate(1.2 - px * 260.0));
    // Between two songs there is a smoother ring.
    groove = lerp(groove, 0.5, saturate(1.0 - abs(frac(r * 5.3) - 0.5) / 0.03) * 0.9);
    float x = (turn - 0.44) / 0.21, y = (turn + 1.02) / 0.27;
    float beam = exp(-x * x) + 0.30 * exp(-y * y);
    beam *= smoothstep(0.27, 0.36, r) * (1.0 - 0.90 * smoothstep(0.36, 1.0, r)) * (0.80 + 0.40 * groove);
    float hem = exp(-pow((1.0 - r) / max(px * 1.1, 0.0016) - 1.2, 2.0)) * (0.30 + 0.70 * exp(-pow((turn - 0.1) / 1.0, 2.0)));
    float light = saturate(beam * 0.46 * qTex.w + 0.05 * groove * qTex.w + hem * 0.85) * qColA.a;
    float body = qColB.a * (1.0 - light);
    float a = light + body;
    return float4((qColA.rgb * light + qColB.rgb * body) / max(a, 1e-4), a * disc);
}

float4 ps_text(TextV i) : SV_Target
{
    [branch] if (qTex.z > 5.5)
    {
        float4 c;
        if (qTex.z < 6.5) c = shards(i);
        else if (qTex.z > 8.5) c = record(i);
        else
        {
            c = lerp(qColA, qColB, saturate(i.q.y));
            if (qTex.z > 7.5) c.rgb = tex0.SampleGrad(sharp, saturate(i.q), ddx(i.q), ddy(i.q)).rgb;
            c.a *= shape(i);
        }
        c.a *= qMisc.x;
        return float4(c.rgb * c.a, c.a);
    }
    // Torn paper: a zigzag that pushes the letters sideways.
    if (qTex.z < 0.5 && qTex.w > 0.0)
    {
        float y = i.q.y * 7.0 + floor(qTex.w) * 0.37;
        i.q.x += (abs(frac(y) - 0.5) - 0.25) * frac(qTex.w);
    }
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
    float4 col = lerp(qColA, qColB, saturate(i.q.x));
    a *= qMisc.x * col.a;
    return float4(col.rgb * a, a);
}

// ---- backgrounds --------------------------------------------------------------
cbuffer Back : register(b1)
{
    float4 bMisc;     // time, aspect ratio, 1 = top to bottom fade, 1 = light page
    float4 bFlow[5];  // dark, main, bright, two other cover colours
    float4 bMore;     // glowing edges, darker towards the edges, line of light, how strong the music is
    float4 bRim[2];   // colours of the line of light
    float4 bDeep;     // the middle if only the edges glow, and how strongly they do
    float4 bTop;      // how bright the top of the fade is, how much darker the corners are, even line of light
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
    float3 f = lerp(bFlow[0].rgb * bTop.x, bFlow[1].rgb, smoothstep(0.05, 0.75, y));
    f = lerp(f, bFlow[3].rgb, smoothstep(0.55, 1.15, y) * 0.8);
    c = lerp(c, f, bMisc.z);
    if (bMore.x > 0.0)
    {
        // Almost black in the middle; the colours glow in from the edges.
        float2 e = min(i.uv, 1.0 - i.uv) * float2(wide, 1.0);
        float turn = atan2(p.y, p.x);
        float swell = 0.62 + 0.38 * sin(turn * 2.0 + t * 1.1) * sin(turn * 3.0 - t * 0.8 + 1.0);
        float2 g = saturate(1.0 - e / (0.16 + 0.22 * swell));
        g *= g;
        float edge = 1.0 - (1.0 - g.x) * (1.0 - g.y);
        c = lerp(c, lerp(bDeep.rgb, c * bDeep.w, edge * swell), bMore.x);
    }
    return float4(c, 1);
}

// The frozen picture, while the wallpaper starts to move again.
float4 ps_still(BackV i) : SV_Target
{
    return float4(tex0.SampleLevel(samp, i.uv, 0).rgb, 1.0);
}

float4 ps_up(BackV i) : SV_Target
{
    float3 c = tex0.SampleLevel(samp, i.uv, 0).rgb;
    float2 d = i.uv - 0.5;
    c *= 1.0 - bTop.y * dot(d, d);
    c *= 1.0 - bMore.y * 0.62 * smoothstep(0.24, 0.86, length(d * float2(0.95, 1.10) + float2(0.0, 0.07)));
    if (bMore.z > 0.0)
    {
        // A line of light that runs around the screen.
        float2 e = min(i.uv, 1.0 - i.uv) * float2(bMisc.y, 1.0);
        float away = min(e.x, e.y), t = bMisc.x;
        // Or an even line with round corners.
        float2 bend = max(0.045 - e, 0.0);
        away = lerp(away, max(bend.x, bend.y) > 0.0 ? 0.045 - length(bend) : away, bTop.z);
        c *= lerp(1.0, 0.25 + 0.75 * smoothstep(-0.004, 0.008, away), bTop.z * (1.0 - bMisc.w));
        float turn = atan2(d.y, d.x) / 6.28318;
        float gap = smoothstep(0.02, 0.16, abs(frac(turn - t * 0.085) - 0.5)) * (0.72 + 0.28 * sin(turn * 18.85 + t * 0.9));
        gap = lerp(gap, 0.86 + 0.14 * sin(turn * 12.566 + t * 0.7), bTop.z);
        float thick = 0.0022 + 0.0042 * (0.5 + 0.5 * sin(turn * 31.4 - t * 1.3)) * gap * (1.0 - 0.75 * bTop.z) + 0.003 * bMore.w;
        float x = (away - 0.0085) / thick;
        float beam = exp(-x * x) + 0.30 * exp(-max(away - 0.006, 0.0) / (0.016 + 0.02 * gap)) * lerp(1.0, smoothstep(-0.002, 0.008, away), bTop.z) + 0.10 * exp(-max(away, 0.0) / 0.075);
        float3 hue = lerp(bRim[0].rgb, bRim[1].rgb, 0.5 + 0.5 * sin(turn * 12.566 + t * 0.5));
        float k = beam * gap * bMore.z * (0.85 + 0.4 * bMore.w);
        // On a light background it is a line of colour instead of light.
        c = lerp(c + hue * hue * k, lerp(c, hue, saturate(k * 0.9)), bMisc.w);
    }
    c += noise(i.pos.xy + frac(bMisc.x * 7.13) * 64.0) * 0.014;   // hides banding
    return float4(c, 1);
}

// ---- study mode ---------------------------------------------------------------
cbuffer Room : register(b2)
{
    float4 rCrop;        // which part of the picture is on this screen: size, start
    float4 rBare;        // where the smaller pictures were cut out: start, size
    float4 rShadow;
    float4 rArm;
    float4 rDisc[3];     // from the picture to the record, the arm and its shadow
    float4 rSwing[3];
    float4 rFall[3];
    float4 rSpin;        // angle, how far it turned during this frame, label size, cover on the label
    float4 rMore;        // how much of the stand is taken, number of covers, time, music
    float4 rCard[24];    // from the picture to each cover
    float4 rLook[8];     // place in the stack of pictures, alpha, shadow, lit by the room
    float4 rWide[8];     // how wide the shadow is
};
Texture2D room0 : register(t1);    // the room
Texture2D room1 : register(t2);    // the stand without a cover
Texture2D room2 : register(t3);    // how light falls on white covers
Texture2D room3 : register(t4);    // shadow of the arm
Texture2D room4 : register(t5);    // the arm
Texture2DArray covers : register(t6);

float2 through(float4 m0, float4 m1, float4 m2, float2 p)
{
    float3 q = float3(p, 1);
    float3 r = float3(dot(m0.xyz, q), dot(m1.xyz, q), dot(m2.xyz, q));
    return r.xy / r.z;
}

// A colour of the cover under the light of the room.
float3 lit(float3 cover, float3 light)
{
    cover = lerp(dot(cover, float3(0.3, 0.6, 0.1)), cover, 0.94);
    return cover * light * 1.06 + 0.012;
}

// Lays the covers over the picture: first those on the desk, later the one in the air.
float3 cards(float3 c, float2 p, float3 light, float front)
{
    for (int n = 0; n < 8; n++)
    {
        float4 look = rLook[n];
        float2 q = through(rCard[n * 3], rCard[n * 3 + 1], rCard[n * 3 + 2], p);
        float2 w = float2(length(float2(ddx_coarse(q.x), ddy_coarse(q.x))), length(float2(ddx_coarse(q.y), ddy_coarse(q.y)))) + 1e-5;
        if (n >= (int)rMore.y || abs(rWide[n].y - front) > 0.5) continue;
        float2 away = max(max(-q, q - 1.0), 0.0);
        c *= 1.0 - look.y * look.z * (1.0 - smoothstep(0.0, rWide[n].x, length(away)));
        float2 e = min(q, 1.0 - q) / w + 0.5;
        float a = saturate(e.x) * saturate(e.y) * look.y;
        if (a > 0.0)
        {
            float3 pic = covers.SampleLevel(samp, float3(q, look.x), log2(max(max(w.x, w.y) * 640.0, 1.0))).rgb;
            // The cardboard catches a little light along its edge.
            float2 rim = min(q, 1.0 - q);
            float edge = 1.0 - smoothstep(0.0, 0.006, min(rim.x, rim.y));
            float3 l = lerp(float3(0.90, 0.80, 0.72), light, look.w);
            c = lerp(c, lit(pic, l) + edge * 0.05 * l, a);
        }
    }
    return c;
}

float4 ps_room(BackV i) : SV_Target
{
    float2 uv = i.uv * rCrop.xy + rCrop.zw;
    float2 p = float2(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0);
    float3 c = room0.Sample(samp, uv).rgb;
    // While no cover stands there, the light behind the stand shines freely.
    float2 b = (uv - rBare.xy) / rBare.zw;
    float2 be = saturate(min(b, 1.0 - b) * 14.0);
    c = lerp(c, room1.SampleLevel(samp, b, 0).rgb, (1.0 - rMore.x) * be.x * be.y);
    float3 light = room2.SampleLevel(samp, uv, 0).rgb;

    // The record. Its light stays where it is, but no record is perfectly flat.
    float2 d = (through(rDisc[0], rDisc[1], rDisc[2], p) - 0.5) * 2.0;
    float2 dw = fwidth(d);
    float r = length(d), px = max(dw.x, dw.y) + 1e-5;
    float turn = atan2(d.y, d.x) + rSpin.x;
    float vinyl = saturate((0.985 - r) / px) * saturate((r - rSpin.z) / px);
    c *= 1.0 + vinyl * (0.10 * sin(turn) * sin(r * 9.0) + 0.05 * sin(turn * 2.0 + r * 40.0));
    c += vinyl * 0.05 * pow(saturate(cos(turn * 0.5 + 0.4)), 220.0) * smoothstep(0.42, 0.6, r);
    float label = saturate((rSpin.z - r) / px + 0.5) * rSpin.w;
    [branch] if (label > 0.0)
    {
        float3 sum = 0.0;
        for (int k = 0; k < 6; k++)
        {
            float a = rSpin.x + rSpin.y * (k / 6.0 - 0.42), s, co;
            sincos(a, s, co);
            float2 q = float2(d.x * co - d.y * s, d.x * s + d.y * co) / rSpin.z * 0.70;
            sum += covers.SampleLevel(samp, float3(q * 0.5 + 0.5, rMore.w), log2(max(px / rSpin.z * 0.35 * 640.0, 1.0))).rgb;
        }
        // The picture has a grey label there, with the spindle and its shadow.
        c = lerp(c, lit(sum / 6.0, saturate(c / float3(0.66, 0.60, 0.55))), label);
    }

    c = cards(c, p, light, 0.0);

    // The arm's shadow, then the arm. Both were drawn in one position and are turned.
    float2 f = through(rFall[0], rFall[1], rFall[2], p);
    float2 g = (float2(f.x * 0.5 + 0.5, 0.5 - f.y * 0.5) - rShadow.xy) / rShadow.zw;
    float2 gi = step(0.0, g) * step(g, 1.0);
    c *= lerp(1.0, room3.SampleLevel(samp, g, 0).r, gi.x * gi.y);
    f = through(rSwing[0], rSwing[1], rSwing[2], p);
    g = (float2(f.x * 0.5 + 0.5, 0.5 - f.y * 0.5) - rArm.xy) / rArm.zw;
    gi = step(0.0, g) * step(g, 1.0);
    float4 arm = 0.0;
    const float2 spot[4] = { float2(0.125, 0.375), float2(-0.375, 0.125), float2(0.375, -0.125), float2(-0.125, -0.375) };
    for (int k = 0; k < 4; k++)
        arm += room4.SampleLevel(samp, g + ddx(g) * spot[k].x + ddy(g) * spot[k].y, 0) * 0.25;
    arm *= gi.x * gi.y;
    c = c * (1.0 - arm.a) + arm.rgb;
    c = cards(c, p, light, 1.0);

    c += noise(i.pos.xy + frac(rMore.z * 7.13) * 64.0) * 0.010;
    return float4(c, 1);
}
