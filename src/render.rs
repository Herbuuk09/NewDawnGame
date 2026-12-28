//! 3B sahne cizim yardimcilari.
use macroquad::miniquad;
use macroquad::prelude::*;

mod atlas;
mod flame;
mod mesh;
mod postfx;
mod postfx_shaders;
mod shadow;
mod target;
mod voxels;
mod water;
pub use atlas::*;
pub use flame::*;
pub use mesh::*;
pub use postfx::*;
pub use shadow::*;
pub use target::*;
pub use voxels::*;
pub use water::*;

/// Su yuzunun dalgasi: vertex ve fragment shader'da. Ayni formul: world/water.rs `wave`
const WAVE_GLSL: &str = r#"
// xy: cizim kokunun 256'ya gore kalani, z: zaman (sn), w: su dokulari hazir
uniform highp vec4 Wave;
// xz: yuzeyin egimi, y: yuksekligi
highp vec3 wave(highp vec2 p) {
    highp vec2 k = mod(p + Wave.xy, 256.0) * (6.28318531 / 256.0);
    highp vec3 a = vec3(21.0 * k.x + 12.0 * k.y + 1.2 * Wave.z, 31.0 * k.y - 17.0 * k.x + 1.7 * Wave.z, 47.0 * k.x + 9.0 * k.y - 2.3 * Wave.z);
    highp vec3 h = vec3(0.045, 0.030, 0.018) * sin(a);
    highp vec3 d = vec3(0.045, 0.030, 0.018) * cos(a) * (6.28318531 / 256.0);
    return vec3(dot(d, vec3(21.0, -17.0, 47.0)), h.x + h.y + h.z, dot(d, vec3(12.0, 31.0, 9.0)));
}
"#;

/// Dal ve yapraklarin 1/16 blokluk konumu ve UV'si (bkz. ChunkVertex)
const FINE_GLSL: &str = r#"
// `top`: c0'in ust 5 biti, `l`: light.w
vec3 fine_pos(float top, float l) {
    float y = floor(l * 0.125);
    float z = floor(l * 0.015625);
    return vec3(l - y * 8.0, y - z * 8.0, z + 4.0 * step(8.0, mod(top, 16.0))) * 0.0625;
}
float uv_unit(float top) { return top >= 16.0 ? 0.0625 : 1.0; }
"#;

const CHUNK_VERTEX: &str = r#"#version 100
// [World-RAM] 8 bayt, dort 16 bit alan (bkz. render/mesh.rs ChunkVertex):
// x | golge << 11 | su << 13 | ince z << 14 | ince uv << 15, y | sutun << 11, z | satir << 11, (u+128) | (v+128) << 8
attribute vec4 position;
// Isik: x gokyuzu 0..60, y blok (mesale) 0..60, z isik geciren malzeme, w ince konum (mesh.rs)
attribute vec4 light;

varying mediump vec2 uv;
varying mediump vec2 cell;
varying highp vec3 wpos;
// x: yuz golgesi, y: gokyuzu isigi 0..1, z: blok isigi 0..1, w: malzeme
varying mediump vec4 lit;

uniform mat4 Projection;
// [World-RAM] mesh kokeni (GpuMesh::origin)
uniform vec4 Origin;
// x: doku kenar payi, y: atlas hucre boyu (1 / izgara)
uniform mediump vec4 Inset;
uniform highp vec4 Eye;
//WAVES
//FINE

void main() {
    // [World-RAM] alanlari ayir (2'nin kuvvetleriyle: tam sayi, kayipsiz)
    vec4 hi = floor(position * (1.0 / 2048.0));
    vec3 p = position.xyz - hi.xyz * 2048.0;
    float kind = mod(hi.x, 8.0);
    float water = step(4.0, kind);
    float si = kind - 4.0 * water;
    // Konum bit bit eskisiyle ayni (yarim blok birimi); su yuzeyi y + 0.5 - 0.1 = y + 0.4
    vec3 world = Origin.xyz + p * 0.5 + fine_pos(hi.x, light.w);
    world.y -= 0.1 * water;
    // Dalga: uzakta duzlesir (uzak arazinin suyu buyuk dortgenlerdir)
    if (water > 0.5 && Wave.w > 0.5) world.y += wave(world.xz).y * (1.0 - smoothstep(40.0, 64.0, distance(world.xz, Eye.xz)));
    gl_Position = Projection * vec4(world, 1);
    // Golge tablosu: render/mesh.rs SHADES ile ayni sira
    float shade = si < 0.5 ? 255.0 : (si < 1.5 ? 128.0 : (si < 2.5 ? 204.0 : 166.0));
    lit = vec4(shade / 255.0, light.xy / 60.0, light.z);
    wpos = world;
    float v8 = floor(position.w * (1.0 / 256.0));
    uv = (vec2(position.w - v8 * 256.0, v8) - 128.0) * uv_unit(hi.x);
    cell = hi.yz * Inset.y;
}"#;

const CHUNK_FRAGMENT: &str = r#"#version 100
precision highp float;
varying mediump vec2 uv;
varying mediump vec2 cell;
varying highp vec3 wpos;
varying mediump vec4 lit;

uniform sampler2D Texture;
uniform mediump vec4 Inset;
// x: gun isigi 0..1, y: en karanlik, z: egri, w: saydamlik kesmesi
uniform mediump vec4 Light;
// rgb: mesale rengi, a: mesale gucu
uniform mediump vec4 LightColor;
// Elde tasinan mesaleler (sutun basina bir): konum, w: isik (0 = yok)
uniform highp mat4 Held;
uniform sampler2D ShadowMap;
uniform highp mat4 ShadowMat;
// 1 / harita boyu, yaricap (blok), ornek sayisi, yari derinlik (blok)
uniform highp vec4 Shadow;
// Yakin (keskin) harita: uzak haritadaki yer * x + yz; w: yaricap (blok)
uniform highp vec4 Near;
// Isiga dogru yon; w: golge gucu
uniform highp vec4 Sun;
// Isigin rengi; w: isik gecirgenligi (subsurface scattering, kar) gucu
uniform highp vec4 SunColor;
// w: bulutlarin yuksekligi
uniform highp vec4 Eye;
// Bulut haritasi (hucre basina bir piksel); xy: baslangici, z: 1 / hucre eni, w: golgenin gucu
uniform sampler2D Clouds;
uniform highp vec4 Cloud;
// Sudaki yansima (isin izleme): gokyuzunun rengi ufukta (Gunes'in tarafi ve
// karsisi) ve tepede. SkySun.w: acik, SkyFar.w: bulutun parlakligi
uniform mediump vec4 SkySun;
uniform mediump vec4 SkyFar;
uniform highp vec3 SkyTop;
//VOXELS
//WAVES
// Akinti (rg: hiz, b: kopuk, a: su) ve halkalar (rg: egim; blok basina 4)
uniform sampler2D Flow;
uniform sampler2D Ripple;

