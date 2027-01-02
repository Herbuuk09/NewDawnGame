//! Son islem golgelendiricileri (GLSL); kullanan ve sirasini belirleyen: postfx.rs.

pub(super) const VERTEX: &str = r#"#version 100
attribute vec2 pos;
varying highp vec2 uv;
void main() {
    uv = pos * 0.5 + 0.5;
    gl_Position = vec4(pos, 0.0, 1.0);
}"#;

/// Sahnenin rengi ve derinligi (shader'larda `//SCENE`). Cok ornekli hedef
/// (MSAA) once ayri dokuya indirilmez, ornekleri buradan okunur: 4K'da o kopya
/// dahili ekran kartinda 6 ms surerdi. `MS`: ornek sayisi.
pub(super) const SCENE_GLSL: [&str; 2] = [
    "uniform sampler2D Scene;
uniform sampler2D Depth;
vec3 scene_color(vec2 t) { return texture2D(Scene, t).rgb; }
float scene_depth(vec2 t) { return texture2D(Depth, t).r; }",
    "uniform sampler2DMS SceneMS;
uniform sampler2DMS DepthMS;
ivec2 scene_pixel(vec2 t) { ivec2 size = textureSize(SceneMS); return clamp(ivec2(t * vec2(size)), ivec2(0), size - 1); }
vec3 scene_color(vec2 t) {
    ivec2 p = scene_pixel(t);
    vec3 c = vec3(0.0);
    for (int i = 0; i < MS; i++) c += texelFetch(SceneMS, p, i).rgb;
    return c / float(MS);
}
float scene_depth(vec2 t) { return texelFetch(DepthMS, scene_pixel(t), 0).r; }",
];

/// Suyun altinda kalan sahnenin derinligi, ekran pikseli basina bir: cok
/// ornekli derinligin dort pikselinden en uzagi (kenarda su dipsiz kalmasin)
pub(super) const BEHIND_FRAGMENT: &str = r#"#version 100
precision highp float;
varying highp vec2 uv;
uniform sampler2DMS DepthMS;
void main() {
    ivec2 p = ivec2(gl_FragCoord.xy) * 2;
    float d = 0.0;
    for (int i = 0; i < 4; i++) d = max(d, texelFetch(DepthMS, p + ivec2(i & 1, i >> 1), 0).r);
    gl_FragColor = vec4(d, uv, 1.0);
}"#;

/// Dusuk cozunurluk: GATHER'in pikselleriyle ayni yerlerden sahnenin rengi
/// (dogrusal) ve uzakligi (el: 0). Dagitilmis ornekler (ortam golgesi, seken
/// isik) 4K dokulardan degil buradan okur: ekran kartinin onbellegine sigar.
pub(super) const NEAR_FRAGMENT: &str = r#"#version 100
precision highp float;
varying highp vec2 uv;
//SCENE
uniform vec4 Proj; // x: renk de gerekli, z, w: yakin, uzak
uniform vec4 Size; // tam cozunurluk (piksel), 1 / tam cozunurluk
void main() {
    vec2 t = (floor(uv * Size.xy) + 0.5) * Size.zw;
    float d = scene_depth(t);
    float z = d < 0.0501 ? 0.0 : min(Proj.z * Proj.w / (Proj.w - d * (Proj.w - Proj.z)), 60000.0);
    gl_FragColor = vec4(0.0, 0.0, 0.0, z);
    if (Proj.x > 0.5) gl_FragColor.rgb = pow(clamp(scene_color(t), 0.0, 1.6), vec3(2.2));
}"#;

/// Dusuk cozunurluk (postfx.rs `light_divisor`). Cikis: r = aciklik (1 = golgesiz), g = havadaki isik,
/// b = kameraya uzaklik (birlestirmede kenarlari korumak icin), a = mesale halesi
pub(super) const GATHER_FRAGMENT: &str = r#"#version 100
precision highp float;
varying highp vec2 uv;
//SCENE
uniform sampler2D ShadowMap;
uniform sampler2D Near; // NEAR_FRAGMENT
uniform vec4 Grid;      // onun boyu (piksel), 1 / boyu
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
    return ray(t) * linear_z(scene_depth(t));
}
// 4x4'luk tekrar eden gurultu: 4x4 ortalama (SMOOTH) tam yok eder
float grain4() {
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
    vec3 n = cross(dx, dy);
    n /= max(length(n), 1e-12);
    vec2 reach = min(vec2(AO_RADIUS) / (z * 2.0 * Proj.xy), vec2(0.2));
    float sum = 0.0;
    for (int i = 0; i < 14; i++) {
        float f = (float(i) + noise) / 14.0;
        float a = float(i) * 2.39996 + noise * 6.28318;
        vec2 s = t + vec2(cos(a), sin(a)) * reach * f;
        s = (floor(s * Grid.xy) + 0.5) * Grid.zw;
        float far = texture2D(Near, s).a;
        if (far <= 0.0) continue;
        vec3 v = ray((floor(s * Size.xy) + 0.5) * px) * far - p;
        float vv = dot(v, v);
        float w = max(1.0 - vv / (AO_RADIUS * AO_RADIUS), 0.0);
        sum += w * max(dot(v, n) - 0.02 - 0.002 * z, 0.0) / sqrt(vv + 0.001);
    }
    float ao = clamp(1.0 - sum / 14.0 * 2.4, 0.0, 1.0);
    return mix(ao, 1.0, smoothstep(40.0, 80.0, z));
}

