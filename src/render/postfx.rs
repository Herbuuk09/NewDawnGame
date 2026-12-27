//! Son islem: sahne (HDR renk + derinlik) -> yarim cozunurlukte ortam
//! golgelemesi (ambient occlusion), volumetrik isik ve mesale halesi (glow);
//! alevlerden bloom -> birlestirme + ACES
//! Filmic ton esleme -> ekrana giden 8 bit doku.
//! Otomatik pozlama ve goz uyumu 1x1'lik bir dokuda, tamamen GPU'da hesaplanir
//! (islemci goruntuyu geri okumaz, kare beklemez).
use super::{pass_complete, SceneLight, ShadowFrame, SkyLight, SkyTones, VoxelFrame, VOXEL_GLSL};
use macroquad::miniquad;
use macroquad::prelude::*;

const VERTEX: &str = r#"#version 100
attribute vec2 pos;
varying highp vec2 uv;
void main() {
    uv = pos * 0.5 + 0.5;
    gl_Position = vec4(pos, 0.0, 1.0);
}"#;

/// Yarim cozunurluk. Cikis: r = aciklik (1 = golgesiz), g = havadaki isik,
/// b = kameraya uzaklik (birlestirmede kenarlari korumak icin), a = mesale halesi
const GATHER_FRAGMENT: &str = r#"#version 100
precision highp float;
varying highp vec2 uv;
uniform sampler2D Depth;
uniform sampler2D ShadowMap;
uniform mat4 ShadowMat;
uniform vec4 Proj;   // tan(yatay/2), tan(dikey/2), yakin, uzak
uniform vec4 Eye;    // cizim kokune gore; w: AO acik
uniform vec4 Right;  // w: volumetrik acik
uniform vec4 Up;     // w: mesale sayisi (glow)
uniform vec4 Front;
uniform vec4 Sun;    // isiga dogru
uniform vec4 Size;   // tam cozunurluk (piksel), 1 / tam cozunurluk
uniform vec4 Flames[16]; // alevler (cizim kokune gore); w: guc

const float AO_RADIUS = 1.1;
const float RAY_LENGTH = 48.0;

// El, derinligin ilk %5'ine sikistirilir (character::draw_first_person_hand)
const float HAND_DEPTH = 0.0501;

float linear_z(float d) {
    return Proj.z * Proj.w / (Proj.w - d * (Proj.w - Proj.z));
}
vec3 ray(vec2 t) {
    vec2 n = t * 2.0 - 1.0;
    return Front.xyz + Right.xyz * (n.x * Proj.x) + Up.xyz * (n.y * Proj.y);
}
// Kameraya gore konum (bakis derinligi z)
vec3 at(vec2 t) {
    return ray(t) * linear_z(texture2D(Depth, t).r);
}
// 4x4'luk tekrar eden gurultu: birlestirmedeki 4x4 ortalama tam yok eder
float noise4() {
    vec2 p = mod(floor(gl_FragCoord.xy), 4.0);
    return fract(mod(p.x * 5.0 + p.y * 7.0 + p.x * p.y * 3.0, 16.0) / 16.0 + 0.03125);
}

float occlusion(vec2 t, vec3 p, float z, float noise) {
    vec2 px = Size.zw;
    // Yuzey yonu: her eksende derinligi yakin olan komsudan (kenarda bozulmaz)
    vec3 l = p - at(t - vec2(px.x, 0.0));
    vec3 r = at(t + vec2(px.x, 0.0)) - p;
    vec3 b = p - at(t - vec2(0.0, px.y));
    vec3 u = at(t + vec2(0.0, px.y)) - p;
    vec3 dx = dot(l, l) < dot(r, r) ? l : r;
    vec3 dy = dot(b, b) < dot(u, u) ? b : u;
    vec3 n = normalize(cross(dx, dy));
    vec2 reach = min(vec2(AO_RADIUS) / (z * 2.0 * Proj.xy), vec2(0.2));
    float sum = 0.0;
    for (int i = 0; i < 14; i++) {
        float f = (float(i) + noise) / 14.0;
        float a = float(i) * 2.39996 + noise * 6.28318;
        vec2 s = t + vec2(cos(a), sin(a)) * reach * f;
        s = (floor(s * Size.xy) + 0.5) * px;
        vec3 v = at(s) - p;
        float vv = dot(v, v);
        float w = max(1.0 - vv / (AO_RADIUS * AO_RADIUS), 0.0);
        sum += w * max(dot(v, n) - 0.02 - 0.002 * z, 0.0) / sqrt(vv + 0.001);
    }
    float ao = clamp(1.0 - sum / 14.0 * 2.4, 0.0, 1.0);
    return mix(ao, 1.0, smoothstep(40.0, 80.0, z));
}

float light_shafts(vec3 dir, float len, float noise) {
    float limit = min(len, RAY_LENGTH);
    vec3 p0 = (ShadowMat * vec4(Eye.xyz, 1.0)).xyz * 0.5 + 0.5;
    vec3 dp = (ShadowMat * vec4(dir, 0.0)).xyz * 0.5;
    float lit = 0.0;
    for (int i = 0; i < 28; i++) {
        vec3 s = p0 + dp * (limit * (float(i) + noise) / 28.0);
        vec2 e = abs(s.xy - 0.5);
        // Haritanin disi bilinmez: isik sayilmaz (kapali yere huzme sizmasin)
        // Havadaki nokta kendine golge dusurmez, pay ters yonde (~0.3 blok): yoksa
        // yalnizca kenarlarindan degen bloklarin arasindan iceri huzme sizar
        if (max(e.x, e.y) < 0.495) lit += step(s.z + 0.0004, texture2D(ShadowMap, vec2(s.x * 0.5, s.y)).r);
    }
    // Us: golgeden gecen isinlar belirgin kararir, huzmeler birbirinden ayrilir
    float amount = pow(lit / 28.0, 1.5) * (1.0 - exp(-limit / 12.0));
    // Isik kaynaktan gelir: ona dogru guclu (Henyey-Greenstein, g = 0.7), yanlarda yok denecek kadar
    float c = dot(dir, Sun.xyz);
    float phase = 0.51 / pow(max(1.49 - 1.4 * c, 0.02), 1.5) / 5.6;
    // Kaynagin tam onunde patlayip onu ortmesin: en cok ~0.4
    phase = max(phase - 0.02, 0.0);
    return amount * (phase / (1.0 + phase * 1.3) * 1.5 + 0.045);
}

// Alevlerin havada biraktigi isik: 1 / (r^2 + e) yogunlugunun bakis isini
// boyunca integrali. Yuzeyin arkasinda kalan kisim sayilmaz; GLOW_RADIUS'ta sifirlanir.
float flame_glow(vec3 dir, float len) {
    const float GLOW_RADIUS = 3.2;
    const float SOFT = 0.10;
    float sum = 0.0;
    for (int i = 0; i < 16; i++) {
        if (float(i) >= Up.w) break;
        vec3 v = Flames[i].xyz - Eye.xyz;
        float b = dot(v, dir);
        float h2 = max(dot(v, v) - b * b, 0.0);
        float half2 = GLOW_RADIUS * GLOW_RADIUS - h2;
        if (half2 <= 0.0) continue;
        float s = sqrt(half2);
        float from = max(-s, -b);
        float to = min(s, len - b);
        if (to <= from) continue;
        float k = sqrt(h2 + SOFT);
        float g = (atan(to / k) - atan(from / k)) / k - (to - from) / (GLOW_RADIUS * GLOW_RADIUS + SOFT);
        sum += max(g, 0.0) * Flames[i].w;
    }
    return sum;
}