// Hucrenin isigi: rgb = renk * parlaklik, a = isigin gokyuzunden gelen payi.
// Ayni formul: SceneLight::tint. `n` = yuzun yonu (bilinmiyorsa 0)
vec4 cell_light(vec3 n) {
    float sky = lit.y * Light.x;
    float blk = lit.z;
    for (int i = 0; i < 4; i++) {
        vec4 h = Held[i];
        if (h.w <= 0.0) continue;
        vec3 to = h.xyz - wpos;
        float d = length(to);
        // Mesaleye sirtini donen yuz aydinlanmaz
        float side = dot(n, n) > 0.0 ? smoothstep(-0.05, 0.35, dot(n, to) / max(d, 0.01)) : 1.0;
        blk = max(blk, (h.w - d / 15.0) * side);
    }
    blk *= LightColor.a;
    float bright = Light.y + (1.0 - Light.y) * pow(max(max(sky, blk), 0.0), Light.z);
    float warm = clamp((blk - sky) * 2.0, 0.0, 1.0);
    float share = sky / max(sky + blk, 0.001);
    // Ay isigi mavidir: gece gri degil lacivert gorunur
    vec3 moon = mix(vec3(1.0), vec3(0.68, 0.90, 1.26), clamp((0.7 - Light.x) * 2.0, 0.0, 1.0) * share);
    return vec4(mix(moon, LightColor.rgb, warm) * bright, share);
}

#ifdef ND_DERIV
// Gunes gormeyen yerin payi ve dogrudan isigin gucu (tepe yuzu oglen ~1.3)
const float AMBIENT = 0.62;
const float DIRECT = 0.74;

// Bir haritadan golge. `s`: haritadaki yer (0..1), `radius`: haritanin
// yaricapi (blok), `tile`: ikili dokunun hangi yarisi. x: isik goruyor mu
// (0..1), y: isigin girdigi yuzeyden bu yana blok
vec2 map_shadow(vec3 s, vec3 nl, float ndl, float radius, float tile) {
    float blocks = 2.0 * radius;
    float texel = Shadow.x * blocks;
    // Duz yuzeyin haritadaki egimi: genis ornekleme yuzeyi kendine golgelemez
    vec2 slope = ndl > 0.0 ? nl.xy / max(nl.z, 0.12) * (radius / Shadow.w) : vec2(0.0);
    float bias = 0.03 / Shadow.w;
    float turn = 6.28318 * fract(52.9829189 * fract(dot(gl_FragCoord.xy, vec2(0.06711056, 0.00583715))));
    // Golgeyi dusuren yuzeyin uzakligi: uzaktaysa golge kenari biraz genisler
    float found = 0.0;
    float depth = 0.0;
    float search = max(0.3, texel * 2.0) / blocks;
    for (int i = 0; i < 8; i++) {
        float a = float(i) * 2.39996 + turn;
        vec2 o = vec2(cos(a), sin(a)) * sqrt((float(i) + 0.5) / 8.0) * search;
        float d = texture2D(ShadowMap, vec2((s.x + o.x) * 0.5 + tile, s.y + o.y)).r;
        if (d < s.z + dot(o, slope) - bias) {
            found += 1.0;
            depth += d;
        }
    }
    if (found < 0.5) return vec2(1.0, 0.0);
    float gap = max(s.z - depth / found, 0.0) * 2.0 * Shadow.w;
    float width = clamp(gap * 0.010, texel * 1.5, max(0.25, texel * 1.5)) / blocks;
    float open = 0.0;
    for (int i = 0; i < 24; i++) {
        if (float(i) >= Shadow.z) break;
        float a = float(i) * 2.39996 + turn;
        vec2 o = vec2(cos(a), sin(a)) * sqrt((float(i) + 0.5) / Shadow.z) * width;
        open += step(s.z + dot(o, slope) - bias, texture2D(ShadowMap, vec2((s.x + o.x) * 0.5 + tile, s.y + o.y)).r);
    }
    return vec2(open / Shadow.z, gap);
}

// x, y: `map_shadow`; z: haritanin kenarina yakinlik (1 = harita yok)
vec3 soft_shadow(vec3 n, float ndl) {
    vec3 far = (ShadowMat * vec4(wpos, 1.0)).xyz;
    vec3 nf = (ShadowMat * vec4(n, 0.0)).xyz;
    vec3 nl = nf * vec3(Shadow.y, Shadow.y, -Shadow.w);
    float texel = Shadow.x * 2.0;
    vec3 near = vec3(far.xy * Near.x + Near.yz, far.z) + nf * vec3(Near.x, Near.x, 1.0) * (texel * Near.w * 0.7);
    far += nf * (texel * Shadow.y * 0.7);
    vec2 ne = abs(near.xy);
    float leave = smoothstep(0.86, 0.96, max(ne.x, ne.y));
    vec2 close = vec2(1.0, 0.0);
    if (leave < 1.0) {
        close = map_shadow(near * 0.5 + 0.5, nl, ndl, Near.w, 0.5);
        if (leave <= 0.0) return vec3(close, 0.0);
    }
    vec2 fe = abs(far.xy);
    float edge = smoothstep(0.86, 0.98, max(fe.x, fe.y));
    if (edge >= 1.0) return vec3(1.0, 0.0, 1.0);
    vec2 wide = map_shadow(far * 0.5 + 0.5, nl, ndl, Shadow.y, 0.0);
    return vec3(mix(close, wide, leave), edge);
}