float light_shafts(vec3 dir, float len, float noise) {
    float c = dot(dir, Sun.xyz);
    // Sondaki carpan burada sifirdir
    if (c <= 0.05) return 0.0;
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
    float phase = 0.51 / pow(max(1.49 - 1.4 * c, 0.02), 1.5) / 5.6;
    // Kaynagin tam onunde patlayip onu ortmesin: en cok ~0.4. Ters yanda hic
    // yok: golgeler orada karsi noktada birlesir, ikinci bir kaynak gibi durur
    return amount * phase / (1.0 + phase * 1.3) * 1.5 * smoothstep(0.05, 0.60, c);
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
    float d = scene_depth(t);
    float noise = grain4();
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

/// Dusuk cozunurluk. rgb: bloklardan (voxel cone tracing) ve ekrandaki komsu
/// yuzeylerden (SSGI) seken isik, yuzeyin kendi isigina orani; a: temas
/// golgesinde kalan dogrudan isik (1 = golge yok)
pub(super) const BOUNCE_FRAGMENT: &str = r#"
uniform sampler2D Near; // NEAR_FRAGMENT
uniform vec4 Mode; // voxel GI, SSGI, contact shadow acik
uniform vec4 Grid; // Near'in boyu (piksel), 1 / boyu

// Yarim kureye bes koni: hucreler uzaklastikca buyur. Yandaki dordun karsilikli
// ikisi bir pikselde, oteki ikisi komsusunda: 4x4 bulaniklastirma birlestirir
// Isik, carpilan blogun kendisinden degil koninin geldigi bos hucreden okunur
// (`own`: yuzeyin onundeki hucre): ince duvarin disindaki gun isigi iceri sizmaz
vec3 cone_trace(vec3 p, vec3 n, vec2 own, float noise) {
    vec3 a = normalize(abs(n.y) < 0.9 ? cross(n, vec3(0.0, 1.0, 0.0)) : vec3(1.0, 0.0, 0.0));
    vec3 b = cross(n, a);
    vec3 sum = vec3(0.0);
    vec3 from = p + n * 0.55;
    vec3 home = floor(p + n * 0.5 + 0.5);
    vec3 grain = vec3(0.8192, 0.6711, 0.5497) * (noise * 16.0);
    float angle = (noise + mod(floor(noise * 16.0), 2.0)) * 1.5707963;
    vec2 turn = vec2(cos(angle), sin(angle));
    for (int i = 0; i < 3; i++) {
        vec3 d = i == 2 ? n : normalize(n * 0.62 + (a * turn.x + b * turn.y) * 0.78);
        turn = -turn;
        float weight = i == 2 ? 0.28 : 0.36;
        float left = 1.0;
        float t = 0.55 + noise * 0.6;
        vec3 last = home;
        vec2 seen = own;
        for (int k = 0; k < 9; k++) {
            float width = t * 0.8;
            float level = width < 1.4 ? 0.0 : (width < 3.2 ? 1.0 : 2.0);
            float size = level < 0.5 ? 1.0 : (level < 1.5 ? 2.0 : 4.0);
            // Okuma yeri hucre icinde dagitilir: 4x4 bulaniklastirinca hucreler
            // arasi yumusak gecer, yuzeyde hucre siniri gorunmez
            vec3 spread = fract(grain + float(k) * 0.37 + float(i) * 0.71) - 0.5;
            vec3 cell = floor(from + d * t + spread * size + 0.5);
            if (left < 0.05 || !vox_inside(cell)) break;
            // rgb: dolu hucrede renk, bos hucrede isik (voxels.rs pack)
            vec4 block = vox_color(cell, 0.0);
            // Icinde durdugu bos kup kaba hucreyi de kaplar (voxels.rs)
            bool hollow = false;
            if (block.a < 0.5) {
                hollow = block.b * 255.0 + 0.5 > size;
                // Isik blok basina en cok bir seviye (1/15) degisir; aradaki
                // bloktan cok artiyorsa iki okuma arasinda bir duvar atlanmistir
                if (max(block.r - seen.x, block.g - seen.y) > (dot(abs(cell - last), vec3(1.0)) + 0.5) / 15.0) break;
                seen = block.rg;
                last = cell;
            }
            if (!hollow && level > 0.5) block = vox_color(cell, level);
            if (!hollow && block.a > 0.02) {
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
        s = (floor(s * Grid.xy) + 0.5) * Grid.zw;
        vec4 there = texture2D(Near, s);
        if (there.a <= 0.0) continue;
        vec3 v = ray((floor(s * Size.xy) + 0.5) * Size.zw) * there.a - p;
        float vv = dot(v, v);
        float w = max(1.0 - vv / (REACH * REACH), 0.0) * max(dot(v, n) / sqrt(vv + 0.01) - 0.08, 0.0);
        sum += there.rgb * w;
    }
    return sum / 12.0 * 1.3;
}

// Isiga dogru kisa bir yol: golge haritasinin kacirdigi temas yerleri
float contact(vec3 p, vec3 n, float z, float noise) {
    float reach = 0.28 + 0.012 * z;
    vec3 from = p + n * (0.012 + 0.002 * z);
    for (int i = 0; i < 12; i++) {
        vec3 at = from + Sun.xyz * (reach * (float(i) + noise) / 12.0);
        float depth = dot(at, Front.xyz);
        vec2 s = vec2(dot(at, Right.xyz) / Proj.x, dot(at, Up.xyz) / Proj.y) / depth * 0.5 + 0.5;
        if (s.x < 0.0 || s.y < 0.0 || s.x > 1.0 || s.y > 1.0) return 1.0;
        float d = scene_depth(s);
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
    float d = scene_depth(t);
    gl_FragColor = vec4(0.0, 0.0, 0.0, 1.0);
    if (d < HAND_DEPTH || d > 0.99999) return;
    float noise = grain4();
    float z = linear_z(d);
    vec3 p = ray(t) * z;
    vec3 n = surface(t, p);
    vec3 at = p + Eye.xyz;
    vec3 light = vec3(0.0);
    if (Mode.y > 0.5 && z < 60.0) light += screen_bounce(t, p, n, z, noise);
    // Yuzeyin kendi isigi: bolununce geriye yuzeyin rengiyle carpilacak oran kalir
    vec3 cell = floor(at + n * 0.5 + 0.5);
    vec2 own = vox_inside(cell) ? texture2D(VoxLight, vox_uv(cell, 0.0)).rg : vec2(1.0, 0.0);
    // Koniler ~10 blok ileriyi okur: hacmin kenarindan once biter
    float close = vox_near(at, Eye.xyz, 30.0, 44.0);
    if (Mode.x > 0.5 && close > 0.0) light += cone_trace(at, n, own, noise) * close;
    own = mix(vec2(1.0, 0.0), own, close);
    // Golge burada hesaba katilmaz: haritadan sert okunan golge, cizilen yumusak
    // golgeyle ust uste gelmez ve kenarinda parlak bir cerceve birakirdi
    light /= lit_open(own, max(dot(n, Sun.xyz), 0.0) * 0.5) + 0.02;
    float shade = 1.0;
    if (Mode.z > 0.5 && Sun.w > 0.0 && z <= 40.0 && dot(n, Sun.xyz) >= 0.05) {
        // Golgenin kenarinda birden kesilmesin
        vec3 a = normalize(abs(n.y) < 0.9 ? cross(n, vec3(0.0, 1.0, 0.0)) : vec3(1.0, 0.0, 0.0)) * 0.14;
        vec3 b = cross(n, a);
        vec3 q = at + n * 0.03;
        float sun = (sunny(q + a + b) + sunny(q + a - b) + sunny(q - a + b) + sunny(q - a - b)) * 0.25;
        if (sun > 0.0) shade = mix(1.0, contact(p, n, z, noise), sun * Sun.w);
    }
    gl_FragColor = vec4(min(light, vec3(1.6)), shade);
}"#;

/// Dusuk cozunurluk, volumetrik sis: bakis isini boyunca Gunes'i (golge
/// haritasiyla), gokyuzunu ve mesaleleri (voxel isigiyla) toplar.
/// rgb: sisten gelen isik (dogrusal), a: sisin gecirdigi
pub(super) const FOG_FRAGMENT: &str = r#"
uniform vec4 Fog;    // yogunluk, taban yuksekligi, zaman (sn), Gunes'in gucu
uniform vec4 FogSky; // gokyuzunun rengi (dogrusal); w: uzaktaki sisin yogunlugu

const float FOG_END = 80.0;

// Ruzgarla suzulen yumusak obekler
float clumps(vec3 p) {
    vec3 q = vec3(p.x + Vox.z + Fog.z * 0.45, p.y, p.z + Vox.w) * 0.0490874; // 128 blokta tekrar
    float a = sin(q.x * 2.0 + sin(q.z * 3.0 + Fog.z * 0.05) * 1.3) * sin(q.z * 2.0 + sin(q.x) * 1.7);
    float b = sin(q.x * 5.0 - q.z * 4.0 + q.y * 6.0 + Fog.z * 0.11);
    return clamp(0.75 + 0.25 * a + 0.12 * b, 0.35, 1.2);
}

void main() {
    vec2 t = (floor(uv * Size.xy) + 0.5) * Size.zw;
    float d = scene_depth(t);
    gl_FragColor = vec4(0.0, 0.0, 0.0, 1.0);
    if (d < HAND_DEPTH) return;
    vec3 r = ray(t);
    float len = length(r);
    r /= len;
    float limit = min(linear_z(d) * len, FOG_END);
    float noise = grain4();
    float c = dot(r, Sun.xyz);
    float phase = 0.35 + 0.51 / pow(max(1.49 - 1.4 * c, 0.02), 1.5) * 0.35;
    // Sisteki golge cizgileri (huzme) yalnizca kaynaga dogru; baska yanda sis duz aydinlanir
    float toward = smoothstep(0.05, 0.65, c);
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
        vec2 l = vec2(p.y < 0.0 ? 0.0 : 1.0, 0.0);
        float close = vox_near(p, Eye.xyz, 36.0, 52.0);
        if (close > 0.0 && vox_inside(cell)) {
            // Duvarin icine denk gelen okuma disarinin isigini tasimasin
            vec4 v = vox_color(cell, 0.0);
            l = mix(l, v.a > 0.5 ? vec2(0.0) : v.rg, close);
        }
        // Yakindaki sis saate bagli, uzaktaki hep ayni; arasi yavas gecer ki
        // kameranin cevresinde sissiz bir balon secilmesin
        float reach = length(p - Eye.xyz);
        float thick = max(Fog.x, FogSky.w * smoothstep(8.0, 76.0, reach));
        // Uzaktaki sis kamerayla gelir: golge ona duserse oyuncu yururken
        // golge de kayar. Golge yalnizca yerinde duran sabah sisinde.
        float still = toward * SunLight.w * Fog.x / max(thick, 0.000001) * (1.0 - smoothstep(50.0, 78.0, reach));
        float density = thick * exp(-max(p.y - Fog.y, 0.0) / 11.0) * clumps(p) * mix(0.35, 1.0, l.r);
        float pass = exp(-density * size);
        vec3 light = FogSky.rgb * pow(l.r, 2.0) + Torch.rgb * pow(l.g, 3.0) * 0.55;
        if (Fog.w > 0.0) light += SunLight.rgb * ((still > 0.02 ? mix(0.6, sunny(p - Sun.xyz * 0.8), still) : 0.6) * smoothstep(0.0, 0.5, l.r) * phase * Fog.w);
        sum += light * (left * (1.0 - pass));
        left *= pass;
    }
    // Uzakta birden bitmez: pus devralir
    gl_FragColor = vec4(sum, left);
}"#;

/// Yukaridaki iki gecisin ortak basi: derinlik, golge haritasi, voxel hacmi
pub(super) const LIT_HEADER: &str = r#"#version 100
precision highp float;
varying highp vec2 uv;
//SCENE
uniform sampler2D ShadowMap;
uniform mat4 ShadowMat;
uniform vec4 Proj;     // tan(yatay/2), tan(dikey/2), yakin, uzak
uniform vec4 Eye;
uniform vec4 Right;
uniform vec4 Up;
uniform vec4 Front;
uniform vec4 Sun;      // isiga dogru; w: golge haritasi var ve kaynagin gucu
uniform vec4 Size;
uniform vec4 SunLight; // dogrudan isigin rengi (dogrusal); w: kamera golgede 0..1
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
    return ray(t) * linear_z(scene_depth(t));
}
float grain4() {
    vec2 p = mod(floor(gl_FragCoord.xy), 4.0);
    return fract(mod(p.x * 5.0 + p.y * 7.0 + p.x * p.y * 3.0, 16.0) / 16.0 + 0.03125);
}
// Yuzeyin yonu; her eksende derinligi yakin olan komsudan (kenarda bozulmaz)
vec3 surface(vec2 t, vec3 p) {
    vec3 l = p - at_depth(t - vec2(Size.z, 0.0));
    vec3 r = at_depth(t + vec2(Size.z, 0.0)) - p;
    vec3 b = p - at_depth(t - vec2(0.0, Size.w));
    vec3 u = at_depth(t + vec2(0.0, Size.w)) - p;
    vec3 n = cross(dot(l, l) < dot(r, r) ? l : r, dot(b, b) < dot(u, u) ? b : u);
    return n / max(length(n), 1e-12);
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
pub(super) const BLOOM_DOWN: &str = r#"#version 100
precision highp float;
varying highp vec2 uv;
uniform sampler2D Source;
uniform vec4 Texel; // 1 / kaynak boyu, ilk gecis
vec3 tap(float x, float y) {
    vec3 c = texture2D(Source, uv + vec2(x, y) * Texel.xy).rgb;
    if (Texel.z < 0.5) return c;
    float m = max(c.r, max(c.g, c.b));
    if (m <= 2.2) return vec3(0.0);
    return pow(max(c * (2.0 / m), 0.0), vec3(2.2)) * smoothstep(2.2, 3.0, m);
}
void main() {
    vec3 c = tap(0.0, 0.0) * 0.125;
    c += (tap(-1.0, -1.0) + tap(1.0, -1.0) + tap(-1.0, 1.0) + tap(1.0, 1.0)) * 0.125;
    c += (tap(-2.0, 0.0) + tap(2.0, 0.0) + tap(0.0, -2.0) + tap(0.0, 2.0)) * 0.0625;
    c += (tap(-2.0, -2.0) + tap(2.0, -2.0) + tap(-2.0, 2.0) + tap(2.0, 2.0)) * 0.03125;
    gl_FragColor = vec4(c, 1.0);
}"#;

/// Bloom buyutme: 3x3 cadir suzgeci; bir ust seviyenin ustune eklenir. Cadir,
/// ayrilabilir 4 pikseldir: dort ara nokta okumasi dokuz okumanin aynisini verir.
pub(super) const BLOOM_UP: &str = r#"#version 100
precision highp float;
varying highp vec2 uv;
uniform sampler2D Source;
uniform vec4 Texel; // kaynagin boyu (piksel), 1 / boyu
void main() {
    vec2 p = uv * Texel.xy - 0.5;
    vec2 i = floor(p);
    vec2 f = p - i;
    vec2 g0 = 0.75 - 0.5 * f;
    vec2 g1 = 0.25 + 0.5 * f;
    vec2 a = (i - 0.5 + (0.5 - 0.25 * f) / g0) * Texel.zw;
    vec2 b = (i + 1.5 + 0.25 * f / g1) * Texel.zw;
    vec3 c = (texture2D(Source, a).rgb * g0.x + texture2D(Source, vec2(b.x, a.y)).rgb * g1.x) * g0.y
           + (texture2D(Source, vec2(a.x, b.y)).rgb * g0.x + texture2D(Source, b).rgb * g1.x) * g1.y;
    gl_FragColor = vec4(c, 1.0);
}"#;

/// Pozlama olcumunun ilk adimi: 16x9 hedef, piksel basina sahnenin 4x4
/// yeri. Hepsi tek pikselde okununca (2304 okuma arka arkaya) ekran karti bekler.
pub(super) const MEASURE_FRAGMENT: &str = r#"#version 100
precision highp float;
varying highp vec2 uv;
//SCENE
void main() {
    vec2 cell = floor(gl_FragCoord.xy) * 4.0;
    float sum = 0.0;
    for (int y = 0; y < 4; y++) {
        for (int x = 0; x < 4; x++) {
            vec2 t = (cell + vec2(float(x), float(y)) + 0.5) / vec2(64.0, 36.0);
            vec3 c = clamp(scene_color(t), 0.0, 2.0);
            float luma = dot(pow(c, vec3(2.2)), vec3(0.2126, 0.7152, 0.0722));
            vec2 e = t - 0.5;
            sum += (0.25 + exp(-7.0 * dot(e, e))) * log2(luma + 0.0002);
        }
    }
    // Yari hassasiyetli sayi: kaba + ince iki parca
    float hi = floor(sum * 4.0) / 4.0;
    gl_FragColor = vec4(hi, sum - hi, 0.0, 1.0);
}"#;

/// Otomatik pozlama + goz uyumu. 1x1 hedefe cizilir: sahnenin (ortasi agir
/// basan) ortalama parlakligini olcer, onceki karenin durumundan yeni duruma
/// yaklasir. Cikis: rg = pozlama (log2), ba = karanliga alisma (0..1). Yari
/// hassasiyetli sayi kucuk adimlari yutar; her deger kaba + ince iki parca.
pub(super) const ADAPT_FRAGMENT: &str = r#"#version 100
precision highp float;
varying highp vec2 uv;
uniform sampler2D Cells; // MEASURE
uniform sampler2D Previous;
uniform vec4 Eye;  // gecen sure (sn), bastan basla, goz uyumu, isiga alisma
uniform vec4 Dark; // karanliga alisma; y: su altinda suyun parlakligi (0: su disinda); z: olcum agirliklarinin toplami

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
    for (int y = 0; y < 9; y++) {
        for (int x = 0; x < 16; x++) {
            vec4 c = texture2D(Cells, (vec2(float(x), float(y)) + 0.5) / vec2(16.0, 9.0));
            sum += c.r + c.g;
        }
    }
    // Gozun ulasmak istedigi pozlama (log2; +1 = iki kat aydinlik)
    float seen = sum / Dark.z;
    // Su altinda goz suyun kendi parlakligina alisir: dibe ya da yuzeye bakmak
    // goruntuyu acip karartmaz
    if (Dark.y > 0.0) seen = mix(seen, log2(Dark.y + 0.0002), 0.8);
    float want = clamp(0.1375 - COMPENSATE * (seen - log2(DAY_LUMA)), -1.3, 3.8);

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

/// Isik gecislerinin 4x4'luk gurultusunu yok eder: 4x4 komsu ortalamasi, ayni
/// uzakliktakiler agir basar. Ortalamanin yeri pikselin sag ust kosesidir.
pub(super) const SMOOTH_FRAGMENT: &str = r#"#version 100
precision highp float;
varying highp vec2 uv;
uniform sampler2D Gather;
uniform sampler2D Source;
uniform vec4 Half; // boy (piksel), 1 / boy
uniform vec4 Mode; // x: Source, Gather'in kendisi (uzaklik kanali korunur)
void main() {
    vec2 base = floor(uv * Half.xy);
    float z = texture2D(Gather, (base + 0.5) * Half.zw).b;
    vec4 sum = vec4(0.0);
    float total = 0.0;
    for (int y = -1; y <= 2; y++) {
        for (int x = -1; x <= 2; x++) {
            vec2 near = (base + vec2(float(x), float(y)) + 0.5) * Half.zw;
            float w = exp(-abs(texture2D(Gather, near).b - z) / (0.05 + 0.03 * z)) + 0.00001;
            sum += texture2D(Source, near) * w;
            total += w;
        }
    }
    sum /= total;
    gl_FragColor = Mode.x > 0.5 ? vec4(sum.rg, z, sum.a) : sum;
}"#;

/// `SMOOTH_FRAGMENT`in ucu bir arada: agirliklar bir kez hesaplanir. Yeni
/// GLSL (coklu cikis) ister; yoksa uc ayri gecis. Gecislerin yarisi bu karede
/// yenilenmediyse (postfx.rs `Past`) onceki karedeki yerinden okunur.
pub(super) const SMOOTH_ALL_FRAGMENT: &str = r#"#version 100
precision highp float;
varying highp vec2 uv;
uniform sampler2D Gather;
uniform sampler2D Bounce;
uniform sampler2D FogMap;
uniform sampler2D Near; // bu karenin ve oncekinin uzakliklari (a)
uniform sampler2D NearPast;
uniform vec4 Half; // boy (piksel), 1 / boy
uniform vec4 Mode; // seken isik var, sis var; onceki kareden: Gather ile FogMap, Bounce
uniform mat4 Back; // (ekran yeri * uzaklik, uzaklik) -> onceki karede ayni sey
layout(location = 0) out vec4 out_gather;
layout(location = 1) out vec4 out_bounce;
layout(location = 2) out vec4 out_fog;

vec3 g = vec3(0.0);
vec4 b = vec4(0.0);
vec4 f = vec4(0.0);

void add(ivec2 at, float w, bool own, bool rest) {
    if (own) g += texelFetch(Gather, at, 0).rga * w;
    if (rest && Mode.x > 0.5) b += texelFetch(Bounce, at, 0) * w;
    if (own && Mode.y > 0.5) f += texelFetch(FogMap, at, 0) * w;
}

void main() {
    ivec2 base = ivec2(gl_FragCoord.xy);
    ivec2 top = ivec2(Half.xy) - 1;
    float z = texelFetch(Near, base, 0).a;
    float k = -1.0 / (0.05 + 0.03 * z);
    bool old_own = Mode.z > 0.5;
    bool old_rest = Mode.w > 0.5;
    float total = 0.0;
    for (int y = -1; y <= 2; y++) {
        for (int x = -1; x <= 2; x++) {
            ivec2 at = clamp(base + ivec2(x, y), ivec2(0), top);
            float w = exp(abs(texelFetch(Near, at, 0).a - z) * k) + 0.00001;
            add(at, w, !old_own, !old_rest);
            total += w;
        }
    }
    float past = total;
    if (old_own || old_rest) {
        // Yuzeyin onceki karedeki yeri. El kamerayla gelir: yerinde durur
        vec2 from = vec2(base);
        float far = z;
        if (z > 0.0) {
            vec4 p = Back * vec4((uv * 2.0 - 1.0) * z, z, 1.0);
            if (p.z > 0.0) {
                from = floor(((p.xy / p.z * 0.5 + 0.5) * Half.xy - 0.5) * 16.0 + 0.5) / 16.0;
                far = p.z;
            }
        }
        // Dort pikselin gurultusu her kaymada tam ortalansin: pencere hep 4
        // piksel, kesirli yerde kenarlari yarim
        vec2 first = floor(from);
        vec2 part = from - first;
        past = 0.0;
        for (int y = -1; y <= 3; y++) {
            float wy = y < 0 ? 1.0 - part.y : (y > 2 ? part.y : 1.0);
            if (wy <= 0.0) continue;
            for (int x = -1; x <= 3; x++) {
                float wx = x < 0 ? 1.0 - part.x : (x > 2 ? part.x : 1.0);
                if (wx <= 0.0) continue;
                ivec2 at = clamp(ivec2(first) + ivec2(x, y), ivec2(0), top);
                float w = (exp(abs(texelFetch(NearPast, at, 0).a - far) * k) + 0.00001) * wx * wy;
                add(at, w, old_own, old_rest);
                past += w;
            }
        }
    }
    g /= old_own ? past : total;
    out_gather = vec4(g.xy, z, g.z);
    out_bounce = b / (old_rest ? past : total);
    out_fog = f / (old_own ? past : total);
}"#;

/// Birlestirme. `SIDE`: cikisin bir pikseline dusen sahne pikseli (kenar
/// basina). Sahne ekranin iki katiysa (kalite) dort piksel burada ortalanir:
/// dusuk cozunurluklu isik bir kez okunur, ekrana 4K ara goruntu yazilmaz.
pub(super) const COMPOSITE_FRAGMENT: &str = r#"#version 100
precision highp float;
//SIDE
varying highp vec2 uv;
//SCENE
uniform sampler2D Gather;
uniform sampler2D Bloom;
uniform sampler2D Adapted;
uniform vec4 Half;   // isik gecislerinin boyu (piksel), 1 / boyu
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
uniform vec4 Full;    // sahnenin boyu (piksel), 1 / boyu
uniform vec4 Water;   // su altinda: derin suyun rengi (dogrusal), w: yogunluk (0: su disinda)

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

// Ekran pikselinin sahnedeki pikselleri
const int SIDES = int(SIDE);
const int COUNT = SIDES * SIDES;

bool low;
bool lit;
bool misty;
float exposure;
float rods;
float flame;
float crush;
vec2 base;
mat4 gather;
mat4 bounces;
mat4 fogs;
// Isik gecislerinin bir yere katkisi: renk * mul + add, sonra huzme ve hale
vec3 mul;
vec3 add;
vec3 glare;
vec3 halo;
vec3 bloom;

void around(vec2 at, float d, float z) {
    // Ayni uzakliktaki komsular agir basar: kenar kalir
    vec2 part = clamp(at * Half.xy - 1.0 - base, 0.0, 1.0);
    vec2 a = 1.02 - part;
    vec2 b = part + 0.02;
    vec4 away = vec4(gather[0].b, gather[1].b, gather[2].b, gather[3].b);
    vec4 w = (exp(-abs(away - z) / (0.05 + 0.03 * z)) + 0.00001) * vec4(a.x * a.y, b.x * a.y, a.x * b.y, b.x * b.y);
    w /= dot(w, vec4(1.0));
    vec4 air = gather * w;
    mul = vec3(pow(air.r, 1.6));
    add = vec3(0.0);
    if (lit) {
        vec4 bounce = bounces * w;
        mul *= (1.0 + bounce.rgb * 0.6) * mix(1.0, 0.42, 1.0 - bounce.a);
    }
    if (HazeSun.w > 0.0 && d < 0.999999 && z > 0.0) {
        // Atmosfer sacilmasi: uzaktaki dagdan gelen isigin mavisi once
        // kaybolur, yerine havanin kendi rengi gelir
        vec3 dir = vec3((at * 2.0 - 1.0) * View.xy, 1.0);
        float slant = length(dir);
        float side = dot(dir, ToSun.xyz) / slant * 0.5 + 0.5;
        vec3 pass = exp(-vec3(0.55, 0.85, 1.5) * (HazeSun.w * max(slant * z - 12.0, 0.0)));
        mul *= pass;
        add = mix(HazeFar.rgb, HazeSun.rgb, side * side) * (1.0 - pass) * HazeFar.w;
    }
    if (misty) {
        vec4 fog = fogs * w;
        mul *= fog.a;
        add = add * fog.a + fog.rgb;
    }
    glare = Shafts.rgb * air.g;
    halo = Glow.rgb * air.a * flame;
}

// Sahnenin rengi (gama) -> ekrandaki renk (gama)
vec3 tone(vec3 c, vec2 at, float z) {
    float peak = max(c.r, max(c.g, c.b));
    if (peak > 2.0) c *= crush / peak;
    c = pow(c, vec3(2.2));
    float raw = dot(c, vec3(0.2126, 0.7152, 0.0722));
    if (low) {
        c = c * mul + add;
        // Parlak yere (Gunes'in kendisi) eklenen pus onu soldurmasin
        c += glare * (1.0 - 0.95 * clamp(c, 0.0, 1.0)) + halo;
    }
    if (Water.w > 0.0) {
        // Su kirmiziyi once yutar; uzak, suyun kendi renginde kaybolur
        vec3 pass = exp(-vec3(2.0, 1.1, 0.9) * (Water.w * z * length(vec3((at * 2.0 - 1.0) * View.xy, 1.0))));
        c = c * pass + Water.rgb * (1.0 - pass);
    }
    c = (c + bloom) * exposure;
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
    return pow(clamp(c, 0.0, 1.0), vec3(1.0 / 2.2));
}

void main() {
    exposure = Shafts.w;
    rods = 0.0;
    if (Eye.x > 0.5) {
        vec4 a = texture2D(Adapted, vec2(0.5));
        exposure = exp2(a.r + a.g);
        rods = a.b + a.a;
        // ACES'siz egri daha aydinlik: gunduz ayni parlaklikta kalsin
        if (Clip.w < 0.5) exposure /= 1.1;
    }
    // Karanliga alisan goz (yuksek pozlama) haleyi patlatmasin
    flame = pow(max(exposure, 0.1), -0.6);
    // Alevler bloom'a isaret olsun diye cok parlak cizilir: ekranda 2'ye iner
    // (karanliga alisan gozde daha da az: rengi beyaza patlamasin)
    crush = 2.0 * min(pow(flame, 0.6), 1.0);
    low = Clip.z > 0.5;
    lit = Eye.y + Eye.w > 0.5;
    misty = Eye.z > 0.5;
    vec2 first = floor(gl_FragCoord.xy) * SIDE;
    vec2 middle = (first + SIDE * 0.5) * Full.zw;
    // Isik gecislerinin dort komsusu. Gurultusu alinmis (SMOOTH) piksel, sag
    // ust kosesinin degeridir. Blogun butun pikselleri ayni dordunu kullanir
    base = floor(middle * Half.xy - 1.0);
    gather = bounces = fogs = mat4(0.0);
    if (low) {
        vec2 p = (base + 0.5) * Half.zw;
        vec2 q = (base + 1.5) * Half.zw;
        gather = mat4(texture2D(Gather, p), texture2D(Gather, vec2(q.x, p.y)), texture2D(Gather, vec2(p.x, q.y)), texture2D(Gather, q));
        if (lit) bounces = mat4(texture2D(Bounce, p), texture2D(Bounce, vec2(q.x, p.y)), texture2D(Bounce, vec2(p.x, q.y)), texture2D(Bounce, q));
        if (misty) fogs = mat4(texture2D(FogMap, p), texture2D(FogMap, vec2(q.x, p.y)), texture2D(FogMap, vec2(p.x, q.y)), texture2D(FogMap, q));
    }
    // Bloom'un pikseli cikisinkiyle ayni ya da ondan buyuk
    bloom = Glow.w > 0.0 ? texture2D(Bloom, middle).rgb * Glow.w * flame : vec3(0.0);
    // Doku ve isik degerleri ekran (gama) uzayinda
    vec3 c[COUNT];
    float d[COUNT];
    float z[COUNT];
    vec3 dark = vec3(1e9);
    vec3 bright = vec3(0.0);
    vec3 mean = vec3(0.0);
    float near = 1e9;
    float far = 0.0;
    for (int i = 0; i < COUNT; i++) {
        vec2 at = (first + vec2(mod(float(i), 2.0), floor(float(i) * 0.5)) + 0.5) * Full.zw;
        c[i] = max(scene_color(at), 0.0);
        d[i] = low || Water.w > 0.0 ? scene_depth(at) : 1.0;
        z[i] = d[i] < HAND_DEPTH ? 0.0 : min(Clip.x * Clip.y / (Clip.y - d[i] * (Clip.y - Clip.x)), 60000.0);
        dark = min(dark, c[i]);
        bright = max(bright, c[i]);
        mean += c[i] / float(COUNT);
        near = min(near, z[i]);
        far = max(far, z[i]);
    }
    // Ayni yuzeydeki pikseller isigi bir kez hesaplar: egim ortalamada zaten sonup
    // gider. Renkleri de ayniysa (bloklarin iri pikselleri) ton da bir kez
    bool level = far - near < 0.25 * (0.05 + 0.03 * near);
    vec3 spread = bright - dark;
    if (low && level) around(middle, d[0], (near + far) * 0.5);
    vec3 shown = vec3(0.0);
    if (level && max(spread.r, max(spread.g, spread.b)) < 0.08) {
        shown = tone(mean, middle, near);
    } else {
        for (int i = 0; i < COUNT; i++) {
            vec2 at = (first + vec2(mod(float(i), 2.0), floor(float(i) * 0.5)) + 0.5) * Full.zw;
            if (low && !level) around(at, d[i], z[i]);
            shown += tone(c[i], at, z[i]) / float(COUNT);
        }
    }
    // 8 bite inerken gokyuzunde serit olusmasin
    float n = fract(52.9829189 * fract(dot(gl_FragCoord.xy, vec2(0.06711056, 0.00583715))));
    gl_FragColor = vec4(shown + (n - 0.5) / 255.0, 1.0);
}"#;