void main() {
    vec2 t = (floor(uv * Size.xy) + 0.5) * Size.zw;
    float d = texture2D(Depth, t).r;
    float noise = noise4();
    vec3 r = ray(t);
    bool hand = d < HAND_DEPTH;
    float z = hand ? 0.0 : linear_z(d);
    float ao = 1.0;
    if (Eye.w > 0.5 && !hand && d < 0.999999 && z < 80.0) ao = occlusion(t, r * z, z, noise);
    float shafts = 0.0;
    float glow = 0.0;
    float k = length(r);
    if (Right.w > 0.5 && !hand) shafts = light_shafts(r / k, z * k, noise);
    if (Up.w > 0.5 && !hand) glow = flame_glow(r / k, z * k);
    gl_FragColor = vec4(ao, shafts, min(z, 60000.0), glow);
}"#;

/// Yarim cozunurluk. rgb: bloklardan (voxel cone tracing) ve ekrandaki komsu
/// yuzeylerden (SSGI) seken isik, yuzeyin kendi isigina orani; a: temas
/// golgesinde kalan dogrudan isik (1 = golge yok)
const BOUNCE_FRAGMENT: &str = r#"
uniform sampler2D Scene;
uniform vec4 Mode; // voxel GI, SSGI, contact shadow acik; w: gorus alani 1 / tan(dikey/2)

// Yarim kureye bes koni: hucreler uzaklastikca buyur
// Isik, carpilan blogun kendisinden degil koninin geldigi bos hucreden okunur
// (`own`: yuzeyin onundeki hucre): ince duvarin disindaki gun isigi iceri sizmaz
vec3 cone_trace(vec3 p, vec3 n, vec2 own, float noise) {
    vec3 a = normalize(abs(n.y) < 0.9 ? cross(n, vec3(0.0, 1.0, 0.0)) : vec3(1.0, 0.0, 0.0));
    vec3 b = cross(n, a);
    vec3 sum = vec3(0.0);
    for (int i = 0; i < 5; i++) {
        float turn = (float(i) + noise) * 1.5708;
        vec3 d = i == 4 ? n : normalize(n * 0.62 + (a * cos(turn) + b * sin(turn)) * 0.78);
        float weight = i == 4 ? 0.28 : 0.18;
        float left = 1.0;
        float t = 0.55 + noise * 0.6;
        vec3 last = floor(p + n * 0.5 + 0.5);
        vec2 seen = own;
        for (int k = 0; k < 9; k++) {
            float width = t * 0.8;
            float level = width < 1.4 ? 0.0 : (width < 3.2 ? 1.0 : 2.0);
            float size = level < 0.5 ? 1.0 : (level < 1.5 ? 2.0 : 4.0);
            // Okuma yeri hucre icinde dagitilir: 4x4 bulaniklastirinca hucreler
            // arasi yumusak gecer, yuzeyde hucre siniri gorunmez
            vec3 spread = fract(vec3(0.8192, 0.6711, 0.5497) * (noise * 16.0) + float(k) * 0.37 + float(i) * 0.71) - 0.5;
            vec3 at = p + n * 0.55 + d * t + spread * size;
            vec3 cell = floor(at + 0.5);
            if (left < 0.05 || !vox_inside(cell)) break;
            if (texture2D(VoxColor, vox_uv(cell, 0.0)).a < 0.5) {
                // Isik blok basina en cok bir seviye (1/15) degisir; aradaki
                // bloktan cok artiyorsa iki okuma arasinda bir duvar atlanmistir
                vec2 here = texture2D(VoxLight, vox_uv(cell, 0.0)).rg;
                if (max(here.x - seen.x, here.y - seen.y) > (dot(abs(cell - last), vec3(1.0)) + 0.5) / 15.0) break;
                seen = here;
                last = cell;
            }
            vec4 block = texture2D(VoxColor, vox_uv(cell, level));
            if (block.a > 0.02) {
                // Gunes bos hucrenin ortasindan sorulur: duvarla tavanin
                // birlestigi yerde golge haritasi yanilir, kose parlardi
                sum += pow(block.rgb, vec3(2.2)) * lit_level(seen, last, 0.62) * (block.a * left * weight);
                left *= 1.0 - block.a;
            }
            t += max(0.8, width * 0.75);
        }
    }
    return sum;
}

// Ekranda gorunen komsu yuzeylerden seken isik (canlilar ve esyalar dahil)
vec3 screen_bounce(vec2 t, vec3 p, vec3 n, float z, float noise) {
    const float REACH = 2.4;
    vec2 reach = min(vec2(REACH) / (z * 2.0 * Proj.xy), vec2(0.22));
    vec3 sum = vec3(0.0);
    for (int i = 0; i < 12; i++) {
        float f = (float(i) + 0.3 + noise * 0.7) / 12.0;
        float a = float(i) * 2.39996 + noise * 6.28318;
        vec2 s = t + vec2(cos(a), sin(a)) * reach * f;
        if (s.x < 0.0 || s.y < 0.0 || s.x > 1.0 || s.y > 1.0) continue;
        s = (floor(s * Size.xy) + 0.5) * Size.zw;
        float d = texture2D(Depth, s).r;
        if (d < HAND_DEPTH || d > 0.99999) continue;
        vec3 v = ray(s) * linear_z(d) - p;
        float vv = dot(v, v);
        float w = max(1.0 - vv / (REACH * REACH), 0.0) * max(dot(v, n) / sqrt(vv + 0.01) - 0.08, 0.0);
        sum += pow(clamp(texture2D(Scene, s).rgb, 0.0, 1.6), vec3(2.2)) * w;
    }
    return sum / 12.0 * 1.3;
}

// Isiga dogru kisa bir yol: golge haritasinin kacirdigi temas yerleri
float contact(vec3 p, vec3 n, float z, float noise) {
    if (Sun.w <= 0.0 || z > 40.0 || dot(n, Sun.xyz) < 0.05) return 1.0;
    float reach = 0.28 + 0.012 * z;
    vec3 from = p + n * (0.012 + 0.002 * z);
    for (int i = 0; i < 12; i++) {
        vec3 at = from + Sun.xyz * (reach * (float(i) + noise) / 12.0);
        float depth = dot(at, Front.xyz);
        vec2 s = vec2(dot(at, Right.xyz) / Proj.x, dot(at, Up.xyz) / Proj.y) / depth * 0.5 + 0.5;
        if (s.x < 0.0 || s.y < 0.0 || s.x > 1.0 || s.y > 1.0) return 1.0;
        float d = texture2D(Depth, s).r;
        if (d < HAND_DEPTH) return 1.0;
        float behind = depth - linear_z(d);
        if (behind > 0.012 + 0.0015 * z && behind < 0.22) {
            return 1.0 - (1.0 - float(i) / 14.0) * (1.0 - smoothstep(25.0, 40.0, z));
        }
    }
    return 1.0;
}

void main() {
    vec2 t = (floor(uv * Size.xy) + 0.5) * Size.zw;
    float d = texture2D(Depth, t).r;
    gl_FragColor = vec4(0.0, 0.0, 0.0, 1.0);
    if (d < HAND_DEPTH || d > 0.99999) return;
    float noise = noise4();
    float z = linear_z(d);
    vec3 p = ray(t) * z;
    vec3 n = surface(t, p);
    vec3 at = p + Eye.xyz;
    vec3 light = vec3(0.0);
    if (Mode.y > 0.5 && z < 60.0) light += screen_bounce(t, p, n, z, noise);
    // Yuzeyin kendi isigi: bolununce geriye yuzeyin rengiyle carpilacak oran kalir
    vec3 cell = floor(at + n * 0.5 + 0.5);
    vec2 own = vox_inside(cell) ? texture2D(VoxLight, vox_uv(cell, 0.0)).rg : vec2(1.0, 0.0);
    if (Mode.x > 0.5) light += cone_trace(at, n, own, noise);
    // Golge burada hesaba katilmaz: haritadan sert okunan golge, cizilen yumusak
    // golgeyle ust uste gelmez ve kenarinda parlak bir cerceve birakirdi
    light /= lit_open(own, max(dot(n, Sun.xyz), 0.0) * 0.5) + 0.02;
    float shade = 1.0;
    if (Mode.z > 0.5) {
        // Golgenin kenarinda birden kesilmesin
        vec3 a = normalize(abs(n.y) < 0.9 ? cross(n, vec3(0.0, 1.0, 0.0)) : vec3(1.0, 0.0, 0.0)) * 0.14;
        vec3 b = cross(n, a);
        vec3 q = at + n * 0.03;
        float sun = (sunny(q + a + b) + sunny(q + a - b) + sunny(q - a + b) + sunny(q - a - b)) * 0.25;
        if (sun > 0.0) shade = mix(1.0, contact(p, n, z, noise), sun);
    }
    gl_FragColor = vec4(min(light, vec3(1.6)), shade);
}"#;