// Bulutun altinda kalan yere gelen dogrudan isik (1 = bulut yok).
// Ayni formul: app/sky.rs cloud_cover
float cloud_light() {
    if (Cloud.w <= 0.0 || wpos.y >= Eye.w) return 1.0;
    highp vec2 t = (wpos.xz + Sun.xz * ((Eye.w - wpos.y) / max(Sun.y, 0.05)) - Cloud.xy) * Cloud.z - 0.5;
    highp vec2 i = floor(t);
    vec2 f = smoothstep(0.15, 0.85, t - i);
    return 1.0 - Cloud.w * texture2D(Clouds, (i + f + 0.5) / 128.0).r;
}

// Bitkinin ince yuzleri yerin isigini alir: iki yani da, her yonde ayni parlar
vec3 face_normal() {
    if (lit.w > 2.5) return vec3(0.0, 1.0, 0.0);
    vec3 n = normalize(cross(dFdx(wpos), dFdy(wpos)));
    return dot(n, Eye.xyz - wpos) < 0.0 ? -n : n;
}

// Isinin gordugu gokyuzu (daytime::sky_color_at'in ozeti), bulutlar ve Gunes
vec3 sky_seen(vec3 p, vec3 d) {
    float side = dot(d.xz, normalize(Sun.xz + 0.0001)) * 0.5 + 0.5;
    vec3 c = mix(mix(SkyFar.rgb, SkySun.rgb, side), SkyTop.rgb, pow(clamp(d.y, 0.0, 1.0), 0.55));
    c += SunColor.rgb * (pow(max(dot(d, Sun.xyz), 0.0), 500.0) * 1.2 * Sun.w);
    if (Cloud.z > 0.0 && d.y > 0.03) {
        highp vec2 t = (p.xz + d.xz * ((Eye.w - p.y) / d.y) - Cloud.xy) * Cloud.z;
        vec2 e = abs(t / 128.0 - 0.5);
        float there = 1.0 - smoothstep(0.35, 0.48, max(e.x, e.y));
        if (there > 0.0) c = mix(c, vec3(SkyFar.w), there * 0.9 * step(0.5, texture2D(Clouds, (floor(t) + 0.5) / 128.0).r));
    }
    return c;
}

// Isin izleme: bloktan bloga ilerler, ilk dolu blogun isikli rengi; yoksa gokyuzu
vec3 trace(vec3 p, vec3 d) {
    highp vec3 o = p + 0.5;
    highp vec3 cell = floor(o);
    vec3 s = vec3(d.x < 0.0 ? -1.0 : 1.0, d.y < 0.0 ? -1.0 : 1.0, d.z < 0.0 ? -1.0 : 1.0);
    vec3 dd = 1.0 / max(abs(d), vec3(0.0001));
    highp vec3 next = (s * (cell - o) + s * 0.5 + 0.5) * dd;
    for (int i = 0; i < 96; i++) {
        vec3 m = next.x < next.y ? (next.x < next.z ? vec3(1.0, 0.0, 0.0) : vec3(0.0, 0.0, 1.0))
                                 : (next.y < next.z ? vec3(0.0, 1.0, 0.0) : vec3(0.0, 0.0, 1.0));
        next += m * dd;
        cell += m * s;
        if (!vox_inside(cell)) break;
        vec4 v = texture2D(VoxColor, vox_uv(cell, 0.0));
        if (v.a < 0.5) continue;
        vec3 front = cell - m * s;
        vec2 l = texture2D(VoxLight, vox_uv(front, 0.0)).rg;
        float sky = l.r * Light.x;
        float blk = l.g * LightColor.a;
        float bright = Light.y + (1.0 - Light.y) * pow(max(sky, blk), Light.z);
        float face = m.y > 0.5 ? (s.y < 0.0 ? 1.0 : 0.5) : (m.x > 0.5 ? 0.8 : 0.65);
        vec3 lit = vec3(face);
        if (Sun.w > 0.0) {
            vec3 at = (ShadowMat * vec4(front, 1.0)).xyz * 0.5 + 0.5;
            vec2 e = abs(at.xy - 0.5);
            float vis = max(e.x, e.y) > 0.495 ? step(0.9, l.r)
                : step(at.z - 0.002, texture2D(ShadowMap, vec2(at.x * 0.5, at.y)).r);
            lit = mix(lit, face * AMBIENT + SunColor.rgb * (DIRECT * vis * max(dot(-m * s, Sun.xyz), 0.0)), Sun.w * sky / max(sky + blk, 0.001));
        }
        vec3 warm = mix(vec3(1.0), LightColor.rgb, clamp((blk - sky) * 2.0, 0.0, 1.0));
        return v.rgb * warm * bright * lit;
    }
    return sky_seen(p, d);
}

// Suyun yuzunun egimi: buyuk dalga, kipirti ve halkalar. Piksel piksel
vec2 water_tilt(float far) {
    highp vec2 p = (floor(wpos.xz * 8.0) + 0.5) / 8.0;
    highp vec2 w = mod(p + Wave.xy, 256.0) * (6.28318 / 128.0);
    float t = Wave.z;
    vec2 tilt = vec2(sin(w.x * 23.0 + w.y * 11.0 + t * 1.3) + sin(w.x * 41.0 - w.y * 29.0 - t * 1.9),
                     sin(w.y * 27.0 - w.x * 13.0 + t * 1.1) + sin(w.y * 47.0 + w.x * 31.0 + t * 1.7)) * 0.012;
    if (Wave.w > 0.5) {
        tilt -= wave(p).xz * 0.8;
        float ring = 1.0 - smoothstep(22.0, 28.0, distance(wpos.xz, Eye.xz));
        if (ring > 0.0) tilt -= (texture2D(Ripple, (p + Wave.xy + 0.5) / 64.0).rg - 128.0 / 255.0) * (2.0 * ring);
    }
    return tilt / (1.0 + far * 0.02);
}

float flow_noise(highp vec2 p) {
    highp vec2 i = floor(p);
    vec2 f = p - i;
    f = f * f * (3.0 - 2.0 * f);
    highp vec4 n = mod(vec4(i, i + 1.0), 256.0);
    highp vec4 h = fract(sin(vec4(dot(n.xy, vec2(12.9898, 78.233)), dot(n.zy, vec2(12.9898, 78.233)),
                                  dot(n.xw, vec2(12.9898, 78.233)), dot(n.zw, vec2(12.9898, 78.233)))) * 43758.5453);
    return mix(mix(h.x, h.y, f.x), mix(h.z, h.w, f.x), f.y);
}

