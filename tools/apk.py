"""Oyunun deneme APK'sini cikarir (arm64, Android 8+).

    python tools/apk.py

Gerekenler: Android SDK (ANDROID_HOME ya da C:/Android/Sdk; build-tools,
platform, ndk), JDK, `rustup target add aarch64-linux-android`, Pillow.
Imza anahtari bu bilgisayarda uretilir ve depoya girmez: ayni anahtar
kaldikca yeni APK eskisinin ustune kurulur, kayitlar silinmez.
"""
import os
import re
import shutil
import subprocess
import sys
import zipfile
from pathlib import Path

from yayinla import MODELLER

KOK = Path(__file__).resolve().parent.parent
YAPIM = Path(os.environ["LOCALAPPDATA"]) / "NewDawnBuild"
CIKTI = YAPIM / "android"
SDK = Path(os.environ.get("ANDROID_HOME") or "C:/Android/Sdk")
HEDEF = "aarch64-linux-android"
EN_AZ, PLATFORM = 26, 35


def son(klasor):
    """Klasordeki en yeni surum"""
    return max(klasor.iterdir(), key=lambda p: [int(n) for n in re.findall(r"\d+", p.name)])


def calistir(*komut, **secenek):
    subprocess.run([str(k) for k in komut], check=True, **secenek)


def bagla(clang, argumanlar):
    """Baglayiciyi kullanici klasorunde, yollari ona gore kisaltip calistirir:
    clang ve lld, adinda kesme isareti olan klasoru (O'Brien gibi) okuyamaz"""
    ev = str(Path.home()) + "\\"
    # rustc uzun listeyi dosyayla verir; orada ters egik cizgi ve bosluk kacirilir
    kacan = ev.replace("\\", "\\\\").replace(" ", "\\ ")
    yeni = []
    for a in argumanlar:
        if a.startswith("@"):
            liste = Path(a[1:])
            duzgun = liste.with_name(liste.name + ".duzgun")
            duzgun.write_text(liste.read_text(encoding="utf-8").replace(kacan, ""), encoding="utf-8")
            a = f"@{duzgun}"
        yeni.append(a.replace(ev, ""))
    return subprocess.run([clang, *yeni], cwd=ev).returncode


def kutuphane():
    clang = son(SDK / "ndk") / "toolchains/llvm/prebuilt/windows-x86_64/bin/clang.exe"
    CIKTI.mkdir(parents=True, exist_ok=True)
    # Yollar ortamdan okunur: .cmd dosyasina Turkce harf yazilmaz
    baglayici = CIKTI / "bagla.cmd"
    baglayici.write_text('@"%ND_PYTHON%" "%ND_APK%" --bagla "%ND_CLANG%" %*\n', encoding="ascii")
    ad = HEDEF.upper().replace("-", "_")
    ortam = dict(os.environ)
    ortam[f"CARGO_TARGET_{ad}_LINKER"] = str(baglayici)
    ortam.update(ND_PYTHON=sys.executable, ND_APK=str(Path(__file__).resolve()), ND_CLANG=str(clang))
    ortam[f"CARGO_TARGET_{ad}_RUSTFLAGS"] = f"-C link-arg=--target={HEDEF}{EN_AZ} -C link-arg=-Wl,-z,max-page-size=16384"
    ortam["CARGO_TARGET_DIR"] = str(YAPIM / "target")
    # panel: release kadar hizli calisir, cok daha cabuk derlenir
    calistir("cargo", "build", "--profile", "panel", "-p", "new_dawn_android", "--target", HEDEF, cwd=KOK, env=ortam)
    return YAPIM / "target" / HEDEF / "panel/libnew_dawn_android.so"


def java(android_jar, araclar, is_yeri):
    siniflar = is_yeri / "siniflar"
    kaynak = [str(p) for p in (KOK / "android/java").rglob("*.java")]
    calistir("javac", "-nowarn", "-encoding", "UTF-8", "--release", "11", "-classpath", android_jar, "-d", siniflar, *kaynak)
    calistir("java", "-cp", araclar / "lib/d8.jar", "com.android.tools.r8.D8", "--release", "--min-api", EN_AZ,
             "--lib", android_jar, "--output", is_yeri, *siniflar.rglob("*.class"))
    return is_yeri / "classes.dex"


def simge(is_yeri):
    from PIL import Image

    yer = is_yeri / "res/mipmap-xxxhdpi"
    yer.mkdir(parents=True)
    Image.open(KOK / "assets/icon.png").convert("RGBA").resize((192, 192), Image.LANCZOS).save(yer / "ic_launcher.png")


def anahtar():
    yol = CIKTI / "deneme.keystore"
    if not yol.exists():
        calistir("keytool", "-genkeypair", "-keystore", yol, "-storepass", "android", "-keypass", "android", "-alias", "deneme",
                 "-keyalg", "RSA", "-keysize", "2048", "-validity", "10000", "-dname", "CN=New Dawn Deneme")
    return yol


def main():
    surum = re.search(r'^version = "(.+)"', (KOK / "Cargo.toml").read_text(encoding="utf-8"), re.M)[1]
    a, b, c = (int(n) for n in re.match(r"(\d+)\.(\d+)\.(\d+)", surum).groups())
    so = kutuphane()
    araclar = son(SDK / "build-tools")
    android_jar = SDK / f"platforms/android-{PLATFORM}/android.jar"
    is_yeri = CIKTI / "is"
    shutil.rmtree(is_yeri, ignore_errors=True)
    is_yeri.mkdir(parents=True)

    dex = java(android_jar, araclar, is_yeri)
    simge(is_yeri)
    shutil.copy(KOK / "android/AndroidManifest.xml", is_yeri)
    # aapt2 ve zipalign yoldaki Turkce harfi okuyamaz: klasorun icinde calisirlar
    calistir(araclar / "aapt2", "compile", "--dir", "res", "-o", "res.zip", cwd=is_yeri)
    calistir(araclar / "aapt2", "link", "-o", "ham.apk", "-I", android_jar, "--manifest", "AndroidManifest.xml",
             "--min-sdk-version", EN_AZ, "--target-sdk-version", PLATFORM, "--version-name", surum,
             "--version-code", a * 1_000_000 + b * 1000 + c, "res.zip", cwd=is_yeri)
    with zipfile.ZipFile(is_yeri / "ham.apk", "a", zipfile.ZIP_DEFLATED) as z:
        z.write(dex, "classes.dex")
        z.write(so, f"lib/arm64-v8a/{so.name}")
        for m in MODELLER:
            z.write(KOK / f"assets/models/{m}.bbmodel", f"assets/assets/models/{m}.bbmodel")
        paket = KOK / "ResourcePack/Default"
        for p in sorted(paket.rglob("*")):
            if p.is_file():
                z.write(p, f"assets/ResourcePack/Default/{p.relative_to(paket).as_posix()}")

    calistir(araclar / "zipalign", "-f", "-P", "16", "4", "ham.apk", "hizali.apk", cwd=is_yeri)
    apk = CIKTI / f"NewDawn-{surum}.apk"
    calistir("java", "-jar", araclar / "lib/apksigner.jar", "sign", "--ks", anahtar(), "--ks-pass", "pass:android", "--out", apk, is_yeri / "hizali.apk")
    calistir("java", "-jar", araclar / "lib/apksigner.jar", "verify", "--min-sdk-version", EN_AZ, apk)
    print(f"{apk}  ({apk.stat().st_size / 1e6:.1f} MB)")


if __name__ == "__main__":
    sys.exit(bagla(sys.argv[2], sys.argv[3:]) if sys.argv[1:2] == ["--bagla"] else main())