/// Yarim cozunurluk, volumetrik sis: bakis isini boyunca Gunes'i (golge
/// haritasiyla), gokyuzunu ve mesaleleri (voxel isigiyla) toplar.
/// rgb: sisten gelen isik (dogrusal), a: sisin gecirdigi
const FOG_FRAGMENT: &str = r#"
uniform vec4 Fog;    // yogunluk, taban yuksekligi, zaman (sn), Gunes'in gucu
uniform vec4 FogSky; // gokyuzunun rengi (dogrusal); w: uzaktaki sisin yogunlugu

const float FOG_END = 80.0;

// Ruzgarla suzulen yumusak obekler
float clumps(vec3 p) {
    vec3 q = vec3(p.x + Vox.z + Fog.z * 0.45, p.y, p.z + Vox.w) * 0.0490874; // 128 blokta tekrar
    float a = sin(q.x * 2.0 + sin(q.z * 3.0 + Fog.z * 0.05) * 1.3) * sin(q.z * 2.0 + sin(q.x) * 1.7);
    float b = sin(q.x * 5.0 - q.z * 4.0 + q.y * 6.0 + Fog.z * 0.11);
    return clamp(0.75 + 0.55 * a + 0.25 * b, 0.05, 1.6);
}

void main() {
    vec2 t = (floor(uv * Size.xy) + 0.5) * Size.zw;
    float d = texture2D(Depth, t).r;
    gl_FragColor = vec4(0.0, 0.0, 0.0, 1.0);
    if (d < HAND_DEPTH) return;
    vec3 r = ray(t);
    float len = length(r);
    r /= len;
    float limit = min(linear_z(d) * len, FOG_END);
    float noise = noise4();
    float c = dot(r, Sun.xyz);
    float phase = 0.35 + 0.51 / pow(max(1.49 - 1.4 * c, 0.02), 1.5) * 0.35;
    vec3 sum = vec3(0.0);
    float left = 1.0;
    float before = 0.0;
    for (int i = 0; i < 18; i++) {
        float k = (float(i) + 1.0) / 18.0;
        float edge = limit * k * k;
        float size = edge - before;
        vec3 p = Eye.xyz + r * (before + size * noise);
        before = edge;
        vec3 cell = floor(p + 0.5);
        vec2 l = vox_inside(cell) ? texture2D(VoxLight, vox_uv(cell, 0.0)).rg : vec2(p.y < 0.0 ? 0.0 : 1.0, 0.0);
        // Duvarin icine denk gelen okuma disarinin isigini tasimasin
        if (vox_inside(cell) && texture2D(VoxColor, vox_uv(cell, 0.0)).a > 0.5) l = vec2(0.0);
        // Yakindaki sis saate bagli, uzaktaki hep ayni
        float density = max(Fog.x, FogSky.w * smoothstep(30.0, 55.0, length(p - Eye.xyz))) * exp(-max(p.y - Fog.y, 0.0) / 11.0) * clumps(p) * mix(0.35, 1.0, l.r);
        float pass = exp(-density * size);
        vec3 light = FogSky.rgb * pow(l.r, 2.0) + Torch.rgb * pow(l.g, 3.0) * 0.55;
        if (Fog.w > 0.0) light += SunLight.rgb * (sunny(p - Sun.xyz * 0.8) * smoothstep(0.0, 0.5, l.r) * phase * Fog.w);
        sum += light * (left * (1.0 - pass));
        left *= pass;
    }
    // Uzakta birden bitmez: pus devralir
    gl_FragColor = vec4(sum, left);
}"#;

/// Yukaridaki iki gecisin ortak basi: derinlik, golge haritasi, voxel hacmi
const LIT_HEADER: &str = r#"#version 100
precision highp float;
varying highp vec2 uv;
uniform sampler2D Depth;
uniform sampler2D ShadowMap;
uniform mat4 ShadowMat;
uniform vec4 Proj;     // tan(yatay/2), tan(dikey/2), yakin, uzak
uniform vec4 Eye;
uniform vec4 Right;
uniform vec4 Up;
uniform vec4 Front;
uniform vec4 Sun;      // isiga dogru; w: golge haritasi var ve kaynagin gucu
uniform vec4 Size;
uniform vec4 SunLight; // dogrudan isigin rengi (dogrusal)
uniform vec4 Level;    // SceneLight: gun isigi, en karanlik, egri, mesale gucu
uniform vec4 Torch;    // mesale rengi (dogrusal)
//VOXELS

const float HAND_DEPTH = 0.0501;

float linear_z(float d) {
    return Proj.z * Proj.w / (Proj.w - d * (Proj.w - Proj.z));
}
vec3 ray(vec2 t) {
    vec2 n = t * 2.0 - 1.0;
    return Front.xyz + Right.xyz * (n.x * Proj.x) + Up.xyz * (n.y * Proj.y);
}
vec3 at_depth(vec2 t) {
    return ray(t) * linear_z(texture2D(Depth, t).r);
}
float noise4() {
    vec2 p = mod(floor(gl_FragCoord.xy), 4.0);
    return fract(mod(p.x * 5.0 + p.y * 7.0 + p.x * p.y * 3.0, 16.0) / 16.0 + 0.03125);
}
// Yuzeyin yonu; her eksende derinligi yakin olan komsudan (kenarda bozulmaz)
vec3 surface(vec2 t, vec3 p) {
    vec3 l = p - at_depth(t - vec2(Size.z, 0.0));
    vec3 r = at_depth(t + vec2(Size.z, 0.0)) - p;
    vec3 b = p - at_depth(t - vec2(0.0, Size.w));
    vec3 u = at_depth(t + vec2(0.0, Size.w)) - p;
    return normalize(cross(dot(l, l) < dot(r, r) ? l : r, dot(b, b) < dot(u, u) ? b : u));
}
// Golge haritasindan tek okuma; haritanin disi golgeli sayilir
float sunny(vec3 p) {
    if (Sun.w <= 0.0) return 0.0;
    vec3 s = (ShadowMat * vec4(p, 1.0)).xyz * 0.5 + 0.5;
    vec2 e = abs(s.xy - 0.5);
    if (max(e.x, e.y) > 0.495) return 0.0;
    return step(s.z - 0.0006, texture2D(ShadowMap, vec2(s.x * 0.5, s.y)).r);
}
// Golge yokmus gibi: yuzeye dusen isik
vec3 lit_open(vec2 l, float facing) {
    float sky = l.x * Level.x;
    float blk = l.y * Level.w;
    float bright = Level.y + (1.0 - Level.y) * pow(max(sky, blk), Level.z);
    float share = sky / max(sky + blk, 0.001);
    vec3 warm = mix(vec3(1.0), Torch.rgb, clamp((blk - sky) * 2.0, 0.0, 1.0));
    return pow(bright * mix(1.0, 0.62, Sun.w * share), 2.2) * warm
        + SunLight.rgb * (pow(bright, 2.2) * 1.4 * facing * share * Sun.w);
}
// Bir yere dusen isik (dogrusal). Ayni egri: chunk shader'inda cell_light + sunlight
vec3 lit_level(vec2 l, vec3 p, float facing) {
    float sky = l.x * Level.x;
    float blk = l.y * Level.w;
    float bright = Level.y + (1.0 - Level.y) * pow(max(sky, blk), Level.z);
    float share = sky / max(sky + blk, 0.001);
    float e = pow(bright * mix(1.0, 0.62, Sun.w * share), 2.2);
    vec3 warm = mix(vec3(1.0), Torch.rgb, clamp((blk - sky) * 2.0, 0.0, 1.0));
    return e * warm + SunLight.rgb * (pow(bright, 2.2) * 1.4 * facing * share * Sun.w * (l.x > 0.1 ? sunny(p) : 0.0));
}
"#;