// Akintiyla suruklenen acik cizgiler ve kayanin cevresindeki kopuk (0..1).
// Desen iki kopya halinde akar; biri basa donerken digeri gorunur.
float water_foam(float far) {
    float near = 1.0 - smoothstep(60.0, 84.0, far);
    if (near <= 0.0) return 0.0;
    highp vec2 p = mod(wpos.xz + Wave.xy, 256.0);
    vec4 f = texture2D(Flow, (p + 0.5) / 256.0);
    vec2 v = (f.rg - 128.0 / 255.0) * 4.0;
    float speed = length(v);
    if (speed < 0.05) return 0.0;
    float phase = Wave.z / 2.6179939;
    float a = fract(phase);
    float b = fract(phase + 0.5);
    highp vec2 pa = floor((p - v * (a - 0.5) * 2.6179939) * 8.0) / 8.0;
    highp vec2 pb = floor((p - v * (b - 0.5) * 2.6179939) * 8.0) / 8.0;
    float n = mix(flow_noise(pa) * 0.6 + flow_noise(pa * 2.0 + 7.0) * 0.4,
                  flow_noise(pb + 31.0) * 0.6 + flow_noise(pb * 2.0 + 57.0) * 0.4, abs(a - 0.5) * 2.0);
    // Acik suda ince cizgiler, hiz arttikca cogalir
    float line = (1.0 - smoothstep(0.025, 0.05, abs(n - 0.5))) * smoothstep(0.06, 0.8, speed) * 0.45;
    // Kopuk kayada yogun, arkasindaki izde seyrek (dokuda kayanin kendisi bostur)
    float white = min(f.b / max(f.a, 0.35) * (1.0 + 0.8 * (1.0 - f.a)), 1.0);
    float foam = smoothstep(0.02, 0.06, n - 0.72 + white * 0.36) * smoothstep(0.03, 0.2, white) * 0.75;
    return max(line, foam) * near;
}

// Suyun yuzu: hafif dalgali ayna. Dik bakinca dibi, yatay bakinca yansimayi gosterir
vec4 water_mirror(vec4 water, vec2 tilt) {
    vec3 to = wpos - Eye.xyz;
    float far = length(to);
    vec3 n = normalize(vec3(tilt, 1.0).xzy);
    vec3 d = reflect(to / far, n);
    d = normalize(vec3(d.x, max(d.y, 0.01), d.z));
    float f = 0.04 + 0.96 * pow(1.0 - clamp(dot(-to / far, n), 0.0, 1.0), 5.0);
    // Kapali yerde (magara) gokyuzu yansimaz
    vec3 seen = trace(vec3(wpos.x, wpos.y, wpos.z), d) * mix(0.15, 1.0, smoothstep(0.1, 0.7, lit.y));
    f = clamp(f * 1.15, 0.0, 0.92);
    float a = water.a + (1.0 - water.a) * f;
    return vec4((water.rgb * water.a * (1.0 - f) + seen * f) / max(a, 0.001), a);
}

vec3 sunlight(vec3 albedo) {
    vec3 n = face_normal();
    vec4 around = cell_light(n);
    albedo *= around.rgb;
    float ndl = dot(n, Sun.xyz);
    float snow = lit.w > 1.5 && lit.w < 2.5 ? 1.0 : 0.0;
    vec3 sh = vec3(1.0, 0.0, 1.0);
    if (ndl > 0.0 || snow * SunColor.w > 0.0) sh = soft_shadow(n, ndl);
    // Harita disinda (uzak): acik gokyuzu goren yer aydinlik
    float vis = mix(sh.x, smoothstep(0.8, 1.0, lit.y), sh.z) * smoothstep(0.0, 0.25, lit.y) * cloud_light();
    // Kar: isik yuzeyin altinda dagilir, yuz donerken yumusak kararir
    float wrap = 0.45 * snow * SunColor.w;
    float direct = max((ndl + wrap) / (1.0 + wrap), 0.0);
    vec3 light = mix(vec3(lit.x), lit.x * AMBIENT + SunColor.rgb * (DIRECT * vis * direct), Sun.w * around.a);
    return albedo * light;
}
#endif

void main() {
    // Birlestirilmis (greedy) yuzlerde doku tekrar etsin: atlas icinde fract.
    // Her doku pikselinin tam ortasi okunur: butun pikseller esit genislikte
    // (eskiden kenardaki pikseller yarim cizilir, desen blok sinirinda bozulurdu)
    highp vec2 t = (floor(fract(uv) * (0.5 / Inset.x)) + 0.5) * (2.0 * Inset.x);
    // MIPMAP (Dev-A): ATLAS_SAMPLE seviyeyi fract'siz UV'den secer (dikis
    // olmasin); tanimi atlas.rs chunk_shader_sources'ta (GLSL surumune gore).
    // Inset.z / Inset.w: mipmap'li atlasta doku yuvanin ortasinda (bkz.
    // BlockAtlas::shader_inset; mipmap kapaliyken 1 ve 0, eskisiyle ayni).
    gl_FragColor = ATLAS_SAMPLE(Texture, cell + (Inset.w + t * Inset.z) * Inset.y,
        uv * (Inset.z * Inset.y));
    // Cam gibi delikli dokular: saydam pikseller cizilmez (su gecisinde 0)
    if (gl_FragColor.a < Light.w) discard;
#ifdef ND_DERIV
    // Suyun ust yuzu (su gecisinde Light.w 0): dalganin isikli yani ve kopuk
    bool top = Light.w < 0.25 && lit.x > 0.95;
    vec2 tilt = vec2(0.0);
    if (top) {
        float far = distance(wpos, Eye.xyz);
        tilt = water_tilt(far);
        gl_FragColor.rgb *= clamp(1.0 + dot(tilt, vec2(1.9, 1.3)), 0.6, 1.5);
        if (Wave.w > 0.5) {
            float foam = water_foam(far);
            gl_FragColor = mix(gl_FragColor, vec4(0.86, 0.94, 1.0, 0.92), foam);
        }
    }
    if (Sun.w + SunColor.w > 0.0) {
        gl_FragColor.rgb = sunlight(gl_FragColor.rgb);
    } else {
        gl_FragColor.rgb *= cell_light(face_normal()).rgb * lit.x;
    }
    if (top && SkySun.w > 0.5 && Eye.y > wpos.y) gl_FragColor = water_mirror(gl_FragColor, tilt);
#else
    gl_FragColor.rgb *= cell_light(vec3(0.0)).rgb * lit.x;
#endif
}"#;

