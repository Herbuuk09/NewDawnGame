//! 3B sahne cizim yardimcilari.
use macroquad::miniquad;
use macroquad::prelude::*;

mod atlas;
mod clouds;
mod flame;
mod gles;
pub mod timing;
mod mesh;
mod postfx;
pub mod pool;
mod postfx_shaders;
mod probe;
mod rate;
mod shadow;
mod sky;
mod target;
mod voxels;
mod water;
pub use atlas::*;
pub use clouds::*;
pub use flame::*;
pub use sky::{SkyMesh, SkyShape, SkyVertex};
pub use gles::portable;
use gles::glsl_sources;
pub use mesh::*;
pub use postfx::*;
pub use probe::*;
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

/// Kucuk renk biciminin (target.rs SMALL_FORMAT: 6, 6 ve 5 bit) basamaklari
/// gorunmesin: 4x4 desen, bir basamak genisliginde
const DITHER_GLSL: &str = r#"
float bayer(vec2 p) { p = mod(floor(p), 2.0); return fract(p.x * 0.5 + p.y * 0.75); }
vec3 dither(vec3 c, float amount) {
    float at = bayer(gl_FragCoord.xy) + bayer(gl_FragCoord.xy * 0.5) * 0.25 - 0.46875;
    return max(c + exp2(floor(log2(max(c, 0.0001)))) * vec3(0.015625, 0.015625, 0.03125) * (at * amount), 0.0);
}
"#;

/// `PLACE`: mesh kokeni (GpuMesh::origin), cizim kokune gore. Havuzda (pool.rs)
/// vertex'in tampondaki yerinden bulunur ve `Origin` cizim kokunun tersidir.
const PLACE_GLSL: [&str; 2] = [
    "#define ND_AT(n)\n#define PLACE Origin.xyz",
    "#extension GL_ARB_explicit_attrib_location : enable\n#define ND_AT(n) layout(location = n)\n\
     uniform highp samplerBuffer Places;\n#define PLACE (texelFetch(Places, gl_VertexID / UNIT).xyz + Origin.xyz)",
];

/// Arazi shader'inin kaynagi: ortak parcalar yerine konur. `kind`: hangi
/// isler icin derlendigi (`ND_SOLID`, `ND_WATER`; bkz. ChunkRenderer::build)
fn terrain_source(source: &str, pooled: bool, kind: &str) -> String {
    let place = if source.contains("PLACE") { PLACE_GLSL[pooled as usize].replace("UNIT", &pool::UNIT.to_string()) } else { String::new() };
    source
        .replacen("#version 100", &format!("#version 100\n#define {kind}\n{place}"), 1)
        .replace("//VOXELS", VOXEL_GLSL)
        .replace("//WAVES", WAVE_GLSL)
        .replace("//FINE", FINE_GLSL)
        .replace("//DITHER", DITHER_GLSL)
}

const CHUNK_VERTEX: &str = r#"#version 100
// [World-RAM] 8 bayt, dort 16 bit alan (bkz. render/mesh.rs ChunkVertex):
// x | golge << 11 | su << 13 | ince z << 14 | ince uv << 15, y | sutun << 11, z | satir << 11, (u+128) | (v+128) << 8
ND_AT(0) attribute vec4 position;
// Isik: x gokyuzu 0..60, y blok (mesale) 0..60, z isik geciren malzeme + 4 * doku degisimi + 16 * suya bakan yuz, w ince konum (mesh.rs)
ND_AT(1) attribute vec4 light;

varying mediump vec2 uv;
// xy: atlas hucresi, z: doku degisimi (atlas.rs vary_style)
varying mediump vec3 cell;
varying highp vec3 wpos;
// x: yuz golgesi, y: gokyuzu isigi 0..1, z: blok isigi 0..1, w: malzeme (-1: suya bakan yuz)
varying mediump vec4 lit;

uniform mat4 Projection;
// Mesh kokeni (bkz. PLACE); w: detay gecisi (DrawItem::fade)
uniform vec4 Origin;
// Ayni yuzu cizen iki program ayni yeri bulsun: aralarinda bosluk kalmasin
invariant gl_Position;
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
    vec3 world = PLACE + p * 0.5 + fine_pos(hi.x, light.w);
    world.y -= 0.1 * water;
    // Dalga: uzakta duzlesir (uzak arazinin suyu buyuk dortgenlerdir)
    if (water > 0.5 && Wave.w > 0.5) world.y += wave(world.xz).y * (1.0 - smoothstep(40.0, 64.0, distance(world.xz, Eye.xz)));
    // Detay gecisi: yari saydam yuz, ayni yerdeki opak yuzun hep onunde kalir
    vec3 seen = Origin.w > 0.0 ? Eye.xyz + (world - Eye.xyz) * 0.998 : world;
    gl_Position = Projection * vec4(seen, 1);
    // Golge tablosu: render/mesh.rs SHADES ile ayni sira
    float shade = si < 0.5 ? 255.0 : (si < 1.5 ? 128.0 : (si < 2.5 ? 204.0 : 166.0));
    float wet = step(16.0, light.z);
    float vary = floor((light.z - wet * 16.0) * 0.25);
    lit = vec4(shade / 255.0, light.xy / 60.0, wet > 0.5 ? -1.0 : light.z - vary * 4.0);
    wpos = world;
    float v8 = floor(position.w * (1.0 / 256.0));
    uv = (vec2(position.w - v8 * 256.0, v8) - 128.0) * uv_unit(hi.x);
    cell = vec3(hi.yz * Inset.y, vary);
}"#;

const CHUNK_FRAGMENT: &str = r#"#version 100
precision highp float;
varying mediump vec2 uv;
varying mediump vec3 cell;
varying highp vec3 wpos;
varying mediump vec4 lit;
// Kenar yumusatmada (MSAA) yuzeyin disina dusen piksel merkezinde isik 0..1'i
// asar, uzakta kizil noktalar yanip sonerdi. main() basinda sinirlanir.
vec4 lit_safe;
#define lit lit_safe

uniform sampler2D Texture;
uniform mediump vec4 Inset;
// w: detay gecisi
uniform highp vec4 Origin;
#define FADE Origin.w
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
// karsisi) ve tepede. SkySun.w: acik, SkyFar.w: bulutun parlakligi, SkyTop.w: bloklarin bittigi yukseklik
uniform mediump vec4 SkySun;
uniform mediump vec4 SkyFar;
uniform highp vec4 SkyTop;
//VOXELS
//WAVES
//DITHER
// Akinti (rg: hiz, b: cevredeki engeller, a: su) ve halkalar (rg: egim, b: sirt; blok basina 4)
uniform sampler2D Flow;
uniform sampler2D Ripple;
// Suyun arkasindaki sahnenin derinligi; xy: yakin, uzak, zw: 1 / ekran (0: derinlik yok)
uniform sampler2D Behind;
uniform highp vec4 Deep;
// Dalganin ve doku ton farkinin hazir gurultusu (`noise_pixels`)
uniform sampler2D Tone;

// Turevlerin olculdugu aralik: bir piksel, `ND_COARSE`da iki
#ifdef ND_COARSE
const float PIXEL = 0.5;
#else
const float PIXEL = 1.0;
#endif
#ifdef ND_SOLID
const bool gone = false;
#else
// Delikli dokunun cizilmeyen pikseli (`ND_QUAD`)
bool gone = false;
#endif