/// Bloom kucultme: 13 ornekli yumusak suzgec. Ilk gecis (Texel.z) sahneden
/// yalnizca alevleri (flame.rs: 1'den cok parlak) alir.
const BLOOM_DOWN: &str = r#"#version 100
precision highp float;
varying highp vec2 uv;
uniform sampler2D Source;
uniform vec4 Texel; // 1 / kaynak boyu, ilk gecis
vec3 tap(float x, float y) {
    vec3 c = texture2D(Source, uv + vec2(x, y) * Texel.xy).rgb;
    if (Texel.z < 0.5) return c;
    float m = max(c.r, max(c.g, c.b));
    return pow(max(c * (2.0 / max(m, 2.0)), 0.0), vec3(2.2)) * smoothstep(2.2, 3.0, m);
}
void main() {
    vec3 c = tap(0.0, 0.0) * 0.125;
    c += (tap(-1.0, -1.0) + tap(1.0, -1.0) + tap(-1.0, 1.0) + tap(1.0, 1.0)) * 0.125;
    c += (tap(-2.0, 0.0) + tap(2.0, 0.0) + tap(0.0, -2.0) + tap(0.0, 2.0)) * 0.0625;
    c += (tap(-2.0, -2.0) + tap(2.0, -2.0) + tap(-2.0, 2.0) + tap(2.0, 2.0)) * 0.03125;
    gl_FragColor = vec4(c, 1.0);
}"#;

/// Bloom buyutme: 3x3 cadir suzgeci; bir ust seviyenin ustune eklenir
const BLOOM_UP: &str = r#"#version 100
precision highp float;
varying highp vec2 uv;
uniform sampler2D Source;
uniform vec4 Texel;
vec3 tap(float x, float y) {
    return texture2D(Source, uv + vec2(x, y) * Texel.xy).rgb;
}
void main() {
    vec3 c = tap(0.0, 0.0) * 4.0;
    c += (tap(-1.0, 0.0) + tap(1.0, 0.0) + tap(0.0, -1.0) + tap(0.0, 1.0)) * 2.0;
    c += tap(-1.0, -1.0) + tap(1.0, -1.0) + tap(-1.0, 1.0) + tap(1.0, 1.0);
    gl_FragColor = vec4(c / 16.0, 1.0);
}"#;

/// Bloom seviyeleri (ilki yarim cozunurluk)
const BLOOM_LEVELS: usize = 6;
/// Halesi cizilen en fazla mesale (Flames dizisi)
pub const MAX_FLAMES: usize = 16;

/// Otomatik pozlama + goz uyumu. 1x1 hedefe cizilir: sahnenin (ortasi agir
/// basan) ortalama parlakligini olcer, onceki karenin durumundan yeni duruma
/// yaklasir. Cikis: rg = pozlama (log2), ba = karanliga alisma (0..1). Yari
/// hassasiyetli sayi kucuk adimlari yutar; her deger kaba + ince iki parca.
const ADAPT_FRAGMENT: &str = r#"#version 100
precision highp float;
varying highp vec2 uv;
uniform sampler2D Scene;
uniform sampler2D Previous;
uniform vec4 Eye;  // gecen sure (sn), bastan basla, goz uyumu, isiga alisma
uniform vec4 Dark; // karanliga alisma

// Gunduz manzarasinin olagan (dogrusal) parlakligi: pozlama burada 1.1
const float DAY_LUMA = 0.10;
// Parlaklik farkinin ne kadari telafi edilir (1 olsa gece gunduz gibi olurdu)
const float COMPENSATE = 0.55;

vec2 split(float v) {
    float hi = floor(v * 64.0) / 64.0;
    return vec2(hi, v - hi);
}
float toward(float from, float to, float rate) {
    return from + (to - from) * (1.0 - exp(-rate * Eye.x));
}

void main() {
    float sum = 0.0;
    float total = 0.0;
    for (int y = 0; y < 36; y++) {
        for (int x = 0; x < 64; x++) {
            vec2 t = (vec2(float(x), float(y)) + 0.5) / vec2(64.0, 36.0);
            vec3 c = clamp(texture2D(Scene, t).rgb, 0.0, 2.0);
            float luma = dot(pow(c, vec3(2.2)), vec3(0.2126, 0.7152, 0.0722));
            vec2 e = t - 0.5;
            float w = 0.25 + exp(-7.0 * dot(e, e));
            sum += w * log2(luma + 0.0002);
            total += w;
        }
    }
    // Gozun ulasmak istedigi pozlama (log2; +1 = iki kat aydinlik)
    float want = clamp(0.1375 - COMPENSATE * (sum / total - log2(DAY_LUMA)), -1.3, 3.8);

    vec4 p = texture2D(Previous, vec2(0.5));
    float exposure = p.r + p.g;
    float rods = p.b + p.a;
    bool first = Eye.y > 0.5;

    // Karanliga alisma: gozbebegi hemen acilir ama ancak bir yere kadar;
    // kalanini yavas yavas duyarlilasan cubuk hucreler verir (~20 sn). Isik
    // gorunce bu duyarlilik hemen kaybolur.
    if (Dark.x > 0.5) {
        float need = smoothstep(0.9, 2.6, want);
        rods = first ? need : toward(rods, need, need > rods ? 0.11 : 1.6);
        float quick = min(want, 0.6 + max(want - 0.6, 0.0) * 0.2);
        want = quick + rods * (want - quick + 0.35 * need);
    } else {
        rods = 0.0;
    }

    if (first || Eye.z < 0.5) {
        exposure = want;
    } else if (want < exposure) {
        // Isiga alisma: aydinliga cikinca goz bir an kamasir, once hizla
        // sonra yavasca toparlar
        float over = exposure - want;
        exposure = toward(exposure, want, Eye.w > 0.5 ? 0.55 + 0.9 * smoothstep(1.0, 2.6, over) : 2.0);
    } else {
        exposure = toward(exposure, want, 2.0);
    }
    gl_FragColor = vec4(split(exposure), split(rods));
}"#;

const COMPOSITE_FRAGMENT: &str = r#"#version 100
precision highp float;
varying highp vec2 uv;
uniform sampler2D Scene;
uniform sampler2D Depth;
uniform sampler2D Gather;
uniform sampler2D Bloom;
uniform sampler2D Adapted;
uniform vec4 Half;   // yarim cozunurluk (piksel), 1 / yarim cozunurluk
uniform vec4 Clip;   // yakin, uzak, yarim gecis hazir, ACES acik
uniform vec4 Shafts; // havadaki isigin rengi (dogrusal); w: pozlama
uniform vec4 Glow;   // mesale halesinin rengi (dogrusal); w: bloom gucu
uniform vec4 Eye;    // otomatik pozlama acik; yzw: seken isik, sis, temas golgesi acik
uniform sampler2D Bounce;
uniform sampler2D FogMap;
uniform vec4 HazeSun; // ufkun Gunes tarafindaki rengi (dogrusal); w: pusun gucu (0 kapali)
uniform vec4 HazeFar; // karsi taraf; w: acik gokyuzu 0..1
uniform vec4 View;    // tan(yatay/2), tan(dikey/2), bakisin yukseltisi (sin, cos)
uniform vec4 ToSun;   // Gunes'in yatay yonu: saga, yukari, one

const float HAND_DEPTH = 0.0501;

// ACES Filmic (Stephen Hill'in RRT + ODT uydurmasi)
vec3 aces(vec3 c) {
    c /= 0.6;
    vec3 v = vec3(
        dot(vec3(0.59719, 0.35458, 0.04823), c),
        dot(vec3(0.07600, 0.90834, 0.01566), c),
        dot(vec3(0.02840, 0.13383, 0.83777), c));
    v = (v * (v + 0.0245786) - 0.000090537) / (v * (0.983729 * v + 0.4329510) + 0.238081);
    return vec3(
        dot(vec3(1.60475, -0.53108, -0.07367), v),
        dot(vec3(-0.10208, 1.10813, -0.00605), v),
        dot(vec3(-0.00327, -0.07276, 1.07602), v));
}