/// Golge haritasi: ayni vertex cozumu, sadece derinlik (delikli doku haric)
const SHADOW_VERTEX: &str = r#"#version 100
attribute vec4 position;
attribute vec4 light;
varying highp vec2 uv;
varying highp vec2 cell;
uniform mat4 Projection;
uniform vec4 Origin;
uniform vec4 Inset;
//FINE
void main() {
    vec4 hi = floor(position * (1.0 / 2048.0));
    gl_Position = Projection * vec4(Origin.xyz + (position.xyz - hi.xyz * 2048.0) * 0.5 + fine_pos(hi.x, light.w), 1.0);
    float v8 = floor(position.w * (1.0 / 256.0));
    uv = (vec2(position.w - v8 * 256.0, v8) - 128.0) * uv_unit(hi.x);
    cell = hi.yz * Inset.y;
}"#;

const SHADOW_FRAGMENT: &str = r#"#version 100
precision highp float;
varying highp vec2 uv;
varying highp vec2 cell;
uniform sampler2D Texture;
uniform vec4 Inset;
void main() {
    vec2 t = fract(uv) * (1.0 - 2.0 * Inset.x) + Inset.x;
    if (texture2D(Texture, cell + (Inset.w + t * Inset.z) * Inset.y).a < 0.5) discard;
    gl_FragColor = vec4(1.0);
}"#;

#[repr(C)]
struct ShadowUniforms {
    projection: Mat4,
    origin: Vec4,
    inset: Vec4,
}

#[repr(C)]
struct ChunkUniforms {
    projection: Mat4,
    inset: Vec4,
    /// [World-RAM] mesh kokeni
    origin: Vec4,
    light: Vec4,
    light_color: Vec4,
    shadow_mat: Mat4,
    shadow: Vec4,
    sun: Vec4,
    sun_color: Vec4,
    eye: Vec4,
    near: Vec4,
    held: Mat4,
    cloud: Vec4,
    sky_sun: Vec4,
    sky_far: Vec4,
    sky_top: Vec3,
    vox: Vec4,
    wave: Vec4,
}

/// Sahnenin isik ayarlari (her kare; bkz. app/draw.rs)
#[derive(Clone, Copy, Debug)]
pub struct SceneLight {
    /// Gun isigi (gokyuzu isiginin carpani) 0..1; gece ay isigi kadar
    pub daylight: f32,
    /// En karanlik (isiksiz yerin parlakligi)
    pub min: f32,
    /// Parlaklik egrisi (1 dogrusal; buyudukce karanlik koyulasir)
    pub curve: f32,
    /// Mesale isiginin rengi
    pub torch_color: [f32; 3],
    /// Mesale isiginin gucu
    pub torch: f32,
    /// Gunes / Ay
    pub sky: SkyLight,
    /// Golge gucu 0..1 (0: golge yok, isik her yone esit)
    pub shadow: f32,
    /// Karin isigi iceri almasi (subsurface scattering) 0..1
    pub subsurface: f32,
    /// Oyuncularin elindeki mesaleler: dunya konumu, w: isik 0..1 (0 = yok)
    pub held: [Vec4; MAX_HELD],
    pub clouds: CloudShade,
    /// Sudaki yansima; None: kapali
    pub mirror: Option<Mirror>,
    /// Akan ve dalgalanan su; None: duz yuzey
    pub water: Option<WaterFrame>,
}

/// Sudaki yansimanin gordugu gokyuzu ve bloklar
#[derive(Clone, Copy, Debug)]
pub struct Mirror {
    pub voxels: VoxelFrame,
    pub sky: SkyTones,
    /// Bulutlarin parlakligi 0..1
    pub cloud: f32,
}

/// Gokyuzunun rengi: ufukta Gunes'in tarafi ve karsisi, tepe
#[derive(Clone, Copy, Debug, Default)]
pub struct SkyTones {
    pub sun: Vec3,
    pub far: Vec3,
    pub top: Vec3,
}

/// Bulutlarin yere dusurdugu golge (bkz. app/sky.rs `CloudMap`)
#[derive(Clone, Copy, Debug, Default)]
pub struct CloudShade {
    /// Bulut deseni; None: golge yok
    pub texture: Option<miniquad::TextureId>,
    /// Haritanin dunyadaki baslangici (x, z)
    pub start: Vec2,
    pub cell: f32,
    /// Bulutun ortasinin yuksekligi
    pub height: f32,
    /// Golgenin gucu 0..1
    pub strength: f32,
    /// Dunyanin basindan beri gecen oyun saati (ruzgar)
    pub hours: f64,
}

/// Cevresini aydinlatan elde mesale sayisi (shader'da mat4)
pub const MAX_HELD: usize = 4;

impl SceneLight {
    /// Isik seviyelerinden parlaklik ve renk (shader ile ayni formul): hayvan,
    /// oyuncu, esya, mesale / kapi gibi ayri cizilenler icin
    /// Isik seviyeleri 0..15 (ara degerler olabilir).
    pub fn tint(&self, sky: f32, block: f32) -> Color {
        let s = sky / 15.0 * self.daylight;
        let b = block / 15.0 * self.torch;
        let l = s.max(b);
        let bright = self.min + (1.0 - self.min) * l.powf(self.curve);
        let warm = ((b - s) * 2.0).clamp(0.0, 1.0);
        let night = ((0.7 - self.daylight) * 2.0).clamp(0.0, 1.0) * s / (s + b).max(0.001);
        let mix = |i: usize, blue: f32| {
            let moon = 1.0 + (blue - 1.0) * night;
            moon + (self.torch_color[i] - moon) * warm
        };
        Color::new(
            mix(0, 0.68) * bright,
            mix(1, 0.90) * bright,
            mix(2, 1.26) * bright,
            1.0,
        )
    }