// Hucrenin isigi: rgb = renk * parlaklik, a = isigin gokyuzunden gelen payi.
// Ayni formul: SceneLight::tint. `n` = yuzun yonu (bilinmiyorsa 0)
vec4 cell_light(vec3 n) {
    // Su altinda isik derine yavas soner: dip birkac blokta kararmasin
    float sky = lit.y;
    if (lit.w < -0.5) sky = pow(max(sky, 0.0), 0.45);
    sky *= Light.x;
    float blk = lit.z;
    for (int i = 0; i < 4; i++) {
        vec4 h = Held[i];
        // Mesaleler bastan dizilir: gerisi bos
        if (h.w <= 0.0) break;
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

#if defined(ND_QUAD) || defined(ND_COARSE)
#ifdef ND_QUAD
const float LANES = 4.0;
// Ekranin bir pikseline inen 2x2 pikselin ortalamasi; dordunde de ayni cikar
vec3 quad_mean(vec3 v) {
    vec2 side = mod(floor(gl_FragCoord.xy), 2.0) - 0.5;
    v -= side.x * dFdxFine(v);
    return v - side.y * dFdyFine(v);
}
#else
const float LANES = 1.0;
vec3 quad_mean(vec3 v) { return v; }
#endif

// `at` cevresindeki dort doku pikseli (`s`e gore egimli duzlemle): golgede mi
// (0 / 1); `depth`: derinlikleri
vec4 shadow_four(vec3 s, vec2 o, vec2 slope, float tile, out vec4 depth) {
    highp vec2 at = s.xy + o;
    depth = textureGather(ShadowMap, vec2(at.x * 0.5 + tile, at.y));
    // Okunan piksellerin ortalari, `s`ten uzaklik olarak
    highp vec2 low = (floor(at / Shadow.x - 0.5) + 0.5) * Shadow.x - s.xy;
    vec4 x = low.x + vec4(0.0, Shadow.x, Shadow.x, 0.0);
    vec4 y = low.y + vec4(Shadow.x, Shadow.x, 0.0, 0.0);
    return step(depth, s.z + x * slope.x + y * slope.y - 0.03 / Shadow.w);
}

// Bir haritadan golge: once kapatan aranir, sonra kenarin genisligince
// ornek alinir; her okuma dort doku pikselidir. `ND_QUAD`da okumalari dort piksel paylasir ve ayni sonucu alir
// (ekranda zaten ortalanirlar); yuzun disina tasan (cizilmeyen) piksel sayilmaz.
// Degiskenler asagidaki tek pikselli hali gibi.
vec2 map_shadow(vec3 s, vec3 nl, float ndl, float radius, float tile, float lift) {
    float blocks = 2.0 * radius;
    float texel = Shadow.x * blocks;
    vec2 slope = ndl > 0.0 ? nl.xy / max(nl.z, 0.12) * (radius / Shadow.w) : vec2(0.0);
    if (lift > 0.0) slope *= smoothstep(0.0, 0.1, ndl);
    vec2 pixel = floor(gl_FragCoord.xy);
    float turn = 6.28318 * fract(52.9829189 * fract(dot(floor(pixel * 0.5), vec2(0.06711056, 0.00583715))));
#ifdef ND_QUAD
    vec2 odd = mod(pixel, 2.0);
    float mine = gl_HelperInvocation || gone ? 0.0 : 1.0;
    float q = odd.x + 2.0 * odd.y;
#else
    const float mine = 1.0;
    const float q = 0.0;
#endif
    // Altin aci sarmali: her adimda `LANES` kez altin aci
#ifdef ND_QUAD
    const mat2 STEP = mat2(-0.9847135, -0.1741818, 0.1741818, -0.9847135);
    vec2 start = vec2(cos(turn + q * 2.3999632), sin(turn + q * 2.3999632));
#else
    const mat2 STEP = mat2(-0.7373688, 0.6754903, -0.6754903, -0.7373688);
    vec2 start = vec2(cos(turn), sin(turn));
#endif
    vec2 spin = start;
    float search = max(0.3, texel * 2.0) / blocks;
    vec2 seen = vec2(0.0);
    vec4 d;
    // Yakin haritada ayni yol daha cok doku pikselidir
    float looks = LANES == 1.0 && tile > 0.25 ? 6.0 : 4.0;
    for (float i = q; i < looks; i += LANES) {
        vec4 hit = shadow_four(s, spin * (sqrt((i + 0.5) / looks) * search), slope, tile, d);
        spin = STEP * spin;
        seen += vec2(dot(hit, vec4(0.25)), dot(hit, s.z - d) * 0.25);
    }
    vec3 sum = quad_mean(vec3(seen, LANES == 1.0 ? looks : 1.0) * mine);
    if (sum.x <= 0.0) return vec2(1.0, 0.0);
    float gap = max(sum.y / sum.x, 0.0) * 2.0 * Shadow.w;
    if (sum.x >= sum.z) return vec2(0.0, gap);
    float width = clamp(gap * 0.010, texel * 1.5, max(0.25, texel * 1.5)) / blocks;
    // Dortlu okuma kenari yarim piksel genisletir: sarmal o kadar daralir
    width = sqrt(width * width - Shadow.x * Shadow.x);
    // Keskin kenar birkac doku pikselidir, genis kenar kumlanmasin diye cok okunur
    float wide = width / Shadow.x;
    float each = ceil(clamp(wide * 2.0, Shadow.z * 0.17, Shadow.z * 0.67) / LANES);
    float open = 0.0;
    spin = start;
    for (float i = 0.0; i < each; i++) {
        open += dot(vec4(1.0) - shadow_four(s, spin * (sqrt((i * LANES + q + 0.5) / (each * LANES)) * width), slope, tile, d), vec4(0.25));
        spin = STEP * spin;
    }
    vec3 all = quad_mean(vec3(open / each, 1.0, 0.0) * mine);
    return vec2(all.x / all.y, gap);
}
#else
// Dort piksel ayni yoldan gitsin diye (`ND_QUAD`); burada her piksel kendi yolunda
vec3 quad_mean(vec3 v) { return v; }

// Bir haritadan golge. `s`: haritadaki yer (0..1), `radius`: haritanin
// yaricapi (blok), `tile`: ikili dokunun hangi yarisi, `lift`: `soft_shadow`. x: isik goruyor mu
// (0..1), y: isigin girdigi yuzeyden bu yana blok
vec2 map_shadow(vec3 s, vec3 nl, float ndl, float radius, float tile, float lift) {
    float blocks = 2.0 * radius;
    float texel = Shadow.x * blocks;
    // Duz yuzeyin haritadaki egimi: genis ornekleme yuzeyi kendine golgelemez
    vec2 slope = ndl > 0.0 ? nl.xy / max(nl.z, 0.12) * (radius / Shadow.w) : vec2(0.0);
    if (lift > 0.0) slope *= smoothstep(0.0, 0.1, ndl);
    float bias = 0.03 / Shadow.w;
    float turn = 6.28318 * fract(52.9829189 * fract(dot(gl_FragCoord.xy, vec2(0.06711056, 0.00583715))));
    // Golgeyi dusuren yuzeyin uzakligi: uzaktaysa golge kenari biraz genisler
    float found = 0.0;
    float depth = 0.0;
    float search = max(0.3, texel * 2.0) / blocks;
    // Altin aci sarmali: her adimda ayni donus (piksel basina onlarca sin/cos yerine)
    const mat2 GOLDEN = mat2(-0.7373688, 0.6754903, -0.6754903, -0.7373688);
    vec2 start = vec2(cos(turn), sin(turn));
    vec2 spin = start;
    for (int i = 0; i < 8; i++) {
        vec2 o = spin * (sqrt((float(i) + 0.5) / 8.0) * search);
        spin = GOLDEN * spin;
        float d = FLAT_SAMPLE(ShadowMap, vec2((s.x + o.x) * 0.5 + tile, s.y + o.y)).r;
        if (d < s.z + dot(o, slope) - bias) {
            found += 1.0;
            depth += d;
        }
    }
    if (found < 0.5) return vec2(1.0, 0.0);
    float gap = max(s.z - depth / found, 0.0) * 2.0 * Shadow.w;
    // Cevresi butunuyle kapali: asagidaki daha dar ornekleme de kapali bulurdu
    if (found > 7.5) return vec2(0.0, gap);
    float width = clamp(gap * 0.010, texel * 1.5, max(0.25, texel * 1.5)) / blocks;
    float open = 0.0;
    spin = start;
    for (int i = 0; i < 24; i++) {
        if (float(i) >= Shadow.z) break;
        vec2 o = spin * (sqrt((float(i) + 0.5) / Shadow.z) * width);
        spin = GOLDEN * spin;
        open += step(s.z + dot(o, slope) - bias, FLAT_SAMPLE(ShadowMap, vec2((s.x + o.x) * 0.5 + tile, s.y + o.y)).r);
    }
    return vec2(open / Shadow.z, gap);
}
#endif

// x, y: `map_shadow`; z: haritanin kenarina yakinlik (1 = harita yok).
// `lift`: yer, yuzun bu kadar blok onunden olculur
vec3 soft_shadow(vec3 n, float ndl, float lift) {
    vec3 far = (ShadowMat * vec4(wpos, 1.0)).xyz;
    vec3 nf = (ShadowMat * vec4(n, 0.0)).xyz;
    vec3 nl = nf * vec3(Shadow.y, Shadow.y, -Shadow.w);
    float texel = Shadow.x * 2.0;
    vec3 near = vec3(far.xy * Near.x + Near.yz, far.z) + nf * vec3(Near.x, Near.x, 1.0) * (texel * Near.w * 0.7 + lift);
    far += nf * (texel * Shadow.y * 0.7 + lift);
    vec2 ne = abs(near.xy);
    vec2 fe = abs(far.xy);
    vec2 use = quad_mean(vec3(smoothstep(0.86, 0.96, max(ne.x, ne.y)), smoothstep(0.86, 0.98, max(fe.x, fe.y)), 0.0)).xy;
    float leave = use.x;
    vec2 close = vec2(1.0, 0.0);
    if (leave < 1.0) {
        close = map_shadow(near * 0.5 + 0.5, nl, ndl, Near.w, 0.5, lift);
        if (leave <= 0.0) return vec3(close, 0.0);
    }
    float edge = use.y;
    if (edge >= 1.0) return vec3(1.0, 0.0, 1.0);
    vec2 wide = map_shadow(far * 0.5 + 0.5, nl, ndl, Shadow.y, 0.0, lift);
    return vec3(mix(close, wide, leave), edge);
}

// Bulutun altinda kalan yere gelen dogrudan isik (1 = bulut yok).
// Ayni formul: app/sky.rs cloud_cover
float cloud_light() {
    if (Cloud.w <= 0.0 || wpos.y >= Eye.w) return 1.0;
    highp vec2 t = (wpos.xz + Sun.xz * ((Eye.w - wpos.y) / max(Sun.y, 0.05)) - Cloud.xy) * Cloud.z - 0.5;
    highp vec2 i = floor(t);
    vec2 f = smoothstep(0.15, 0.85, t - i);
    return 1.0 - Cloud.w * FLAT_SAMPLE(Clouds, (i + f + 0.5) / 128.0).r;
}

// Bitkinin ince yuzleri yerin isigini alir: iki yani da, her yonde ayni parlar
vec3 face_normal() {
    if (lit.w > 2.5) return vec3(0.0, 1.0, 0.0);
    // Tam yandan gorunen yuzde carpim sifir olabilir: sifira bolunmesin
    highp vec3 n = cross(dFdx(wpos), dFdy(wpos));
    n /= max(length(n), 1e-12);
    return dot(n, Eye.xyz - wpos) < 0.0 ? -n : n;
}

// Isinin gordugu gokyuzu (daytime::sky_color_at'in ozeti), Gunes ve bulutlar
// (silik: parlak kareleri suyun desenini bozmasin)
vec3 sky_seen(vec3 p, vec3 d) {
    float side = dot(d.xz, normalize(Sun.xz + 0.0001)) * 0.5 + 0.5;
    vec3 c = mix(mix(SkyFar.rgb, SkySun.rgb, side), SkyTop.rgb, pow(clamp(d.y, 0.0, 1.0), 0.55));
    c += SunColor.rgb * (pow(max(dot(d, Sun.xyz), 0.0), 500.0) * 1.2 * Sun.w);
    if (Cloud.z > 0.0 && d.y > 0.03) {
        highp vec2 t = (p.xz + d.xz * ((Eye.w - p.y) / d.y) - Cloud.xy) * Cloud.z;
        vec2 e = abs(t / 128.0 - 0.5);
        float there = 1.0 - smoothstep(0.35, 0.48, max(e.x, e.y));
        if (there > 0.0) c = mix(c, vec3(SkyFar.w), there * 0.22 * step(0.5, texture2D(Clouds, (floor(t) + 0.5) / 128.0).r));
    }
    return c;
}

// Isin izleme: bloktan bloga ilerler, ilk dolu blogun isikli rengi; yoksa
// gokyuzu. Bos hucre, icinde durdugu bos kupun enini tasir (voxels.rs `pack`):
// kup tek adimda gecilir, ugranan dolu blok degismez.
vec3 trace(vec3 p, vec3 d) {
    highp vec3 o = p + 0.5;
    highp vec3 cell = floor(o);
    vec3 s = vec3(d.x < 0.0 ? -1.0 : 1.0, d.y < 0.0 ? -1.0 : 1.0, d.z < 0.0 ? -1.0 : 1.0);
    vec3 dd = 1.0 / max(abs(d), vec3(0.0001));
    highp vec3 next = (s * (cell - o) + s * 0.5 + 0.5) * dd;
    // Hacimden ya da yansimanin sondugu uzakliktan (52 blok) cikana dek
    highp vec3 wall = mix(vec3(Eye.x - 52.0, 0.0, Eye.z - 52.0), vec3(Eye.x + 52.0, min(SkyTop.w - 0.5, 127.4), Eye.z + 52.0), step(0.0, s));
    highp vec3 ends = (wall + 0.5 - o) * s * dd;
    highp float end = min(ends.x, min(ends.y, ends.z));
    float size = 1.0;
    for (int i = 0; i < 96; i++) {
        // Kupten cikmadan her eksende atilabilen adim ve cikilan uzaklik
        vec3 at = mod(cell + vec3(Vox.z, 0.0, Vox.w), size);
        vec3 room = mix(at, size - 1.0 - at, step(0.0, s));
        highp vec3 leave = next + room * dd;
        vec3 m = leave.x < leave.y ? (leave.x < leave.z ? vec3(1.0, 0.0, 0.0) : vec3(0.0, 0.0, 1.0))
                                   : (leave.y < leave.z ? vec3(0.0, 1.0, 0.0) : vec3(0.0, 0.0, 1.0));
        highp float now = dot(leave, m);
        if (now >= end) break;
        vec3 steps = mix(clamp(ceil((now - next) / dd), vec3(0.0), room), room + 1.0, m);
        next += steps * dd;
        cell += steps * s;
        vec4 v = vox_color(cell, 0.0);
        if (v.a < 0.5) {
            size = floor(v.b * 255.0 + 0.5);
            continue;
        }
        // Uzaktaki blogun yansimasi gokyuzune karisir
        float close = vox_near(cell, Eye.xyz, 36.0, 52.0);
        vec3 front = cell - m * s;
        vec2 l = FLAT_SAMPLE(VoxLight, vox_uv(front, 0.0)).rg;
        float sky = l.r * Light.x;
        float blk = l.g * LightColor.a;
        float bright = Light.y + (1.0 - Light.y) * pow(max(sky, blk), Light.z);
        float face = m.y > 0.5 ? (s.y < 0.0 ? 1.0 : 0.5) : (m.x > 0.5 ? 0.8 : 0.65);
        vec3 lit = vec3(face);
        if (Sun.w > 0.0) {
            vec3 at = (ShadowMat * vec4(front, 1.0)).xyz * 0.5 + 0.5;
            vec2 e = abs(at.xy - 0.5);
            float vis = max(e.x, e.y) > 0.495 ? step(0.9, l.r)
                : step(at.z - 0.002, FLAT_SAMPLE(ShadowMap, vec2(at.x * 0.5, at.y)).r);
            lit = mix(lit, face * AMBIENT + SunColor.rgb * (DIRECT * vis * max(dot(-m * s, Sun.xyz), 0.0)), Sun.w * sky / max(sky + blk, 0.001));
        }
        vec3 warm = mix(vec3(1.0), LightColor.rgb, clamp((blk - sky) * 2.0, 0.0, 1.0));
        vec3 c = v.rgb * warm * bright * lit;
        return close < 1.0 ? mix(sky_seen(p, d), c, close) : c;
    }
    return sky_seen(p, d);
}

// `size`: desenin basa dondugu boy
float ring_noise(highp vec2 p, float size) {
    highp vec2 i = floor(p);
    vec2 f = p - i;
    f = f * f * (3.0 - 2.0 * f);
    highp vec4 n = mod(vec4(i, i + 1.0), size);
    highp vec4 h = fract(sin(vec4(dot(n.xy, vec2(12.9898, 78.233)), dot(n.zy, vec2(12.9898, 78.233)),
                                  dot(n.xw, vec2(12.9898, 78.233)), dot(n.zw, vec2(12.9898, 78.233)))) * 43758.5453);
    return mix(mix(h.x, h.y, f.x), mix(h.z, h.w, f.x), f.y);
}

// `ring_noise`, sayilari hazir dokudan (`NOISES`); `from`: oradaki yeri
float ready_noise(highp vec2 p, float size, vec2 from) {
    p = mod(p, size);
    highp vec2 i = floor(p);
    vec2 f = p - i;
    return FLAT_SAMPLE(Tone, (i + f * f * (3.0 - 2.0 * f) + from + 0.5) / 1024.0).r;
}
#define WIDE_WAVE(p) ready_noise(p, 288.0, vec2(0.0))
#define FINE_WAVE(p) ready_noise(p, 672.0, vec2(292.0, 0.0))

// Dalganin yuksekligi, `p` dunyadaki yer. Durgun suda yerinde kipirdar;
// akintida desen suyla ilerler (iki kopya halinde: biri basa donerken digeri
// gorunur), akis zayifladikca durgun hale karisir.
float water_height(highp vec2 p, float t) {
    vec2 sway = vec2(sin(t * 0.3), cos(t * 0.4)) * 0.7;
    float h = (WIDE_WAVE(p * 1.125 + sway) - 0.5) * 1.15 + (FINE_WAVE(p * 2.625 - sway.yx * 1.4) - 0.5) * 0.7;
    vec2 v = (EXACT_SAMPLE(Flow, (p + 0.5) / 256.0).rg - 128.0 / 255.0) * 4.0;
    float moving = smoothstep(0.04, 0.35, length(v));
    if (moving > 0.0) {
        // Kopyalar her yerde ayni anda degismesin
        float phase = t / 3.9269908 + ready_noise(p * 0.125, 32.0, vec2(52.0, 292.0));
        float a = fract(phase);
        highp vec2 pa = p - v * ((a - 0.5) * 3.9269908);
        highp vec2 pb = p - v * ((fract(phase + 0.5) - 0.5) * 3.9269908);
        float ha = WIDE_WAVE(pa * 1.125) * 1.15 + FINE_WAVE(pa * 2.625) * 0.6;
        float hb = WIDE_WAVE(pb * 1.125 + 31.0) * 1.15 + FINE_WAVE(pb * 2.625 + 57.0) * 0.6;
        h = mix(h, mix(ha, hb, abs(a - 0.5) * 2.0) - 0.875, moving);
    }
    float ring = 1.0 - smoothstep(22.0, 28.0, distance(p, Eye.xz + Wave.xy + 256.0 * floor((p - Eye.xz - Wave.xy) / 256.0 + 0.5)));
    if (ring > 0.0) h += (EXACT_SAMPLE(Ripple, (p + 0.5) / 64.0).b - 128.0 / 255.0) * (2.4 * ring);
    return h;
}

// Suyun yuzu: iri kare dalgalar (blok basina 8), saniyede 12 kare. xy: egim,
// z: uc kademeli, birbirine yakin ton (sade dursun). `fine`: karelerin secilebildigi yakinlik
vec3 water_waves(highp vec2 at, float fine) {
    vec2 slow = wave(wpos.xz).xz * 0.6;
    if (Wave.w < 0.5 || fine <= 0.0) return vec3(-slow, 1.0);
    highp vec2 p = (floor(at * 8.0) + 0.5) / 8.0;
    float t = floor(Wave.z * 12.0) / 12.0;
    float h = water_height(p, t);
    vec2 g = vec2(water_height(p + vec2(0.125, 0.0), t), water_height(p + vec2(0.0, 0.125), t)) - h;
    float level = floor(clamp(h * 0.62 + 0.5, 0.0, 0.999) * 3.0) / 2.0;
    return vec3(-slow - g * 0.05 * fine, mix(1.0, mix(0.94, 1.06, level), fine));
}

// En yakin engele uzaklik (blok; 1'den uzaksa 9). `mask`: cevredeki 8 hucre
// (world/water.rs AROUND), `f`: hucrenin icindeki yer
float obstacle_distance(float mask, vec2 f) {
    vec4 side = step(0.5, fract(floor(mask / vec4(1.0, 2.0, 4.0, 8.0)) * 0.5));
    vec4 corner = step(0.5, fract(floor(mask / vec4(16.0, 32.0, 64.0, 128.0)) * 0.5));
    vec2 g = 1.0 - f;
    vec4 a = mix(vec4(9.0), vec4(f.x, g.x, f.y, g.y), side);
    vec4 b = mix(vec4(9.0), vec4(length(f), length(vec2(g.x, f.y)), length(vec2(f.x, g.y)), length(g)), corner);
    a = min(a, b);
    return min(min(a.x, a.y), min(a.z, a.w));
}

// Engellerin ve kiyinin dibinden ayrilmayan kopuk; ince kirik halkalar
// halinde disari yayilip soner (0..1). Blok basina 16 kare
float water_foam(highp vec2 at, float fine) {
    highp vec2 c = (floor(at * 16.0) + 0.5) / 16.0;
    highp vec2 cell = floor(c + 0.5);
    float mask = floor(EXACT_SAMPLE(Flow, (cell + 0.5) / 256.0).b * 255.0 + 0.5);
    if (mask < 0.5) return 0.0;
    float o = obstacle_distance(mask, c + 0.5 - cell);
    float t = floor(Wave.z * 12.0) / 12.0;
    float n = ring_noise(c * 3.1875 + vec2(sin(t * 0.3), cos(t * 0.2)) * 0.8, 816.0);
    float edge = 0.07 + 0.13 * n + 0.025 * sin(t * 1.1 + (c.x * 81.0 + c.y * 122.0) * (6.2831853 / 256.0));
    float foam = step(o, edge) * 0.56;
    foam = max(foam, step(o, edge + 0.09) * step(0.62, ring_noise(floor(at * 16.0), 4096.0)) * 0.34);
    for (int i = 0; i < 2; i++) {
        float k = float(i);
        float q = fract(t / 6.2831853 + k * 0.5);
        float on = step(abs(o - 0.12 - q * 0.8 - (n - 0.5) * 0.16), 0.045) * step(0.34 + q * 0.35, ring_noise(c * 4.0 + k * 7.0, 1024.0));
        foam = max(foam, on * (1.0 - q) * 0.75 * fine);
    }
    return foam;
}

// Suyun yuzu: hafif dalgali ayna. Dik bakinca dibi, yatay bakinca yansimayi gosterir
vec4 water_mirror(vec4 water, vec2 tilt, float foam) {
    vec3 to = wpos - Eye.xyz;
    float far = length(to);
    vec3 n = normalize(vec3(tilt, 1.0).xzy);
    vec3 d = reflect(to / far, n);
    d = normalize(vec3(d.x, max(d.y, 0.01), d.z));
    float f = 0.04 + 0.96 * pow(1.0 - clamp(dot(-to / far, n), 0.0, 1.0), 5.0);
    // Kapali yerde (magara) gokyuzu yansimaz
    vec3 seen = trace(vec3(wpos.x, wpos.y, wpos.z), d) * mix(0.15, 1.0, smoothstep(0.1, 0.7, lit.y));
    // Kopuk yansitmaz
    f = clamp(f * 1.15, 0.0, 0.92) * (1.0 - foam);
    float a = water.a + (1.0 - water.a) * f;
    return vec4((water.rgb * water.a * (1.0 - f) + seen * f) / max(a, 0.001), a);
}

// Bakis isininin su icindeki yolu (blok): yuzeyden arkasindaki seye kadar
float water_path(float far) {
    if (Deep.z <= 0.0) return 3.0;
    // Gecisteki su hep dibi gorunmeyen uzak su gibidir: uzak suyun dibi yoktur
    if (FADE > 0.0) return 64.0;
    highp float d = texture2D(Behind, gl_FragCoord.xy * Deep.zw).r;
    highp float k = Deep.y - Deep.x;
    // Iki derinligin dogrusal uzakliklarinin orani
    return far * max((Deep.y - gl_FragCoord.z * k) / max(Deep.y - d * k, 0.000001) - 1.0, 0.0);
}

// Ustten bakis: yol uzadikca su koyulasir ve dibi orter
vec4 water_body(vec4 c, float path, float foam) {
    c.rgb *= mix(1.06, 0.78, 1.0 - exp(-0.35 * path));
    c.a = mix(1.0 - (1.0 - c.a * 0.68) * exp(-0.7 * path), 0.95, foam);
    return c;
}

// Alttan bakis: gokyuzu yalnizca tepedeki pencereden, dalgayla kirilarak ve
// los gorunur; yanlara dogru yuzey derin suyun rengini yansitir
vec4 water_ceiling(vec4 c, vec2 tilt) {
    vec3 d = normalize(wpos - Eye.xyz);
    float up = dot(d, normalize(vec3(tilt * 3.0, 1.0).xzy));
    float open = smoothstep(0.58, 0.82, up);
    c.rgb = c.rgb * mix(0.55, 1.35, open) + SunColor.rgb * (0.5 * Sun.w * open * pow(max(dot(d, Sun.xyz), 0.0), 24.0));
    c.a = mix(0.97, 0.84, open);
    return c;
}

// Ayni dokunun tekrari goze batmasin: blogun yerinden varyant, ayna ve
// ceyrek donus secilir. Doku yeri dunyadan gelir: birlestirilmis yuzler
// yeniden kurulunca secim degismez. xy: dokudaki yer (0..1), z: varyant,
// w: bloklar boyunca suren hafif ton farki (`toned`). `n`: yuzun yonu
vec4 varied_uv(vec3 n, highp vec3 pos, bool toned) {
    // wpos kameranin cevresine gore: Wave.xy dunyadaki yere cevirir (256'da
    // basa doner; asagidaki ton deseni de)
    highp vec3 p = pos + 0.5 + vec3(Wave.x, 0.0, Wave.y);
    highp vec3 b = mod(floor(p - n * 0.25), 256.0);
    highp vec2 at = abs(n.y) > 0.5 ? p.xz : vec2(p.x * n.z - p.z * n.x, -p.y);
    highp vec3 h = fract((b + n * 7.0) * vec3(0.1031, 0.1030, 0.0973));
    h += dot(h, h.yzx + 33.33);
    highp float pick = fract((h.x + h.y) * h.z) * 4.0;
    highp float turn = fract(pick) * 4.0;
    vec2 f = fract(at) - 0.5;
    if (cell.z > 1.5 && fract(turn) > 0.5) f.x = -f.x;
    if (cell.z > 2.5) {
        if (mod(floor(turn), 2.0) > 0.5) f = vec2(-f.y, f.x);
        if (turn >= 2.0) f = -f;
    }
    if (!toned) return vec4(clamp(f + 0.5, 0.0, 0.9999), floor(pick), 1.0);
    highp vec2 wide = floor(at * 16.0) / 16.0;
    float tone = ready_noise(wide * 0.1875 + b.y * 3.0 * abs(n.y), 48.0, vec2(0.0, 292.0)) * 0.65 + ready_noise(wide * 0.5625 + 40.0, 144.0, vec2(0.0, 344.0)) * 0.35;
    return vec4(clamp(f + 0.5, 0.0, 0.9999), floor(pick), 0.95 + 0.10 * tone);
}

// Blogun ustundeki suyun derinligi (blok; suda degilse 0)
float water_over() {
    return lit.w < -0.5 ? (1.0 - lit.y) * 15.0 : 0.0;
}

vec3 sunlight(vec3 albedo) {
    vec3 n = face_normal();
    vec4 around = cell_light(n);
    albedo *= around.rgb;
    float ndl = dot(n, Sun.xyz);
    float snow = lit.w > 1.5 && lit.w < 2.5 ? 1.0 : 0.0;
    // Kar: isik yuzeyin altinda dagilir, yuz donerken yumusak kararir
    float wrap = 0.45 * snow * SunColor.w;
    float direct = max((ndl + wrap) / (1.0 + wrap), 0.0);
    float share = Sun.w * around.a;
    bool wet = lit.w < -0.5;
    float vis = 0.0;
    // Dogrudan isik almayan yerde golge ve bulut sonucu degistirmez
    if (quad_mean(vec3(direct * share > 0.0 && (wet || lit.y > 0.0) ? 1.0 : 0.0)).x > 0.0) {
        // Isigin yalayip gectigi kar yuzu (oglen dogu ve bati) isigi yine icine alir;
        // haritada kendi golgesine bir girip bir cikar, blok blok yanip sonerdi
        float lift = snow * 0.45 * (1.0 - smoothstep(0.1, 0.35, abs(ndl)));
        vec3 sh = soft_shadow(n, ndl, lift);
        // Harita disinda (uzak): acik gokyuzu goren yer aydinlik
        vis = mix(sh.x, wet ? 1.0 : smoothstep(0.8, 1.0, lit.y), sh.z) * smoothstep(0.0, 0.25, lit.y) * cloud_light();
        if (wet) {
            // Su isigi dagitir: derinde golge secilmez, dogrudan isik soner
            float deep = water_over();
            vis = mix(vis, 0.6, 1.0 - exp(-0.30 * deep)) * exp(-0.12 * deep);
        }
    }
    vec3 light = mix(vec3(lit.x), lit.x * AMBIENT + SunColor.rgb * (DIRECT * vis * direct), share);
    return albedo * light;
}
#endif

void main() {
#undef lit
    lit_safe = vec4(clamp(lit.xyz, 0.0, 1.0), lit.w);
#define lit lit_safe
#ifdef ND_WATER
    // Gecisteki dip cizilmez: ustundeki uzak su onu gorup saydamlasir, arkasindaki
    // gokyuzu sizar
    if (FADE > 0.0 && lit.w < -0.5) discard;
#endif
    // Birlestirilmis (greedy) yuzlerde doku tekrar etsin: atlas icinde fract.
    // Her doku pikselinin tam ortasi okunur: butun pikseller esit genislikte
    // (eskiden kenardaki pikseller yarim cizilir, desen blok sinirinda bozulurdu)
    // Bitkide tekrar yok: MSAA'da kenar pikseli dokunun disina tasip basa
    // sarar, otun dibi tepesinde havada kesik koyu bir cizgi olurdu
#ifdef ND_COARSE
    // Isik ekran pikseli basina bir kez, doku eskisi gibi dort yerden
    vec3 across = floor(face_normal() + 0.5);
    vec4 mean = vec4(0.0);
    float tone = 1.0;
    for (int i = 0; i < 4; i++) {
    vec2 corner = vec2(float(i & 1), float(i >> 1)) * 0.5 - 0.25;
    vec4 at = vec4(fract(uv + dFdx(uv) * corner.x + dFdy(uv) * corner.y), 0.0, 1.0);
    if (cell.z > 0.5) {
        at = varied_uv(across, wpos + dFdx(wpos) * corner.x + dFdy(wpos) * corner.y, i == 0);
        if (i == 0) tone = at.w;
    }
#else
#ifdef ND_SOLID
    vec4 at = vec4(fract(uv), 0.0, 1.0);
#else
    vec4 at = vec4(lit.w > 2.5 ? clamp(uv, 0.0, 0.9999) : fract(uv), 0.0, 1.0);
#endif
#ifdef ND_DERIV
    if (cell.z > 0.5) at = varied_uv(floor(face_normal() + 0.5), wpos, true);
#endif
#endif
    highp vec2 t = (floor(at.xy * (0.5 / Inset.x)) + 0.5) * (2.0 * Inset.x);
    // MIPMAP (Dev-A): ATLAS_SAMPLE seviyeyi fract'siz UV'den secer (dikis
    // olmasin); tanimi atlas.rs chunk_shader_sources'ta (GLSL surumune gore).
    // Inset.z / Inset.w: mipmap'li atlasta doku yuvanin ortasinda (bkz.
    // BlockAtlas::shader_inset; mipmap kapaliyken 1 ve 0, eskisiyle ayni).
    gl_FragColor = ATLAS_SAMPLE(Texture, cell.xy + (Inset.w + t * Inset.z + vec2(at.z, 0.0)) * Inset.y,
        uv * (Inset.z * Inset.y * PIXEL));
#ifdef ND_COARSE
    mean += gl_FragColor * 0.25;
    }
    gl_FragColor = vec4(mean.rgb * tone, mean.a);
#else
    gl_FragColor.rgb *= at.w;
#endif
#ifndef ND_SOLID
    // Cam gibi delikli dokular: saydam pikseller cizilmez (su gecisinde 0)
    gone = gl_FragColor.a < Light.w;
#ifdef ND_QUAD
    // Dordu de bos degilse komsulari golgeyi paylassin diye sonda atilir
    if (quad_mean(vec3(gone ? 0.0 : 1.0)).x <= 0.0) discard;
#else
    if (gone) discard;
#endif
#endif
#ifdef ND_DERIV
#ifdef ND_WATER
    // Suyun ust yuzu (su gecisinde Light.w 0): pikselli dalga ve kopuk
    bool top = Light.w < 0.25 && lit.x > 0.95;
    vec2 tilt = vec2(0.0);
    float foam = 0.0;
    if (top) {
        float far = distance(wpos, Eye.xyz);
        // Bir ekran pikseline sigan su karesi: uzakta desen titremeden silinir
        highp vec2 wide = max(abs(dFdx(wpos.xz)), abs(dFdy(wpos.xz))) * (8.0 * PIXEL);
        float fine = 1.0 - smoothstep(1.0, 4.0, max(wide.x, wide.y));
        highp vec2 at = mod(wpos.xz + Wave.xy, 256.0);
        vec3 waves = water_waves(at, fine);
        tilt = waves.xy / (1.0 + far * 0.02);
        gl_FragColor.rgb *= waves.z;
        if (Wave.w > 0.5) {
            foam = water_foam(at, fine) * (1.0 - smoothstep(60.0, 84.0, far));
            gl_FragColor = mix(gl_FragColor, vec4(0.80, 0.91, 0.95, 0.92), foam);
        }
    }
#endif
    if (lit.w < -0.5) gl_FragColor.rgb *= exp(-water_over() * vec3(0.10, 0.03, 0.0));
    if (Sun.w + SunColor.w > 0.0) {
        gl_FragColor.rgb = sunlight(gl_FragColor.rgb);
    } else {
        gl_FragColor.rgb *= cell_light(face_normal()).rgb * lit.x;
    }
#ifdef ND_WATER
    if (Light.w < 0.25) {
        if (Eye.y > wpos.y || !top) {
            gl_FragColor = water_body(gl_FragColor, water_path(distance(wpos, Eye.xyz)), foam);
            if (top && SkySun.w > 0.5) gl_FragColor = water_mirror(gl_FragColor, tilt, foam);
        } else {
            gl_FragColor = water_ceiling(gl_FragColor, tilt);
        }
    }
#endif
#else
    gl_FragColor.rgb *= cell_light(vec3(0.0)).rgb * lit.x;
#endif
    // 2'den parlagi alevdir (postfx.rs bloom); arazi oraya cikmaz
    gl_FragColor.rgb = min(gl_FragColor.rgb, 1.9);
#if (defined(ND_QUAD) || defined(ND_COARSE)) && !defined(ND_WATER)
    gl_FragColor.rgb = dither(gl_FragColor.rgb, 1.0);
#endif
#ifdef ND_WATER
    if (FADE > 0.0) gl_FragColor.a = (Light.w < 0.25 ? gl_FragColor.a : 1.0) * FADE;
#endif
#if defined(ND_QUAD) && !defined(ND_SOLID)
    if (gone) discard;
#endif
}"#;

/// Golge haritasi: ayni vertex cozumu, sadece derinlik. Dokuya yalnizca
/// delikli bloklar (cam) bakar; otekiler (`ND_SOLID`) renk de yazmaz.
const SHADOW_VERTEX: &str = r#"#version 100
ND_AT(0) attribute vec4 position;
ND_AT(1) attribute vec4 light;
varying highp vec2 uv;
varying highp vec2 cell;
uniform mat4 Projection;
uniform vec4 Origin;
uniform vec4 Inset;
//FINE
void main() {
    vec4 hi = floor(position * (1.0 / 2048.0));
    gl_Position = Projection * vec4(PLACE + (position.xyz - hi.xyz * 2048.0) * 0.5 + fine_pos(hi.x, light.w), 1.0);
#ifndef ND_SOLID
    float v8 = floor(position.w * (1.0 / 256.0));
    uv = (vec2(position.w - v8 * 256.0, v8) - 128.0) * uv_unit(hi.x);
    cell = hi.yz * Inset.y;
#endif
}"#;

const SHADOW_FRAGMENT: &str = r#"#version 100
precision highp float;
varying highp vec2 uv;
varying highp vec2 cell;
uniform sampler2D Texture;
uniform vec4 Inset;
void main() {
#ifndef ND_SOLID
    vec2 t = fract(uv) * (1.0 - 2.0 * Inset.x) + Inset.x;
    if (texture2D(Texture, cell + (Inset.w + t * Inset.z) * Inset.y).a < 0.5) discard;
#endif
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
    sky_top: Vec4,
    vox: Vec4,
    wave: Vec4,
    deep: Vec4,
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
    /// Gunes'in yatay yonu (gece de)
    pub side: Vec3,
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

/// `ChunkRenderer::draw`in cizdigi katman
#[derive(Clone, Copy)]
pub enum ChunkPass {
    Opaque,
    /// Delikli dokular ve bitkiler: saydam pikseli atilir
    Cut,
    /// Detay gecisindeki mesh'ler: opak olanlarin ustune yari saydam
    Fading,
    /// Su: arkasindaki sahnenin derinligi (yoksa sabit saydamlik), kameranin
    /// yakin ve uzak duzlemi
    Water { behind: Option<miniquad::TextureId>, near: f32, far: f32 },
}

/// Chunk mesh'lerini kendi pipeline'i ile, macroquad'in toplu cizicisini
/// atlayarak dogrudan sahne hedefine cizer.
///
/// Ayni shader uc kez derlenir: opak yuzlerde piksel atma (`discard`) ve su
/// hesabi hic bulunmaz; ekran karti arkada kalani boyamadan eler.
pub struct ChunkRenderer {
    opaque: Program,
    /// `opaque`, `cut` ve `water`, sahne ekranin iki katiyken (`halves`): bkz. quad_shader_sources
    quad: Option<[(Program, bool); 3]>,
    pub halves: bool,
    cut: Program,
    /// Su ve detay gecisi: seffaf ama derinlik yazar: ortam golgesi, sis ve isik
    /// huzmeleri dibin degil su yuzunun derinligini gorur
    water: Program,
    /// Golge haritasina cizim: dolu bloklar ve delikli bloklar (derlenmezse golge yok)
    shadow: Option<(Program, Program)>,
    /// MIPMAP (Dev-A): shader seviyeyi surekli UV'den secebiliyor mu
    pub mip_ok: bool,
    /// Mesh'ler ortak havuzda (pool.rs): doku baglarken miniquad'in istedigi
    /// bos indeks tamponu. None: her mesh kendi tamponuyla cizilir
    pooled: Option<miniquad::BufferId>,
    tone: miniquad::TextureId,
}

#[derive(Clone, Copy)]
struct Program {
    pipeline: miniquad::Pipeline,
    /// Shader'daki `Origin` uniform'unun yeri: mesh basina sadece o yuklenir
    /// (-1: bulunamadi, butun uniform'lar yuklenir)
    origin: i32,
}

impl Program {
    fn new(ctx: &mut dyn miniquad::RenderingBackend, shader: miniquad::ShaderId, attributes: &[miniquad::VertexAttribute], params: miniquad::PipelineParams) -> Self {
        let pipeline = ctx.new_pipeline(&[miniquad::BufferLayout::default()], attributes, shader, params);
        ctx.apply_pipeline(&pipeline);
        let mut program = 0i32;
        let mut origin = -1;
        if matches!(ctx.info().backend, miniquad::Backend::OpenGl) {
            unsafe {
                use miniquad::gl::*;
                glGetIntegerv(GL_CURRENT_PROGRAM, &mut program);
                if program > 0 {
                    origin = glGetUniformLocation(program as u32, c"Origin".as_ptr() as *const _);
                    let places = glGetUniformLocation(program as u32, c"Places".as_ptr() as *const _);
                    if places >= 0 {
                        glUniform1i(places, pool::PLACES_UNIT as i32);
                    }
                }
            }
        }
        Program { pipeline, origin }
    }

    /// Bagli programa `Origin`i yukler; yeri bilinmiyorsa false
    fn place(&self, v: Vec4) -> bool {
        if self.origin >= 0 {
            unsafe { miniquad::gl::glUniform4f(self.origin, v.x, v.y, v.z, v.w) };
        }
        self.origin >= 0
    }
}

/// Arka arkaya gelen araliklari birlestirir: (baslangic, uzunluk)
fn joined<'a>(ranges: impl Iterator<Item = &'a DrawRange>, mut each: impl FnMut(u32, u32)) {
    let mut run: Option<(u32, u32)> = None;
    for r in ranges {
        match &mut run {
            Some((start, count)) if *start + *count == r.start => *count += r.count,
            _ => {
                if let Some((start, count)) = run.replace((r.start, r.count)) {
                    each(start, count);
                }
            }
        }
    }
    if let Some((start, count)) = run {
        each(start, count);
    }
}

/// `Tone` dokusundaki (1024 x 1024) rastgele kareler: yeri (x, y) ve basa
/// dondugu boy. Su dalgasi (ilk iki, akinti) ve doku tonu (48, 144) okur.
const NOISES: [(usize, usize, usize); 5] = [(0, 0, 288), (292, 0, 672), (0, 292, 48), (52, 292, 32), (0, 344, 144)];

/// Son sutun ve satir ilkinin aynisi: dogrusal okuma kenarda da dogru
fn noise_pixels() -> Vec<u8> {
    let mut pixels = vec![0; 1024 * 1024 * 4];
    for (left, top, size) in NOISES {
        for (x, y) in (0..=size).flat_map(|y| (0..=size).map(move |x| (x, y))) {
            let h = (((x % size) as f64 * 12.9898 + (y % size) as f64 * 78.233).sin() * 43758.5453).rem_euclid(1.0);
            pixels[((top + y) * 1024 + left + x) * 4..][..4].fill((h * 255.0).round() as u8);
        }
    }
    pixels
}

impl ChunkRenderer {
    pub fn new() -> Self {
        if pool::start() {
            match Self::build(true) {
                Ok(r) => return r,
                Err(e) => eprintln!("Arazi havuzu kapali: {e}"),
            }
            pool::stop();
        }
        Self::build(false).unwrap_or_else(|e| panic!("chunk shader derlenemedi: {e}"))
    }

    fn build(pooled: bool) -> Result<Self, String> {
        use miniquad::*;
        let ctx = unsafe { get_internal_gl() }.quad_context;
        // MIPMAP (Dev-A): GLSL surumune gore aday shader'lar (atlas.rs);
        // hicbiri turev desteklemezse mipmap kapali kalir (mip_ok = false).
        let meta = || ShaderMeta {
            images: ["Texture", "ShadowMap", "Clouds", "VoxColor", "VoxLight", "Flow", "Ripple", "Behind", "Tone"].map(String::from).to_vec(),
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
                    UniformDesc::new("SkyTop", UniformType::Float4),
                    UniformDesc::new("Vox", UniformType::Float4),
                    UniformDesc::new("Wave", UniformType::Float4),
                    UniformDesc::new("Deep", UniformType::Float4),
                ],
            },
        };
        let mut compile = |kind: &str| {
            new_chunk_shader(ctx, &terrain_source(CHUNK_VERTEX, pooled, kind), &terrain_source(CHUNK_FRAGMENT, pooled, kind), meta)
        };
        let (full, mip_ok) = compile("ND_WATER").map_err(|e| e.to_string())?;
        // Sadelesmis hali derlenmezse genel hali ayni seyi cizer
        let mut lighter = |kind: &str| match compile(kind) {
            Ok((shader, mip)) if mip == mip_ok => shader,
            Ok(_) => full,
            Err(e) => {
                eprintln!("{kind} shader'i derlenemedi: {e}");
                full
            }
        };
        let (solid, cut) = (lighter("ND_SOLID"), lighter("ND_CUT"));
        // Delikli doku kaba boyanmaz: deligin kenari ekran pikselinden incedir
        let mut shared = |kind: &str| {
            let coarse = kind != "ND_CUT" && rate::available();
            let [v, f] = quad_shader_sources(&ctx.info().glsl_support, &terrain_source(CHUNK_VERTEX, pooled, kind), &terrain_source(CHUNK_FRAGMENT, pooled, kind), coarse)?;
            let shader = ctx.new_shader(ShaderSource::Glsl { vertex: &v, fragment: &f }, meta()).map_err(|e| eprintln!("Paylasimli golge kapali ({kind}): {e}")).ok()?;
            Some((shader, coarse))
        };
        let quad = if solid != full { shared("ND_SOLID").zip(shared("ND_CUT")).zip(shared("ND_WATER")) } else { None };
        // [World-RAM] ChunkVertex ile ayni boyut (8 bayt)
        let attributes = [
            VertexAttribute::new("position", VertexFormat::Short4),
            VertexAttribute::new("light", VertexFormat::Byte4),
        ];
        // Havuzun nitelikleri kendi VAO'sundadir
        let attributes = if pooled { &attributes[..0] } else { &attributes[..] };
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
        let mut shadow_shader = |kind: &str| {
            new_chunk_shader(ctx, &terrain_source(SHADOW_VERTEX, pooled, kind), &terrain_source(SHADOW_FRAGMENT, pooled, kind), || ShaderMeta {
                images: vec!["Texture".to_string()],
                uniforms: UniformBlockLayout {
                    uniforms: vec![
                        UniformDesc::new("Projection", UniformType::Mat4),
                        UniformDesc::new("Origin", UniformType::Float4),
                        UniformDesc::new("Inset", UniformType::Float4),
                    ],
                },
            })
            .map_err(|e| eprintln!("Golge shader'i derlenemedi: {e}"))
            .ok()
        };
        let shadow_shaders = shadow_shader("ND_SOLID").zip(shadow_shader("ND_CUT"));
        let shadow = shadow_shaders.map(|((solid, _), (cut, _))| {
            let hidden = PipelineParams { color_write: (false, false, false, false), ..opaque_params };
            (Program::new(ctx, solid, attributes, hidden), Program::new(ctx, cut, attributes, opaque_params))
        });
        let water_params = PipelineParams { color_blend: blend, ..opaque_params };
        let water = Program::new(ctx, full, attributes, water_params);
        let cut = Program::new(ctx, cut, attributes, opaque_params);
        let quad = quad.map(|((solid, cut), water)| {
            [(solid, opaque_params), (cut, opaque_params), (water, water_params)].map(|((shader, coarse), params)| (Program::new(ctx, shader, attributes, params), coarse))
        });
        // Sonuncusu renk yazar: renk yazmayan hat bagli kalsa ilk temizlik bosa giderdi
        let opaque = Program::new(ctx, solid, attributes, opaque_params);
        let ctx = unsafe { get_internal_gl() }.quad_context;
        let pooled = pooled.then(|| ctx.new_buffer(BufferType::IndexBuffer, BufferUsage::Immutable, BufferSource::slice(&[0u16; 3])));
        let tone = ctx.new_texture_from_data_and_format(
            &noise_pixels(),
            TextureParams { width: 1024, height: 1024, min_filter: FilterMode::Linear, mag_filter: FilterMode::Linear, ..Default::default() },
        );
        Ok(ChunkRenderer {
            opaque,
            quad,
            halves: false,
            cut,
            water,
            shadow,
            mip_ok,
            pooled,
            tone,
        })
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
        let Some((solid, cut)) = &self.shadow else {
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
        // Bitkiler, ince yapraklar ve su golge dusurmez. Isiga arkasi donuk yuzler
        // de cizilir: tam detayin bittigi yerde chunk'in o yani aciktir, golgeyi
        // yalnizca onlar tutar.
        let faces = |r: &&DrawRange, holed: bool| r.dir < crate::world::PLANT_DIR && r.cut == holed;
        // Son hat renk yazar: yazmayan bagli kalsa sonraki temizlik bosa giderdi
        for (program, holed) in [(solid, false), (cut, true)] {
            ctx.apply_pipeline(&program.pipeline);
            let uniforms = |origin: Vec4| ShadowUniforms { projection: matrix, origin, inset: atlas.shader_inset() };
            if let Some(anchor) = self.pooled {
                let mut batch = pool::Batch::default();
                for mesh in meshes.iter().filter(|m| !holed || m.cut) {
                    if let Some(first) = mesh.pooled {
                        joined(mesh.opaque.iter().filter(|r| faces(r, holed)), |start, count| batch.range(first, start, count, None));
                    }
                }
                ctx.apply_bindings_from_slice(&[], anchor, &[tex]);
                ctx.apply_uniforms(miniquad::UniformsSource::table(&uniforms((-rel).extend(0.0))));
                batch.draw(|_, _| {});
                continue;
            }
            for mesh in meshes.iter().filter(|m| !holed || m.cut) {
                let Some(buffers) = mesh.buffers else {
                    continue;
                };
                ctx.apply_bindings_from_slice(&[buffers.0], buffers.1, &[tex]);
                ctx.apply_uniforms(miniquad::UniformsSource::table(&uniforms((Vec3::from(mesh.origin) - rel).extend(0.0))));
                joined(mesh.opaque.iter().filter(|r| faces(r, holed)), |start, count| ctx.draw(start as i32, count as i32, 1));
            }
        }
        ctx.end_render_pass();
    }

    /// Mesh'leri sahne hedefine hemen cizer. `view_proj` cizim kokune
    /// (`rel`) gore kameradir: mesh kokleri `rel` cikarilarak yuklenir, boylece
    /// uzak koordinatlarda (100 bin, milyon) da GPU kucuk sayilarla calisir
    /// (32 bit kayan noktada titreme / ic ice gecme olmaz). `clear_background`'dan SONRA,
    /// opak katman macroquad ile cizilen diger 3B seylerden (esyalar, oyuncular)
    /// ONCE, su onlardan SONRA cagrilmali: suyun icindekileri su orter.
    pub fn draw(
        &self,
        pass: Option<miniquad::RenderPass>,
        size: (u32, u32),
        view_proj: Mat4,
        rel: Vec3,
        atlas: &BlockAtlas,
        items: Pieces,
        layer: ChunkPass,
        light: &SceneLight,
        shadow: &ShadowFrame,
        eye: Vec3,
        probe: &mut Probe,
    ) -> pool::Batch {
        let mut kept = pool::Batch::default();
        if items.is_empty() {
            return kept;
        }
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
            sky_top: light.mirror.map_or(Vec4::ZERO, |m| m.sky.top.extend(m.voxels.top)),
            vox: light.mirror.map_or(Vec4::ZERO, |m| m.voxels.vox),
            // xy su kapaliyken de dolu: bloklarin dokusu dunyadaki yerden secilir
            wave: {
                let k = |v: f32| v.rem_euclid(crate::world::water::FIELD as f32);
                let (time, on) = light.water.map_or((0.0, 0.0), |w| (w.time, 1.0));
                vec4(k(rel.x), k(rel.z), time, on)
            },
            deep: Vec4::ZERO,
        };
        // Shader yani isigin yonunden bulur: gece o yon Ay'dir, renkler degisir
        if light.mirror.is_some_and(|m| m.sky.side.dot(light.sky.dir) < 0.0) {
            let (sun, far) = (uniforms.sky_sun, uniforms.sky_far);
            uniforms.sky_sun = far.truncate().extend(sun.w);
            uniforms.sky_far = sun.truncate().extend(far.w);
        }
        let tex = atlas.texture.raw_miniquad_id();
        let clouds = light.clouds.texture.unwrap_or(shadow.texture);
        let (vox_color, vox_light) = light.mirror.map_or((shadow.texture, shadow.texture), |m| (m.voxels.color, m.voxels.light));
        let (flow, ripple) = light.water.map_or((shadow.texture, shadow.texture), |w| (w.flow, w.ripple));
        let quad = self.quad.as_ref().filter(|_| self.halves);
        // Saydamlik kesmesi: opakta delikli doku (cam), suda yok
        let (kind, behind) = match layer {
            ChunkPass::Opaque => (0, None),
            ChunkPass::Cut => (1, None),
            // Suyun hatti: karistirir ve derinlik yazar
            ChunkPass::Fading => (2, None),
            ChunkPass::Water { behind, near, far } => {
                uniforms.light.w = 0.0;
                if behind.is_some() {
                    uniforms.deep = vec4(near, far, 1.0 / size.0.max(1) as f32, 1.0 / size.1.max(1) as f32);
                }
                (2, behind)
            }
        };
        let (program, coarse) = match quad {
            Some(q) if !matches!(layer, ChunkPass::Fading) => (&q[kind].0, q[kind].1),
            _ => ([&self.opaque, &self.cut, &self.water][kind], false),
        };
        let _rate = coarse.then(rate::Coarse::start);
        let behind = behind.unwrap_or(shadow.texture);
        ctx.apply_pipeline(&program.pipeline);
        ctx.apply_uniforms(miniquad::UniformsSource::table(&uniforms));
        let images = [tex, shadow.texture, clouds, vox_color, vox_light, flow, ripple, behind, self.tone];
        if let Some(anchor) = self.pooled {
            ctx.apply_bindings_from_slice(&[], anchor, &images);
            let items = match items {
                Pieces::Fresh(items) => items,
                Pieces::Kept(batch) => {
                    if !program.place((-rel).extend(0.0)) {
                        uniforms.origin = (-rel).extend(0.0);
                        ctx.apply_uniforms(miniquad::UniformsSource::table(&uniforms));
                    }
                    batch.draw(|_, _| {});
                    ctx.end_render_pass();
                    return kept;
                }
            };
            // Gecis orani uniform: ayni orandakiler tek cagrida
            let mut done = 0;
            for group in items.chunk_by(|a, b| a.fade == b.fade) {
                let mut batch = pool::Batch::default();
                for (i, item) in group.iter().enumerate() {
                    if let Some(first) = item.mesh.pooled {
                        batch.range(first, item.start, item.count, item.probe.then_some(done + i));
                    }
                }
                done += group.len();
                if !program.place((-rel).extend(group[0].fade)) {
                    uniforms.origin = (-rel).extend(group[0].fade);
                    ctx.apply_uniforms(miniquad::UniformsSource::table(&uniforms));
                }
                batch.draw(|i, begins| if begins { probe.start(&items[i]) } else { probe.end() });
                kept = batch.kept();
            }
            ctx.end_render_pass();
            return kept;
        }
        // Ayni mesh'in araliklari arka arkaya: tampon sadece degisince baglanir.
        // NOT: mesh basina kendi VAO'su (glBindVertexArray) denendi; NVIDIA
        // surucusunde attribute'lari yeniden baglamaktan YAVAS cikti.
        let Pieces::Fresh(mut rest) = items else {
            ctx.end_render_pass();
            return kept;
        };
        while let Some(first) = rest.first() {
            // Ayni mesh'in arka arkaya gelen araliklari bir grup
            let n = rest.iter().take_while(|i| std::ptr::eq(i.mesh, first.mesh)).count();
            let (group, tail) = rest.split_at(n);
            rest = tail;
            let Some(buffers) = first.mesh.buffers else {
                continue;
            };
            ctx.apply_bindings_from_slice(&[buffers.0], buffers.1, &images);
            // [World-RAM] vertex konumlari mesh kokune gore
            // Kokler tam sayi (16'nin katlari), `rel` de tam sayi: fark kayipsiz
            let o = (Vec3::from(first.mesh.origin) - rel).extend(first.fade);
            // Ayni program bagli: sadece Origin yuklenir (matris ve Inset degismez)
            if !program.place(o) {
                uniforms.origin = o;
                ctx.apply_uniforms(miniquad::UniformsSource::table(&uniforms));
            }
            // NOT: glMultiDrawElements (grup basina tek cagri) denendi; NVIDIA'da
            // islemci suresi azalmadi, sadece bekleme yer degistirdi.
            for item in group {
                if item.probe {
                    probe.start(item);
                }
                ctx.draw(item.start as i32, item.count as i32, 1);
                if item.probe {
                    probe.end();
                }
            }
        }
        ctx.end_render_pass();
        kept
    }
}