void main() {
    float exposure = Shafts.w;
    float rods = 0.0;
    if (Eye.x > 0.5) {
        vec4 a = texture2D(Adapted, vec2(0.5));
        exposure = exp2(a.r + a.g);
        rods = a.b + a.a;
        // ACES'siz egri daha aydinlik: gunduz ayni parlaklikta kalsin
        if (Clip.w < 0.5) exposure /= 1.1;
    }
    // Karanliga alisan goz (yuksek pozlama) haleyi patlatmasin
    float flame = pow(max(exposure, 0.1), -0.6);
    // Doku ve isik degerleri ekran (gama) uzayinda: once dogrusala
    vec3 c = max(texture2D(Scene, uv).rgb, 0.0);
    // Alevler bloom'a isaret olsun diye cok parlak cizilir: ekranda 2'ye iner
    // (karanliga alisan gozde daha da az: rengi beyaza patlamasin)
    float peak = max(c.r, max(c.g, c.b));
    if (peak > 2.0) c *= 2.0 * min(pow(flame, 0.6), 1.0) / peak;
    c = pow(c, vec3(2.2));
    float raw = dot(c, vec3(0.2126, 0.7152, 0.0722));
    if (Clip.z > 0.5) {
        float d = texture2D(Depth, uv).r;
        float z = d < HAND_DEPTH ? 0.0 : min(Clip.x * Clip.y / (Clip.y - d * (Clip.y - Clip.x)), 60000.0);
        // 4x4 komsu, ayni uzakliktakiler agir basar: gurultu gider, kenar kalir
        vec2 base = floor(uv * Half.xy - 0.5);
        vec3 sum = vec3(0.0);
        float total = 0.0;
        vec4 bounce = vec4(0.0);
        vec4 fog = vec4(0.0);
        for (int y = -1; y <= 2; y++) {
            for (int x = -1; x <= 2; x++) {
                vec2 near = (base + vec2(float(x), float(y)) + 0.5) * Half.zw;
                vec4 g = texture2D(Gather, near);
                float w = exp(-abs(g.b - z) / (0.05 + 0.03 * z)) + 0.00001;
                sum += g.rga * w;
                if (Eye.y + Eye.w > 0.5) bounce += texture2D(Bounce, near) * w;
                if (Eye.z > 0.5) fog += texture2D(FogMap, near) * w;
                total += w;
            }
        }
        sum /= total;
        c *= pow(sum.x, 1.6);
        if (Eye.y + Eye.w > 0.5) {
            bounce /= total;
            c *= (1.0 + bounce.rgb * 0.6) * mix(1.0, 0.42, 1.0 - bounce.a);
        }
        if (HazeSun.w > 0.0 && d < 0.999999 && z > 0.0) {
            // Atmosfer sacilmasi: uzaktaki dagdan gelen isigin mavisi once
            // kaybolur, yerine havanin kendi rengi gelir
            vec3 dir = vec3((uv * 2.0 - 1.0) * View.xy, 1.0);
            float far = length(dir) * z;
            float side = dot(dir, ToSun.xyz) / length(dir) * 0.5 + 0.5;
            vec3 pass = exp(-vec3(0.55, 0.85, 1.5) * (HazeSun.w * max(far - 12.0, 0.0)));
            c = c * pass + mix(HazeFar.rgb, HazeSun.rgb, side * side) * (1.0 - pass) * HazeFar.w;
        }
        if (Eye.z > 0.5) {
            fog /= total;
            c = c * fog.a + fog.rgb;
        }
        // Parlak yere (Gunes'in kendisi) eklenen pus onu soldurmasin
        c += Shafts.rgb * sum.y * (1.0 - 0.95 * clamp(c, 0.0, 1.0)) + Glow.rgb * sum.z * flame;
    }
    if (Glow.w > 0.0) c += texture2D(Bloom, uv).rgb * Glow.w * flame;
    c *= exposure;
    if (rods > 0.0) {
        // Cubuk hucreler renk gormez: alisilan karanligin en los yerleri
        // hafifce solar ve maviye kayar (cok olursa gece gri gorunur). Aydinlik yerler rengini korur.
        float dim = rods * 0.22 * (1.0 - smoothstep(0.003, 0.05, raw));
        c = mix(c, dot(c, vec3(0.12, 0.60, 0.28)) * vec3(0.70, 0.95, 1.45), dim);
    }
    if (Clip.w > 0.5) {
        // ACES'in en koyu ucu siyaha ezilir: gece agaclar secilsin diye orada
        // dogrusal kalir (0.06 civarinda iki egri ayni degerde bulusur)
        float dark = smoothstep(0.0, 0.06, dot(c, vec3(0.2126, 0.7152, 0.0722)));
        c = mix(c * 0.75, aces(c), dark);
    }
    c = pow(clamp(c, 0.0, 1.0), vec3(1.0 / 2.2));
    // 8 bite inerken gokyuzunde serit olusmasin
    float n = fract(52.9829189 * fract(dot(gl_FragCoord.xy, vec2(0.06711056, 0.00583715))));
    gl_FragColor = vec4(c + (n - 0.5) / 255.0, 1.0);
}"#;

const BLOOM_STRENGTH: f32 = 0.35;
const GLOW_STRENGTH: f32 = 0.045;
/// Uzaktaki arazinin havaya karismasi (blok basina)
const HAZE: f32 = 0.0005;

/// Hangi son islemler acik
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PostSettings {
    pub ao: bool,
    pub volumetric: bool,
    pub aces: bool,
    /// Alevlerin parlakligi cevreye yayilir
    pub bloom: bool,
    /// Mesalelerin cevresinde havada isik halesi
    pub glow: bool,
    /// Otomatik pozlama: parlaklik ekranda gorunenden olculur
    pub auto_exposure: bool,
    /// Pozlama aninda degil, goz gibi zamanla degisir
    pub eye_adaptation: bool,
    /// Aydinliga cikinca kisa bir kamasma
    pub light_adaptation: bool,
    /// Karanlikta goz yavas yavas daha iyi gorur, renkler solar
    pub dark_adaptation: bool,
    /// Isigin bloklardan sekmesi (voxel cone tracing)
    pub gi: bool,
    /// Ekrandaki yuzeylerden seken isik
    pub ssgi: bool,
    pub contact_shadows: bool,
    pub fog: bool,
    /// Uzak arazi havanin rengine karisir
    pub scattering: bool,
}

impl PostSettings {
    /// Seken isik ya da temas golgesi gecisi gerekli mi
    fn bounce(&self) -> bool {
        self.gi || self.ssgi || self.contact_shadows
    }

    fn half(&self) -> bool {
        self.ao || self.volumetric || self.bounce() || self.fog || self.scattering
    }

    pub fn any(&self) -> bool {
        self.half() || self.aces || self.bloom || self.glow || self.auto_exposure
    }
}

/// Bu karenin kamerasi ve isigi (cizim kokune gore)
pub struct PostFrame {
    pub settings: PostSettings,
    pub camera: Camera3D,
    pub shadow: ShadowFrame,
    pub sky: SkyLight,
    /// Kameranin gokyuzunu gormesi 0..1: kapali yerde huzme yok
    pub open: f32,
    /// Yalnizca kapali yerde azalir (bulut kesmez): uzaktaki pusun isigi
    pub air: f32,
    /// Otomatik pozlama kapaliyken parlaklik carpani (bkz. `exposure_for`)
    pub exposure: f32,
    /// Gecen sure (sn)
    pub dt: f32,
    /// Gorunen mesaleler (cizim kokune gore, w: guc), en fazla MAX_FLAMES
    pub flames: Vec<Vec4>,
    /// Sahnenin isigi; seken isik ve sis ayni degerleri kullanir
    pub light: SceneLight,
    /// Voxel isik hacmi (yoksa seken isik ve sis cizilmez)
    pub voxels: Option<VoxelFrame>,
    pub tones: SkyTones,
    /// Golge haritasi bu karede cizildi mi
    pub sunlit: bool,
    pub fog: FogFrame,
}