    /// `p`ye elde tasinan mesalelerden gelen isik (0..15)
    pub fn held_at(&self, p: Vec3) -> f32 {
        self.held.iter().fold(0.0, |m, h| m.max((h.w - (h.truncate() - p).length() / 15.0) * 15.0))
    }

    /// `tint`in golgeli hali: `visible` = Gunes'i gorme orani (0..1). Golge
    /// kapaliyken ayni renk.
    pub fn shaded(&self, sky: f32, block: f32, visible: f32) -> Color {
        let c = self.tint(sky, block);
        let s = sky / 15.0 * self.daylight;
        let b = block / 15.0 * self.torch;
        let k = self.shadow * s / (s + b).max(0.001);
        let m = |v: f32, sun: f32| v * (1.0 - k + k * (0.62 + 0.38 * visible * sun));
        Color::new(m(c.r, self.sky.color.x), m(c.g, self.sky.color.y), m(c.b, self.sky.color.z), c.a)
    }
}

impl Default for SceneLight {
    fn default() -> Self {
        SceneLight {
            daylight: 1.0,
            min: 0.08,
            curve: 1.6,
            torch_color: [1.0, 0.86, 0.62],
            torch: 1.0,
            sky: SkyLight { dir: Vec3::Y, strength: 0.0, color: Vec3::ONE, scatter: 0.0 },
            shadow: 0.0,
            subsurface: 0.0,
            mirror: None,
            water: None,
            held: [Vec4::ZERO; MAX_HELD],
            clouds: CloudShade::default(),
        }
    }
}

/// Chunk mesh'lerini kendi pipeline'i ile, macroquad'in toplu cizicisini
/// atlayarak dogrudan sahne hedefine cizer.
pub struct ChunkRenderer {
    opaque: miniquad::Pipeline,
    /// Su: seffaf, derinlik yazmaz (arkasindaki esyalar gorunsun)
    water: miniquad::Pipeline,
    /// Golge haritasina cizim (derlenmezse golge yok)
    shadow: Option<miniquad::Pipeline>,
    /// MIPMAP (Dev-A): shader seviyeyi surekli UV'den secebiliyor mu
    pub mip_ok: bool,
    /// Shader'daki `Origin` uniform'unun yeri: mesh basina sadece o yuklenir
    /// (-1: bulunamadi, butun uniform'lar yuklenir)
    origin_loc: i32,
}

impl ChunkRenderer {
    pub fn new() -> Self {
        use miniquad::*;
        let ctx = unsafe { get_internal_gl() }.quad_context;
        // MIPMAP (Dev-A): GLSL surumune gore aday shader'lar (atlas.rs);
        // hicbiri turev desteklemezse mipmap kapali kalir (mip_ok = false).
        let (shader, mip_ok) = new_chunk_shader(ctx, &CHUNK_VERTEX.replace("//WAVES", WAVE_GLSL).replace("//FINE", FINE_GLSL), &CHUNK_FRAGMENT.replace("//VOXELS", VOXEL_GLSL).replace("//WAVES", WAVE_GLSL), || ShaderMeta {
            images: ["Texture", "ShadowMap", "Clouds", "VoxColor", "VoxLight", "Flow", "Ripple"].map(String::from).to_vec(),
            uniforms: UniformBlockLayout {
                uniforms: vec![
                    UniformDesc::new("Projection", UniformType::Mat4),
                    UniformDesc::new("Inset", UniformType::Float4),
                    UniformDesc::new("Origin", UniformType::Float4), // [World-RAM]
                    UniformDesc::new("Light", UniformType::Float4),
                    UniformDesc::new("LightColor", UniformType::Float4),
                    UniformDesc::new("ShadowMat", UniformType::Mat4),
                    UniformDesc::new("Shadow", UniformType::Float4),
                    UniformDesc::new("Sun", UniformType::Float4),
                    UniformDesc::new("SunColor", UniformType::Float4),
                    UniformDesc::new("Eye", UniformType::Float4),
                    UniformDesc::new("Near", UniformType::Float4),
                    UniformDesc::new("Held", UniformType::Mat4),
                    UniformDesc::new("Cloud", UniformType::Float4),
                    UniformDesc::new("SkySun", UniformType::Float4),
                    UniformDesc::new("SkyFar", UniformType::Float4),
                    UniformDesc::new("SkyTop", UniformType::Float3),
                    UniformDesc::new("Vox", UniformType::Float4),
                    UniformDesc::new("Wave", UniformType::Float4),
                ],
            },
        })
        .unwrap_or_else(|e| panic!("chunk shader derlenemedi: {e}"));
        // [World-RAM] ChunkVertex ile ayni boyut (8 bayt)
        let attributes = [
            VertexAttribute::new("position", VertexFormat::Short4),
            VertexAttribute::new("light", VertexFormat::Byte4),
        ];
        let blend = Some(BlendState::new(
            Equation::Add,
            BlendFactor::Value(BlendValue::SourceAlpha),
            BlendFactor::OneMinusValue(BlendValue::SourceAlpha),
        ));
        // Opak bloklar karistirma yapmaz: butun blok dokulari tam opak (sadece su
        // yari saydam ve onun kendi pipeline'i var). Karistirma her pikselde
        // hedefi okuyup yazmak demek; dahili ekran kartlarinda bant genisligi yer.
        let opaque_params = PipelineParams {
            depth_test: Comparison::LessOrEqual,
            depth_write: true,
            color_blend: None,
            ..Default::default()
        };
        let opaque = ctx.new_pipeline(&[BufferLayout::default()], &attributes, shader, opaque_params);
        // DIKKAT: miniquad 0.4'te `depth_write: false` derinlik TESTINI de kapatir
        // (glDisable(GL_DEPTH_TEST)); su o zaman daglarin onune cizilir. Bu yuzden
        // su pipeline'i da depth_write: true ile kurulur, derinlik yazmayi ise
        // `draw` icinde glDepthMask ile elle kapatiriz.
        let water_params = PipelineParams {
            color_blend: blend,
            ..opaque_params
        };
        let water = ctx.new_pipeline(&[BufferLayout::default()], &attributes, shader, water_params);
        let shadow = ctx
            .new_shader(
                ShaderSource::Glsl { vertex: &SHADOW_VERTEX.replace("//FINE", FINE_GLSL), fragment: SHADOW_FRAGMENT },
                ShaderMeta {
                    images: vec!["Texture".to_string()],
                    uniforms: UniformBlockLayout {
                        uniforms: vec![
                            UniformDesc::new("Projection", UniformType::Mat4),
                            UniformDesc::new("Origin", UniformType::Float4),
                            UniformDesc::new("Inset", UniformType::Float4),
                        ],
                    },
                },
            )
            .map_err(|e| eprintln!("Golge shader'i derlenemedi: {e}"))
            .ok()
            .map(|s| ctx.new_pipeline(&[BufferLayout::default()], &attributes, s, opaque_params));

        // Origin uniform'unun yeri bir kez (acilista) sorulur
        ctx.apply_pipeline(&opaque);
        let mut program = 0i32;
        unsafe { gl::glGetIntegerv(GL_CURRENT_PROGRAM, &mut program) };
        let origin_loc = if program > 0 {
            unsafe { gl::glGetUniformLocation(program as u32, c"Origin".as_ptr() as *const _) }
        } else {
            -1
        };
        ChunkRenderer {
            opaque,
            water,
            shadow,
            mip_ok,
            origin_loc,
        }
    }

