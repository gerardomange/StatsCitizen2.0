// Blur: triángulo de pantalla completa. Glass: un quad por módulo.
cbuffer B : register(b0) { float2 dir; float lod; float pad; };
Texture2D src : register(t0);
Texture2D blurred : register(t1);
SamplerState smp : register(s0);

struct V { float4 p : SV_Position; float2 uv : TEXCOORD0; };
V vs_full(uint i : SV_VertexID) {
    V o; o.uv = float2((i << 1) & 2, i & 2);
    o.p = float4(o.uv * float2(2, -2) + float2(-1, 1), 0, 1);
    return o;
}
float4 ps_blur(V i) : SV_Target {
    static const float w[7] = { 0.1784, 0.1628, 0.1235, 0.0780, 0.0410, 0.0179, 0.0065 };
    float3 c = src.SampleLevel(smp, i.uv, lod).rgb * w[0];
    float n = w[0];
    [unroll] for (int k = 1; k < 7; k++) {
        c += (src.SampleLevel(smp, i.uv + dir * k, lod).rgb + src.SampleLevel(smp, i.uv - dir * k, lod).rgb) * w[k];
        n += 2 * w[k];
    }
    return float4(c / n, 1);
}

cbuffer G : register(b0) {
    float4 rect;      // x, y, w, h en px del monitor
    float2 target;    // tamaño del monitor
    float2 srcOrg;    // px del monitor -> px de la captura
    float2 srcSize;
    float radius;
    float scale;
    float4 accent;
    float opacity_;   // 1 - transparencia
    float tint;
    float refr;
    float chroma;
    float blurMix;
    float hasBg;
    float alpha;      // aparición del módulo
    float select;
};
struct Q { float4 p : SV_Position; float2 px : TEXCOORD0; };
static const float M = 26;
Q vs_glass(uint i : SV_VertexID) {
    float2 k = float2(i & 1, i >> 1);
    Q o; o.px = rect.xy - M * scale + k * (rect.zw + 2 * M * scale);
    float2 n = o.px / target * 2 - 1;
    o.p = float4(n.x, -n.y, 0, 1);
    return o;
}
float sd(float2 p, float2 b, float r) {
    float2 q = abs(p) - b + r;
    return min(max(q.x, q.y), 0) + length(max(q, 0)) - r;
}
float3 bg(float2 px, float sharp) {
    float2 uv = (px + srcOrg) / srcSize;
    float3 b = blurred.SampleLevel(smp, uv, 0).rgb;
    float3 s = src.SampleLevel(smp, uv, 0.6).rgb;
    return lerp(b, s, sharp);
}
float4 ps_glass(Q i) : SV_Target {
    float opacity = opacity_;
    float2 half_ = rect.zw * 0.5;
    float2 p = i.px - rect.xy - half_;
    float d = sd(p, half_, radius);
    float2 e = float2(0.75, 0);
    float2 n = float2(sd(p + e.xy, half_, radius) - sd(p - e.xy, half_, radius), sd(p + e.yx, half_, radius) - sd(p - e.yx, half_, radius));
    n = n / max(length(n), 1e-4);
    float cov = saturate(0.5 - d);

    // Lente: plana al centro, curva hacia el borde.
    float bezel = min(26 * scale, min(half_.x, half_.y));
    float t = saturate(-d / bezel);
    float k = 1 - t;
    float slope = k * k / sqrt(max(1 - k * k * 0.93, 0.02));
    float2 off = -n * slope * bezel * 0.85 * refr;

    float3 col;
    if (hasBg > 0.5) {
        float sharp = saturate(1 - blurMix) + saturate(k * 0.55) * saturate(blurMix);
        float ca = chroma * 0.16;
        float3 a = bg(i.px + off, sharp);
        col = a;
        if (chroma > 0.001 && k > 0.02) {
            col.r = bg(i.px + off * (1 + ca), sharp).r;
            col.b = bg(i.px + off * (1 - ca), sharp).b;
        }
        // La luz de atrás decide cuánto oscurecer para que el texto blanco se lea.
        float2 cuv = (rect.xy + half_ + srcOrg) / srcSize;
        float3 am = 0;
        [unroll] for (int y = -1; y <= 1; y++) [unroll] for (int x = -1; x <= 1; x++)
            am += src.SampleLevel(smp, cuv + float2(x, y) * half_ * 0.6 / srcSize, 6).rgb;
        float amb = dot(am / 9, float3(0.2126, 0.7152, 0.0722));
        float local = dot(col, float3(0.2126, 0.7152, 0.0722));
        col = lerp(local.xxx, col, 1.18);
        float dark = saturate(tint * (0.32 + 1.32 * max(amb, local * 0.8)));
        col = lerp(col, float3(0.035, 0.038, 0.046), dark);
        col += (1 - amb) * 0.022;
    } else {
        col = float3(0.062, 0.066, 0.078);
        opacity *= 0.55 + 0.4 * tint;
    }
    col += pow(k, 3) * 0.05 * (hasBg > 0.5 ? 1 : 0.6);

    float a = cov * opacity;
    float4 o = float4(col * a, a);

    // Filo de luz: dos brillos opuestos y un toque del color de la nave.
    float rim = saturate(1 - abs(d + 0.9 * scale) / (0.95 * scale));
    float lit = dot(n, normalize(float2(-0.55, -0.84)));
    float spec = 0.16 + 0.75 * pow(saturate(lit), 2.5) + 0.38 * pow(saturate(-lit), 3);
    float3 rc = lerp(float3(1, 1, 1), accent.rgb, accent.a * 0.55);
    // Con el vidrio casi invisible, el filo también se va.
    float ra = rim * spec * (0.12 + 0.88 * saturate(opacity * 1.6)) * cov;
    ra = max(ra, rim * select * 0.9);
    o = o * (1 - ra) + float4(rc * ra, ra);
    float inner = pow(k, 5) * 0.10 * saturate(lit + 0.35) * cov * opacity;
    o.rgb += inner;

    // Sombra suave solo por fuera.
    float sh = 0.30 * exp(-max(d - 1, 0) / (7 * scale)) * (1 - cov) * saturate(-d / (M * scale) + 1) * opacity;
    o += float4(0, 0, 0, sh) * (1 - o.a);

    float noise = frac(52.9829189 * frac(dot(i.p.xy, float2(0.06711056, 0.00583715)))) - 0.5;
    o.rgb = clamp(o.rgb + noise / 255 * o.a, 0, 1);
    o.rgb = min(o.rgb, o.a);
    return o * alpha;
}