/// Bu karenin sisi
#[derive(Clone, Copy, Debug, Default)]
pub struct FogFrame {
    /// Oyuncunun yakinindaki yogunluk (blok basina)
    pub density: f32,
    /// Uzaktaki sisin yogunlugu: gun boyu surer
    pub far: f32,
    /// Sisin en yogun oldugu yukseklik
    pub base: f32,
    pub time: f32,
}

/// Gozun alisacagi pozlama: `light` = goz hizasindaki isigin parlakligi (0..1).
/// ACES koyu tonlari iyice koyultur; gece ve magarada bu telafi edilir.
pub fn exposure_for(light: f32) -> f32 {
    1.1 * light.clamp(0.05, 1.0).powf(-0.65)
}

#[repr(C)]
struct GatherUniforms {
    shadow: Mat4,
    proj: Vec4,
    eye: Vec4,
    right: Vec4,
    up: Vec4,
    front: Vec4,
    sun: Vec4,
    size: Vec4,
    flames: [Vec4; MAX_FLAMES],
}

/// LIT_HEADER'in uniform'lari + gecisin kendi iki vektoru
#[repr(C)]
struct LitUniforms {
    shadow: Mat4,
    proj: Vec4,
    eye: Vec4,
    right: Vec4,
    up: Vec4,
    front: Vec4,
    sun: Vec4,
    size: Vec4,
    sun_light: Vec4,
    level: Vec4,
    torch: Vec4,
    vox: Vec4,
    own: [Vec4; 2],
}

#[repr(C)]
struct CompositeUniforms {
    half: Vec4,
    clip: Vec4,
    shafts: Vec4,
    glow: Vec4,
    eye: Vec4,
    haze_sun: Vec4,
    haze_far: Vec4,
    view: Vec4,
    to_sun: Vec4,
}

/// Goz uyumunun durumu: sirayla yazilan iki 1x1 doku (biri onceki kare)
struct Adapt {
    passes: [(miniquad::RenderPass, miniquad::TextureId); 2],
    current: usize,
    /// Son hesaplanan karenin zamani (yoksa bastan baslar)
    last: Option<f64>,
}

/// Bu kadar ara verilirse (menu, dunya yukleme) goz yeni yere alismis baslar
const ADAPT_RESTART_SECS: f64 = 1.0;

/// Boyuta bagli hedefler
struct Targets {
    size: (u32, u32),
    /// Yarim cozunurluk (kayan noktali hedef desteklenmiyorsa None)
    half: Option<(miniquad::RenderPass, miniquad::TextureId, (u32, u32))>,
    /// Seken isik ve sis (yarim cozunurluk; `half` ile birlikte)
    lit: Vec<(miniquad::RenderPass, miniquad::TextureId)>,
    /// Bloom seviyeleri (desteklenmiyorsa bos)
    bloom: Vec<(miniquad::RenderPass, miniquad::TextureId, (u32, u32))>,
    output: miniquad::RenderPass,
    texture: Texture2D,
}

pub struct PostFx {
    gather: miniquad::Pipeline,
    /// Derlenmezse None: o etki cizilmez
    bounce: Option<miniquad::Pipeline>,
    fog: Option<miniquad::Pipeline>,
    composite: miniquad::Pipeline,
    bloom_down: miniquad::Pipeline,
    bloom_up: miniquad::Pipeline,
    adapt_pipeline: miniquad::Pipeline,
    /// Kayan noktali 1x1 hedef desteklenmiyorsa None (eski pozlama kullanilir)
    adapt: Option<Adapt>,
    quad: miniquad::Bindings,
    targets: Option<Targets>,
}

fn pipeline(
    ctx: &mut dyn miniquad::RenderingBackend,
    fragment: &str,
    images: &[&str],
    uniforms: Vec<miniquad::UniformDesc>,
    params: miniquad::PipelineParams,
) -> Option<miniquad::Pipeline> {
    use miniquad::*;
    let shader = ctx
        .new_shader(
            ShaderSource::Glsl { vertex: VERTEX, fragment },
            ShaderMeta {
                images: images.iter().map(|s| s.to_string()).collect(),
                uniforms: UniformBlockLayout { uniforms },
            },
        )
        .map_err(|e| eprintln!("Son islem shader'i derlenemedi: {e}"))
        .ok()?;
    Some(ctx.new_pipeline(
        &[BufferLayout::default()],
        &[VertexAttribute::new("pos", VertexFormat::Float2)],
        shader,
        params,
    ))
}

impl Adapt {
    fn new() -> Option<Self> {
        let mut passes = Vec::new();
        for _ in 0..2 {
            let ctx = unsafe { get_internal_gl() }.quad_context;
            let texture = ctx.new_render_texture(miniquad::TextureParams {
                width: 1,
                height: 1,
                format: miniquad::TextureFormat::RGBA16F,
                min_filter: miniquad::FilterMode::Nearest,
                mag_filter: miniquad::FilterMode::Nearest,
                ..Default::default()
            });
            passes.push((ctx.new_render_pass(texture, None), texture));
        }
        if passes.iter().all(|p| pass_complete(p.0).0) {
            return Some(Adapt { passes: [passes[0], passes[1]], current: 0, last: None });
        }
        for (pass, _) in passes {
            unsafe { get_internal_gl() }.quad_context.delete_render_pass(pass);
        }
        None
    }
}

impl PostFx {
    /// Shader'lar derlenmezse None (sahne eskisi gibi dogrudan cizilir)
    pub fn new() -> Option<Self> {
        use miniquad::{UniformDesc as U, UniformType::*};
        let ctx = unsafe { get_internal_gl() }.quad_context;
        let gather = pipeline(
            ctx,
            GATHER_FRAGMENT,
            &["Depth", "ShadowMap"],
            vec![
                U::new("ShadowMat", Mat4),
                U::new("Proj", Float4),
                U::new("Eye", Float4),
                U::new("Right", Float4),
                U::new("Up", Float4),
                U::new("Front", Float4),
                U::new("Sun", Float4),
                U::new("Size", Float4),
                U::new("Flames", Float4).array(MAX_FLAMES),
            ],
            Default::default(),
        )?;
        let lit = |ctx: &mut dyn miniquad::RenderingBackend, body: &str, image: &[&str], own: [&str; 2]| {
            let source = format!("{}{}", LIT_HEADER.replace("//VOXELS", VOXEL_GLSL), body);
            let names = ["Proj", "Eye", "Right", "Up", "Front", "Sun", "Size", "SunLight", "Level", "Torch", "Vox", own[0], own[1]];
            let mut uniforms = vec![U::new("ShadowMat", Mat4)];
            uniforms.extend(names.map(|n| U::new(n, Float4)));
            let images = [&["Depth", "ShadowMap", "VoxColor", "VoxLight"], image].concat();
            pipeline(ctx, &source, &images, uniforms, Default::default())
        };
        let bounce = lit(ctx, BOUNCE_FRAGMENT, &["Scene"], ["Mode", "Unused"]);
        let fog = lit(ctx, FOG_FRAGMENT, &[], ["Fog", "FogSky"]);
        let composite = pipeline(
            ctx,
            COMPOSITE_FRAGMENT,
            &["Scene", "Depth", "Gather", "Bloom", "Adapted", "Bounce", "FogMap"],
            vec![
                U::new("Half", Float4),
                U::new("Clip", Float4),
                U::new("Shafts", Float4),
                U::new("Glow", Float4),
                U::new("Eye", Float4),
                U::new("HazeSun", Float4),
                U::new("HazeFar", Float4),
                U::new("View", Float4),
                U::new("ToSun", Float4),
            ],
            Default::default(),
        )?;
        let bloom_down = pipeline(ctx, BLOOM_DOWN, &["Source"], vec![U::new("Texel", Float4)], Default::default())?;
        let add = miniquad::BlendState::new(
            miniquad::Equation::Add,
            miniquad::BlendFactor::One,
            miniquad::BlendFactor::One,
        );
        let bloom_up = pipeline(
            ctx,
            BLOOM_UP,
            &["Source"],
            vec![U::new("Texel", Float4)],
            miniquad::PipelineParams { color_blend: Some(add), ..Default::default() },
        )?;
        let adapt_pipeline = pipeline(
            ctx,
            ADAPT_FRAGMENT,
            &["Scene", "Previous"],
            vec![U::new("Eye", Float4), U::new("Dark", Float4)],
            Default::default(),
        )?;
        // Ekrani kaplayan tek ucgen
        let vb = ctx.new_buffer(
            miniquad::BufferType::VertexBuffer,
            miniquad::BufferUsage::Immutable,
            miniquad::BufferSource::slice(&[-1.0f32, -1.0, 3.0, -1.0, -1.0, 3.0]),
        );
        let ib = ctx.new_buffer(
            miniquad::BufferType::IndexBuffer,
            miniquad::BufferUsage::Immutable,
            miniquad::BufferSource::slice(&[0u16, 1, 2]),
        );
        Some(PostFx {
            gather,
            bounce,
            fog,
            composite,
            bloom_down,
            bloom_up,
            adapt_pipeline,
            adapt: Adapt::new(),
            quad: miniquad::Bindings { vertex_buffers: vec![vb], index_buffer: ib, images: Vec::new() },
            targets: None,
        })
    }