    /// Golge / isik gecirgenligi cizilebilir mi (shader turevleri gerekir)
    pub fn sunlight_ok(&self) -> bool {
        self.shadow.is_some() && self.mip_ok
    }

    /// Opak mesh'leri golge haritasina cizer (`frame.matrix` `rel`e gore)
    pub fn draw_shadow(
        &self,
        pass: miniquad::RenderPass,
        frame: &ShadowFrame,
        rel: Vec3,
        atlas: &BlockAtlas,
        meshes: &[&GpuMesh],
        cascade: usize,
    ) {
        let Some(pipeline) = &self.shadow else {
            return;
        };
        let mut gl = unsafe { get_internal_gl() };
        gl.flush();
        let ctx = gl.quad_context;
        let tex = atlas.texture.raw_miniquad_id();
        ctx.begin_pass(Some(pass), miniquad::PassAction::Nothing);
        let (matrix, (x, y, w, h)) = (frame.cascade(cascade), frame.viewport(cascade));
        ctx.apply_viewport(x, y, w, h);
        ctx.apply_scissor_rect(x, y, w, h);
        ctx.apply_pipeline(pipeline);
        for mesh in meshes {
            // Opak araliklar arka arkaya: tek cagri (sondaki bitkiler, yapraklar ve su golge dusurmez)
            let (Some(buffers), Some(first)) = (mesh.buffers, mesh.opaque.first()) else {
                continue;
            };
            let count: u32 = mesh.opaque.iter().filter(|r| r.dir < crate::world::PLANT_DIR).map(|r| r.count).sum();
            ctx.apply_bindings_from_slice(&[buffers.0], buffers.1, &[tex]);
            let o = vec3(mesh.origin[0], mesh.origin[1], mesh.origin[2]) - rel;
            ctx.apply_uniforms(miniquad::UniformsSource::table(&ShadowUniforms {
                projection: matrix,
                origin: o.extend(0.0),
                inset: atlas.shader_inset(),
            }));
            ctx.draw(first.start as i32, count as i32, 1);
        }
        ctx.end_render_pass();
    }