const GL_CURRENT_PROGRAM: u32 = 0x8B8D;

/// Cizilecek arazi: bu karede secilen parcalar ya da onceki karenin havuzdaki
/// araliklari (bkz. scene.rs `Selection`)
#[derive(Clone, Copy)]
pub enum Pieces<'a> {
    Fresh(&'a [DrawItem<'a>]),
    Kept(&'a pool::Batch),
}

impl Pieces<'_> {
    pub fn is_empty(&self) -> bool {
        match self {
            Pieces::Fresh(items) => items.is_empty(),
            Pieces::Kept(batch) => batch.is_empty(),
        }
    }
}

/// Gercek frustum culling: kamera matrisinden 6 duzlem.
/// Eski kod sadece kameranin tam arkasindaki ~50 derecelik koniyi atiyordu,
/// yani ekrandisi chunk'larin neredeyse hepsi yine ciziliyordu.
pub struct Frustum {
    planes: [Vec4; 6],
}

/// Yarim aci bu kadar genisler (tanjanti): 75 derecede 1,2 derece
const WIDER: f32 = 1.04;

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

    /// Kutunun tamami gorus alaninda mi
    pub fn aabb_inside(&self, min: Vec3, max: Vec3) -> bool {
        self.planes.iter().all(|p| {
            let n = p.truncate();
            n.dot(Vec3::select(n.cmpge(Vec3::ZERO), min, max)) + p.w >= 0.0
        })
    }

    /// Ayni kamera, yanlara `WIDER` kadar genis acili
    pub fn wider(m: Mat4) -> Self {
        Self::from_matrix(Mat4::from_scale(vec3(1.0 / WIDER, 1.0 / WIDER, 1.0)) * m)
    }

    /// `view`in gordugu yer yanlardan tasmiyor mu (kose isinlari yan
    /// duzlemlerin icinde)
    pub fn holds(&self, view: Mat4) -> bool {
        let back = view.inverse();
        [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)].into_iter().all(|(x, y)| {
            let ray = back.project_point3(vec3(x, y, 0.9)) - back.project_point3(vec3(x, y, -1.0));
            self.planes[..4].iter().all(|p| p.truncate().dot(ray) >= 0.0)
        })
    }

    /// Kutu gorus alaninin disindaysa None; yoksa kestigi duzlemlerin bitleri
    /// (0: butunuyle icinde). Kutunun parcalari yalnizca onlara sorulur
    /// (`visible_past`).
    pub fn crossed(&self, min: Vec3, max: Vec3) -> Option<u8> {
        let mut crossed = 0;
        for (i, p) in self.planes.iter().enumerate() {
            let n = p.truncate();
            let plus = n.cmpge(Vec3::ZERO);
            if n.dot(Vec3::select(plus, max, min)) + p.w < -1.0 {
                return None;
            }
            crossed |= ((n.dot(Vec3::select(plus, min, max)) + p.w < 0.0) as u8) << i;
        }
        Some(crossed)
    }

    pub fn visible_past(&self, crossed: u8, min: Vec3, max: Vec3) -> bool {
        self.planes.iter().enumerate().filter(|(i, _)| crossed >> i & 1 == 1).all(|(_, p)| {
            let n = p.truncate();
            n.dot(Vec3::select(n.cmpge(Vec3::ZERO), max, min)) + p.w >= -1.0
        })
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
        // Kesilen duzlemlerle ayni cevap
        for i in 0..40 {
            let (min, size) = (vec3(i as f32 * 9.0 - 100.0, 0.0, i as f32 * 4.0 - 60.0), vec3(16.0, 40.0, 16.0));
            let crossed = f.crossed(min, min + size);
            assert_eq!(crossed.is_some(), f.aabb_visible(min, min + size));
            if let Some(c) = crossed {
                let part = (min + size * 0.5, min + size);
                assert_eq!(f.visible_past(c, part.0, part.1), f.aabb_visible(part.0, part.1));
            }
        }
    }
}