    pub fn texture(&self) -> Option<&Texture2D> {
        self.targets.as_ref().map(|t| &t.texture)
    }

    pub fn release(&mut self) {
        if let Some(t) = self.targets.take() {
            let ctx = unsafe { get_internal_gl() }.quad_context;
            ctx.delete_render_pass(t.output);
            if let Some((pass, ..)) = t.half {
                ctx.delete_render_pass(pass);
            }
            for (pass, _) in t.lit {
                ctx.delete_render_pass(pass);
            }
            for (pass, ..) in t.bloom {
                ctx.delete_render_pass(pass);
            }
        }
    }

    fn ensure(&mut self, size: (u32, u32)) {
        if self.targets.as_ref().is_some_and(|t| t.size == size) {
            return;
        }
        self.release();
        let ctx = unsafe { get_internal_gl() }.quad_context;
        let hs = (size.0.div_ceil(2), size.1.div_ceil(2));
        let gather = ctx.new_render_texture(miniquad::TextureParams {
            width: hs.0,
            height: hs.1,
            format: miniquad::TextureFormat::RGBA16F,
            min_filter: miniquad::FilterMode::Nearest,
            mag_filter: miniquad::FilterMode::Nearest,
            ..Default::default()
        });
        let half_pass = ctx.new_render_pass(gather, None);
        let output_tex = ctx.new_render_texture(miniquad::TextureParams {
            width: size.0,
            height: size.1,
            ..Default::default()
        });
        let output = ctx.new_render_pass(output_tex, None);
        let half = if pass_complete(half_pass).0 {
            Some((half_pass, gather, hs))
        } else {
            unsafe { get_internal_gl() }.quad_context.delete_render_pass(half_pass);
            None
        };
        let mut lit = Vec::new();
        for _ in 0..if half.is_some() { 2 } else { 0 } {
            let ctx = unsafe { get_internal_gl() }.quad_context;
            let texture = ctx.new_render_texture(miniquad::TextureParams {
                width: hs.0,
                height: hs.1,
                format: miniquad::TextureFormat::RGBA16F,
                min_filter: miniquad::FilterMode::Nearest,
                mag_filter: miniquad::FilterMode::Nearest,
                ..Default::default()
            });
            lit.push((ctx.new_render_pass(texture, None), texture));
        }
        let mut bloom = Vec::new();
        let mut level = size;
        for _ in 0..BLOOM_LEVELS {
            level = (level.0.div_ceil(2), level.1.div_ceil(2));
            if level.0.min(level.1) < 4 {
                break;
            }
            let ctx = unsafe { get_internal_gl() }.quad_context;
            let texture = ctx.new_render_texture(miniquad::TextureParams {
                width: level.0,
                height: level.1,
                format: miniquad::TextureFormat::RGBA16F,
                min_filter: miniquad::FilterMode::Linear,
                mag_filter: miniquad::FilterMode::Linear,
                ..Default::default()
            });
            let pass = ctx.new_render_pass(texture, None);
            if !pass_complete(pass).0 {
                unsafe { get_internal_gl() }.quad_context.delete_render_pass(pass);
                break;
            }
            bloom.push((pass, texture, level));
        }
        self.targets = Some(Targets { size, half, lit, bloom, output, texture: Texture2D::from_miniquad_texture(output_tex) });
    }

    /// Otomatik pozlama ve goz uyumunu bir kare ilerletir; kapaliysa ya da
    /// desteklenmiyorsa None, yoksa durumun dokusu.
    fn step_adaptation(&mut self, scene: miniquad::TextureId, frame: &PostFrame) -> Option<miniquad::TextureId> {
        let s = frame.settings;
        let state = self.adapt.as_mut()?;
        if !s.auto_exposure {
            state.last = None;
            return None;
        }
        let now = get_time();
        let first = state.last.is_none_or(|t| now - t > ADAPT_RESTART_SECS);
        state.last = Some(now);
        let previous = state.passes[state.current].1;
        state.current = 1 - state.current;
        let (pass, texture) = state.passes[state.current];
        let on = |b: bool| b as u8 as f32;
        // Isiga ve karanliga alisma goz uyumunun parcalari
        let uniforms = [
            vec4(frame.dt.clamp(0.0, 0.1), on(first), on(s.eye_adaptation), on(s.light_adaptation)),
            vec4(on(s.eye_adaptation && s.dark_adaptation), 0.0, 0.0, 0.0),
        ];
        let ctx = unsafe { get_internal_gl() }.quad_context;
        self.quad.images = vec![scene, previous];
        ctx.begin_pass(Some(pass), miniquad::PassAction::Nothing);
        ctx.apply_pipeline(&self.adapt_pipeline);
        ctx.apply_bindings(&self.quad);
        ctx.apply_uniforms(miniquad::UniformsSource::table(&uniforms));
        ctx.draw(0, 3, 1);
        ctx.end_render_pass();
        Some(texture)
    }