    /// Mesh'leri sahne hedefine hemen cizer. `view_proj` cizim kokune
    /// (`rel`) gore kameradir: mesh kokleri `rel` cikarilarak yuklenir, boylece
    /// uzak koordinatlarda (100 bin, milyon) da GPU kucuk sayilarla calisir
    /// (32 bit kayan noktada titreme / ic ice gecme olmaz). `clear_background`'dan SONRA,
    /// macroquad ile cizilen diger 3B seylerden (esyalar, oyuncular) ONCE
    /// cagrilmali: onlar karenin sonunda ayni derinlik tamponuyla cizilir.
    pub fn draw(
        &self,
        pass: Option<miniquad::RenderPass>,
        size: (u32, u32),
        view_proj: Mat4,
        rel: Vec3,
        atlas: &BlockAtlas,
        opaque: &[DrawItem],
        water: &[DrawItem],
        light: &SceneLight,
        shadow: &ShadowFrame,
        eye: Vec3,
    ) {
        let mut gl = unsafe { get_internal_gl() };
        // Daha once siraya alinmis macroquad cizimleri once islensin
        gl.flush();
        let ctx = gl.quad_context;
        match pass {
            Some(p) => ctx.begin_pass(Some(p), miniquad::PassAction::Nothing),
            None => ctx.begin_default_pass(miniquad::PassAction::Nothing),
        }
        ctx.apply_viewport(0, 0, size.0 as i32, size.1 as i32);
        ctx.apply_scissor_rect(0, 0, size.0 as i32, size.1 as i32);
        let mut uniforms = ChunkUniforms {
            origin: Vec4::ZERO, // [World-RAM] mesh basina (asagida)
            projection: view_proj,
            // MIPMAP (Dev-A): z/w = dokunun yuvadaki boyu / kenar boslugu
            inset: atlas.shader_inset(),
            light: vec4(light.daylight, light.min, light.curve, 0.5),
            light_color: vec4(light.torch_color[0], light.torch_color[1], light.torch_color[2], light.torch),
            shadow_mat: shadow.matrix,
            shadow: shadow.params,
            sun: light.sky.dir.extend(light.shadow),
            sun_color: light.sky.color.extend(light.subsurface),
            eye: eye.extend(light.clouds.height),
            near: shadow.near,
            held: Mat4::from_cols_array_2d(&light.held.map(|h| (h - rel.extend(0.0)).to_array())),
            cloud: vec4(
                light.clouds.start.x - rel.x,
                light.clouds.start.y - rel.z,
                1.0 / light.clouds.cell.max(1.0),
                if light.clouds.texture.is_some() { light.clouds.strength } else { 0.0 },
            ),
            sky_sun: light.mirror.map_or(Vec4::ZERO, |m| m.sky.sun.extend(1.0)),
            sky_far: light.mirror.map_or(Vec4::ZERO, |m| m.sky.far.extend(m.cloud)),
            sky_top: light.mirror.map_or(Vec3::ZERO, |m| m.sky.top),
            vox: light.mirror.map_or(Vec4::ZERO, |m| m.voxels.vox),
            wave: light.water.map_or(Vec4::ZERO, |w| {
                let k = |v: f32| v.rem_euclid(crate::world::water::FIELD as f32);
                vec4(k(rel.x), k(rel.z), w.time, 1.0)
            }),
        };
        let tex = atlas.texture.raw_miniquad_id();
        let clouds = light.clouds.texture.unwrap_or(shadow.texture);
        let (vox_color, vox_light) = light.mirror.map_or((shadow.texture, shadow.texture), |m| (m.voxels.color, m.voxels.light));
        let (flow, ripple) = light.water.map_or((shadow.texture, shadow.texture), |w| (w.flow, w.ripple));
        let is_gl = matches!(ctx.info().backend, miniquad::Backend::OpenGl);
        for (is_water, pipeline, items) in
            [(false, &self.opaque, opaque), (true, &self.water, water)]
        {
            if items.is_empty() {
                continue;
            }
            ctx.apply_pipeline(pipeline);
            // Su: derinlik testi acik (arazinin arkasinda kalsin), ama derinlige
            // yazmaz (arkasindaki esyalar/oyuncular suyun icinden gorunsun).
            if is_water && is_gl {
                unsafe { miniquad::gl::glDepthMask(0) };
            }
            // Saydamlik kesmesi: opakta delikli doku (cam), suda yok
            uniforms.light.w = if is_water { 0.0 } else { 0.5 };
            ctx.apply_uniforms(miniquad::UniformsSource::table(&uniforms));
            // Ayni mesh'in araliklari arka arkaya: tampon sadece degisince baglanir.
            // NOT: mesh basina kendi VAO'su (glBindVertexArray) denendi; NVIDIA
            // surucusunde attribute'lari yeniden baglamaktan YAVAS cikti.
            let mut rest = items;
            while let Some(first) = rest.first() {
                // Ayni mesh'in arka arkaya gelen araliklari bir grup
                let n = rest.iter().take_while(|i| std::ptr::eq(i.mesh, first.mesh)).count();
                let (group, tail) = rest.split_at(n);
                rest = tail;
                let Some(buffers) = first.mesh.buffers else {
                    continue;
                };
                ctx.apply_bindings_from_slice(&[buffers.0], buffers.1, &[tex, shadow.texture, clouds, vox_color, vox_light, flow, ripple]);
                // [World-RAM] vertex konumlari mesh kokune gore
                // Kokler tam sayi (16'nin katlari), `rel` de tam sayi: fark kayipsiz
                let o = [first.mesh.origin[0] - rel.x, first.mesh.origin[1] - rel.y, first.mesh.origin[2] - rel.z];
                if self.origin_loc >= 0 && is_gl {
                    // Ayni program bagli: sadece Origin (matris ve Inset degismez)
                    unsafe { miniquad::gl::glUniform4f(self.origin_loc, o[0], o[1], o[2], 0.0) };
                } else {
                    uniforms.origin = vec4(o[0], o[1], o[2], 0.0);
                    ctx.apply_uniforms(miniquad::UniformsSource::table(&uniforms));
                }
                // NOT: glMultiDrawElements (grup basina tek cagri) denendi; NVIDIA'da
                // islemci suresi azalmadi, sadece bekleme yer degistirdi.
                for item in group {
                    ctx.draw(item.start as i32, item.count as i32, 1);
                }
            }
            if is_water && is_gl {
                // Geri ac: yoksa sonraki karede derinlik tamponu temizlenmez
                unsafe { miniquad::gl::glDepthMask(1) };
            }
        }
        ctx.end_render_pass();
    }
}

const GL_CURRENT_PROGRAM: u32 = 0x8B8D;

/// Gercek frustum culling: kamera matrisinden 6 duzlem.
/// Eski kod sadece kameranin tam arkasindaki ~50 derecelik koniyi atiyordu,
/// yani ekrandisi chunk'larin neredeyse hepsi yine ciziliyordu.
pub struct Frustum {
    planes: [Vec4; 6],
}

impl Frustum {
    pub fn from_matrix(m: Mat4) -> Self {
        let (r0, r1, r2, r3) = (m.row(0), m.row(1), m.row(2), m.row(3));
        let mut planes = [r3 + r0, r3 - r0, r3 + r1, r3 - r1, r3 + r2, r3 - r2];
        for p in &mut planes {
            let len = p.truncate().length();
            if len > 0.0 {
                *p /= len;
            }
        }
        Frustum { planes }
    }

    pub fn aabb_visible(&self, min: Vec3, max: Vec3) -> bool {
        for p in &self.planes {
            let v = vec3(
                if p.x >= 0.0 { max.x } else { min.x },
                if p.y >= 0.0 { max.y } else { min.y },
                if p.z >= 0.0 { max.z } else { min.z },
            );
            if p.x * v.x + p.y * v.y + p.z * v.z + p.w < -1.0 {
                return false;
            }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frustum_keeps_front_and_drops_back() {
        // Camera3D::matrix ile ayni formul (pencere olmadan test edilebilsin)
        let matrix = Mat4::perspective_rh_gl(45f32.to_radians(), 16.0 / 9.0, 0.1, 4000.0)
            * Mat4::look_at_rh(vec3(0.0, 30.0, 0.0), vec3(1.0, 30.0, 0.0), Vec3::Y);
        let f = Frustum::from_matrix(matrix);
        let chunk =
            |x: f32, z: f32| f.aabb_visible(vec3(x, 0.0, z), vec3(x + 16.0, 40.0, z + 16.0));
        assert!(chunk(100.0, -8.0)); // tam onde
        assert!(chunk(1500.0, 300.0)); // uzakta, gorus acisi icinde
        assert!(!chunk(-200.0, -8.0)); // arkada
        assert!(!chunk(50.0, 400.0)); // yanda, gorus disinda
        assert!(chunk(-8.0, -8.0)); // kameranin icinde oldugu chunk
    }
}