    /// Sahneyi isler; sonuc `texture()`. `depth` yoksa sadece ton esleme.
    pub fn run(
        &mut self,
        scene: miniquad::TextureId,
        depth: Option<miniquad::TextureId>,
        size: (u32, u32),
        frame: &PostFrame,
    ) {
        self.ensure(size);
        unsafe { get_internal_gl() }.flush();
        let adapted = self.step_adaptation(scene, frame);
        let Some(t) = self.targets.as_ref() else {
            return;
        };
        let s = frame.settings;
        let cam = &frame.camera;
        let gl = unsafe { get_internal_gl() };
        let ctx = gl.quad_context;
        let inv = |s: (u32, u32)| vec4(s.0 as f32, s.1 as f32, 1.0 / s.0.max(1) as f32, 1.0 / s.1.max(1) as f32);
        let flames = if s.glow { frame.flames.len().min(MAX_FLAMES) } else { 0 };
        let bloom = super::flame::take_drawn() && s.bloom && !t.bloom.is_empty();
        let half = t.half.filter(|_| s.half() || flames > 0).zip(depth);
        let mut drawn = [false; 2];
        if let Some(((pass, _, _), depth)) = half {
            let front = (cam.target - cam.position).normalize();
            let right = front.cross(cam.up).normalize_or_zero();
            let up = right.cross(front);
            let tan = (cam.fovy * 0.5).tan();
            let uniforms = GatherUniforms {
                shadow: frame.shadow.matrix,
                proj: vec4(tan * cam.aspect.unwrap_or(1.0), tan, cam.z_near, cam.z_far),
                eye: cam.position.extend(s.ao as u8 as f32),
                right: right.extend(s.volumetric as u8 as f32),
                up: up.extend(flames as f32),
                front: front.extend(0.0),
                sun: frame.sky.dir.extend(0.0),
                size: inv(size),
                flames: std::array::from_fn(|i| frame.flames.get(i).copied().unwrap_or_default()),
            };
            self.quad.images = vec![depth, frame.shadow.texture];
            ctx.begin_pass(Some(pass), miniquad::PassAction::Nothing);
            ctx.apply_pipeline(&self.gather);
            ctx.apply_bindings(&self.quad);
            ctx.apply_uniforms(miniquad::UniformsSource::table(&uniforms));
            ctx.draw(0, 3, 1);
            ctx.end_render_pass();
            // Seken isik + temas golgesi, sonra sis
            let l = &frame.light;
            let torch = Vec3::from(l.torch_color).powf(2.2);
            let on = |b: bool| b as u8 as f32;
            let strength = if frame.sunlit { frame.sky.strength } else { 0.0 };
            let day = l.daylight.max(l.min);
            let modes = vec4(on(s.gi), on(s.ssgi), on(s.contact_shadows), 1.0 / tan);
            let fog_sky = frame.tones.far.lerp(frame.tones.top, 0.35).powf(2.2) * (0.35 + 0.65 * day);
            let jobs = [
                (s.bounce(), self.bounce.as_ref(), [modes, Vec4::ZERO], true),
                (s.fog, self.fog.as_ref(), [vec4(frame.fog.density, frame.fog.base, frame.fog.time, strength * day), fog_sky.extend(frame.fog.far)], false),
            ];
            for (i, (wanted, pipeline, own, needs_scene)) in jobs.into_iter().enumerate() {
                let (true, Some(pipeline), Some(v), Some(&(pass, _))) = (wanted, pipeline, frame.voxels, t.lit.get(i)) else {
                    continue;
                };
                let uniforms = LitUniforms {
                    shadow: frame.shadow.matrix,
                    proj: vec4(tan * cam.aspect.unwrap_or(1.0), tan, cam.z_near, cam.z_far),
                    eye: cam.position.extend(0.0),
                    right: right.extend(0.0),
                    up: up.extend(0.0),
                    front: front.extend(0.0),
                    sun: frame.sky.dir.extend(strength),
                    size: inv(size),
                    sun_light: frame.sky.color.powf(2.2).extend(0.0),
                    level: vec4(l.daylight, l.min, l.curve, l.torch),
                    torch: torch.extend(0.0),
                    vox: v.vox,
                    own,
                };
                self.quad.images = vec![depth, frame.shadow.texture, v.color, v.light];
                if needs_scene {
                    self.quad.images.push(scene);
                }
                ctx.begin_pass(Some(pass), miniquad::PassAction::Nothing);
                ctx.apply_pipeline(pipeline);
                ctx.apply_bindings(&self.quad);
                ctx.apply_uniforms(miniquad::UniformsSource::table(&uniforms));
                ctx.draw(0, 3, 1);
                ctx.end_render_pass();
                drawn[i] = true;
            }
        }
        if bloom {
            // Asagi: sahne -> 1/2 -> 1/4 ...; sonra yukari dogru toplanir
            let mut source = (scene, size);
            for (i, &(pass, texture, level)) in t.bloom.iter().enumerate() {
                let texel = inv(source.1);
                let texel = vec4(texel.z, texel.w, (i == 0) as u8 as f32, 0.0);
                self.quad.images = vec![source.0];
                ctx.begin_pass(Some(pass), miniquad::PassAction::Nothing);
                ctx.apply_pipeline(&self.bloom_down);
                ctx.apply_bindings(&self.quad);
                ctx.apply_uniforms(miniquad::UniformsSource::table(&texel));
                ctx.draw(0, 3, 1);
                ctx.end_render_pass();
                source = (texture, level);
            }
            for i in (1..t.bloom.len()).rev() {
                let (_, small, level) = t.bloom[i];
                let texel = inv(level);
                self.quad.images = vec![small];
                ctx.begin_pass(Some(t.bloom[i - 1].0), miniquad::PassAction::Nothing);
                ctx.apply_pipeline(&self.bloom_up);
                ctx.apply_bindings(&self.quad);
                ctx.apply_uniforms(miniquad::UniformsSource::table(&vec4(texel.z, texel.w, 0.0, 0.0)));
                ctx.draw(0, 3, 1);
                ctx.end_render_pass();
            }
        }
        let shafts = if s.volumetric { // Gunduz huzmeler sicak: gokyuzunun ve bulutun beyazindan ayrilir
            let warm = if frame.sky.color.x > frame.sky.color.z { vec3(1.0, 0.86, 0.62) } else { Vec3::ONE };
            frame.sky.color.powf(2.2) * warm * frame.sky.scatter * frame.open
        } else { Vec3::ZERO };
        let uniforms = CompositeUniforms {
            half: inv(t.half.map_or((1, 1), |h| h.2)),
            clip: vec4(cam.z_near, cam.z_far, half.is_some() as u8 as f32, s.aces as u8 as f32),
            // Ne ACES ne otomatik pozlama: goruntunun parlakligi degismez
            shafts: shafts.extend(if s.aces { frame.exposure } else { 1.0 }),
            glow: (vec3(1.0, 0.46, 0.13) * GLOW_STRENGTH).extend(if bloom { BLOOM_STRENGTH } else { 0.0 }),
            eye: vec4(
                adapted.is_some() as u8 as f32,
                (drawn[0] && (s.gi || s.ssgi)) as u8 as f32,
                drawn[1] as u8 as f32,
                (drawn[0] && s.contact_shadows) as u8 as f32,
            ),
            haze_sun: frame.tones.sun.powf(2.2).extend(if s.scattering { HAZE } else { 0.0 }),
            haze_far: frame.tones.far.powf(2.2).extend(frame.air),
            view: {
                let tan = (cam.fovy * 0.5).tan();
                vec4(tan * cam.aspect.unwrap_or(1.0), tan, 0.0, 0.0)
            },
            to_sun: {
                let front = (cam.target - cam.position).normalize();
                let right = front.cross(cam.up).normalize_or_zero();
                let side = vec3(frame.sky.dir.x, 0.0, frame.sky.dir.z).normalize_or_zero();
                vec4(side.dot(right), side.dot(right.cross(front)), side.dot(front), 0.0)
            },
        };
        // Yarim gecis yoksa okunmaz; yine de gecerli bir doku baglanmali
        let gather = half.map_or(frame.shadow.texture, |((_, g, _), _)| g);
        self.quad.images = vec![
            scene,
            depth.unwrap_or(frame.shadow.texture),
            gather,
            if bloom { t.bloom[0].1 } else { frame.shadow.texture },
            adapted.unwrap_or(frame.shadow.texture),
            if drawn[0] { t.lit[0].1 } else { frame.shadow.texture },
            if drawn[1] { t.lit[1].1 } else { frame.shadow.texture },
        ];
        ctx.begin_pass(Some(t.output), miniquad::PassAction::Nothing);
        ctx.apply_pipeline(&self.composite);
        ctx.apply_bindings(&self.quad);
        ctx.apply_uniforms(miniquad::UniformsSource::table(&uniforms));
        ctx.draw(0, 3, 1);
        ctx.end_render_pass();
    }
}

#[cfg(test)]
mod tests {
    use super::exposure_for;

    #[test]
    fn exposure_rises_in_the_dark_and_stays_bounded() {
        assert!(exposure_for(0.1) > exposure_for(0.5) && exposure_for(0.5) > exposure_for(1.0));
        assert!((exposure_for(1.0) - 1.1).abs() < 1e-5);
        assert!(exposure_for(0.0).is_finite() && exposure_for(0.0) < 8.0);
    }
}
