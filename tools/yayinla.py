"""Surum hazirlar ve yayinlar.

Once elle: Cargo.toml'daki surum yukseltilir, SURUM_NOTLARI.txt'nin basina o
surumun notlari yazilir. Sonra:

    python tools/yayinla.py hazirla            derler, testleri calistirir, paketler, kurulumu dener
    python tools/yayinla.py gonder "ozet"      commit, push, GitHub surumu, yuklenen dosyalarin kontrolu

`gonder` yalnizca kullanici yayinlamayi soyleyince calistirilir: surum launcher
ile hemen oyunculara gider. Kaynaklar disinda bir sey commit edilmez.
"""
import hashlib
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
import urllib.request
import zipfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

REPO = "Herbuuk09/NewDawnGame"
KOK = Path(__file__).resolve().parent.parent
YAPIM = Path(os.environ["LOCALAPPDATA"]) / "NewDawnBuild"
DERLENEN = YAPIM / "target" / "release"
MODELLER = ("cow", "player", "sheep", "chicken", "skeleton", "zombie")
# Surumle birlikte commit edilenler (kullanicinin kendi dosyalari girmez)
COMMIT = (".gitignore", "CLAUDE.md", "Cargo.toml", "Cargo.lock", "SURUM_NOTLARI.txt", "src", "android", "assets", "tools", "ResourcePack/Default")


def calistir(*komut, **ayar):
    return subprocess.run([str(k) for k in komut], cwd=ayar.pop("cwd", KOK), check=True, **ayar)


def cikti(*komut):
    return calistir(*komut, capture_output=True, text=True, encoding="utf-8").stdout.strip()


def derle(*bins):
    """Yayin exe'leri. Derleyici kutuphanelerin tam yolunu exe'ye yazar: kullanici klasorunun adi yerine ~ gecer"""
    ortam = {**os.environ, "CARGO_ENCODED_RUSTFLAGS": f"--remap-path-prefix={Path.home()}=~"}
    calistir("cargo", "build", "--release", *(a for b in bins for a in ("--bin", b)), env=ortam)


def kisisel_ad_ara(d):
    ad = Path.home().name
    for n in dosyalar():
        icerik = (d / n).read_bytes()
        if any(ad.encode(k) in icerik for k in ("utf-8", "utf-16-le")):
            sys.exit(f"{n} icinde kullanici klasorunun adi geciyor")


def surum():
    return re.search(r'^version = "(.+?)"', (KOK / "Cargo.toml").read_text("utf-8"), re.M)[1]


def notlar(v):
    """Bu surumun notlari (baslik satiri olmadan)"""
    metin = (KOK / "SURUM_NOTLARI.txt").read_text("utf-8")
    parca = re.search(rf"=== Pre-Alpha v{re.escape(v.split('-')[0])} ===\n(.*?)(?=\n=== |\Z)", metin, re.S)
    if not parca:
        sys.exit(f"SURUM_NOTLARI.txt icinde {v} yok")
    return parca[1].strip() + "\n"


def launcher_adi():
    kod = (KOK / "src/bin/new_dawn_launcher/main.rs").read_text("utf-8")
    return f"NewDawnLauncher-v{re.search(r'LAUNCHER_VERSION: &str = .(.+?).;', kod)[1]}.exe"


def dosyalar():
    return ["NewDawn.exe", "NewDawn.zip", "modeller.zip", "NewDawnKurulum.exe", "NewDawnLauncher.exe", launcher_adi()]


def ziple(hedef, klasor):
    with zipfile.ZipFile(hedef, "w", zipfile.ZIP_DEFLATED) as z:
        for yol in sorted(p for p in klasor.rglob("*") if p.is_file()):
            z.write(yol, yol.relative_to(klasor).as_posix())


def paketle(v, d):
    d.mkdir(parents=True)
    shutil.copy(DERLENEN / "new_dawn.exe", d / "NewDawn.exe")
    # Launcher'in numarasi degismediyse yayindaki exe aynen kullanilir
    ad = launcher_adi()
    eski = sorted((YAPIM / "dist").glob(f"*/{ad}"), key=lambda p: p.stat().st_mtime)
    launcher = eski[-1] if eski else DERLENEN / "new_dawn_launcher.exe"
    print("launcher:", launcher)
    for n in ("NewDawnLauncher.exe", ad):
        shutil.copy(launcher, d / n)
    p = d / "pkg" / "NewDawn"
    (p / "assets/models").mkdir(parents=True)
    shutil.copy(d / "NewDawnLauncher.exe", p)
    shutil.copy(KOK / "SURUM_NOTLARI.txt", p)
    shutil.copytree(KOK / "ResourcePack/Default", p / "ResourcePack/Default")
    for m in MODELLER:
        shutil.copy(KOK / f"assets/models/{m}.bbmodel", p / "assets/models")
    ziple(d / "NewDawn.zip", d / "pkg")
    ziple(d / "modeller.zip", p / "assets/models")
    shutil.copytree(p, d / "kurulum")
    oyun = d / "kurulum/versions" / v
    oyun.mkdir(parents=True)
    shutil.copy(d / "NewDawn.exe", oyun)
    (d / "notes.txt").write_text(notlar(v), "utf-8")
    calistir(DERLENEN / "new_dawn_setup.exe", "--paketle", d / "kurulum", d / "NewDawnKurulum.exe")


def kurulumu_dene(v, d):
    """Sessizce gecici klasore kurar ve oyunu olcum modunda acar"""
    with tempfile.TemporaryDirectory() as gecici:
        k = Path(gecici) / "New Dawn"
        calistir(d / "NewDawnKurulum.exe", "--sessiz", "--hedef", k, "--kayitsiz", "--kisayolsuz", timeout=90)
        exe = k / "versions" / v / "NewDawn.exe"
        if exe.read_bytes() != (d / "NewDawn.exe").read_bytes():
            sys.exit("Kurulan oyun paketteki ile ayni degil")
        sonuc = k / "olcum.txt"
        calistir(exe, "--gamedir", k, "--bench", 6, "--bench-fx", 262142, "--bench-hour", 3, "--bench-out", sonuc, timeout=90)
        print("kurulan oyun:", re.search(r"fps_ort=.*", sonuc.read_text("utf-8"))[0])
        if (k / "crash logs").exists():
            sys.exit("Kurulan oyun cokme kaydi birakti")


def hazirla(d=None):
    v = surum()
    d = d or YAPIM / "dist" / v
    if d.exists():
        sys.exit(f"{d} zaten var: surum numarasi yukseltilmemis olabilir")
    notlar(v)
    with ThreadPoolExecutor() as havuz:
        isler = [havuz.submit(derle, "new_dawn", "new_dawn_launcher", "new_dawn_setup"), havuz.submit(calistir, "cargo", "test", "--lib", "--bins")]
        for i in isler:
            i.result()
    paketle(v, d)
    kisisel_ad_ara(d)
    kurulumu_dene(v, d)
    print(f"\n{v} hazir: {d}\n\n{notlar(v)}")


def gonder(ozet):
    v = surum()
    d = YAPIM / "dist" / v
    kisa = v.split("-")[0]
    eksik = [n for n in dosyalar() if not (d / n).is_file()]
    if eksik:
        sys.exit(f"Once hazirla: {eksik}")
    calistir("git", "add", *COMMIT)
    if subprocess.run(["git", "diff", "--cached", "--quiet"], cwd=KOK).returncode:
        mesaj = f"Pre-Alpha v{kisa}: {ozet}\n\nCo-Authored-By: Claude Opus 5.6 <noreply@anthropic.com>\n"
        calistir("git", "commit", "-q", "-F", "-", input=mesaj, text=True, encoding="utf-8")
    calistir("git", "push", "-q", "origin", "main")
    sha = cikti("git", "rev-parse", "HEAD")
    calistir("gh", "release", "create", v, *dosyalar(), "--repo", REPO, "--title", f"New Dawn Pre-Alpha v{kisa}",
             "--notes-file", "notes.txt", "--target", sha, "--latest", cwd=d)
    with urllib.request.urlopen(f"https://api.github.com/repos/{REPO}/releases/latest") as y:
        r = json.load(y)
    ozetler = {a["name"]: a["digest"] for a in r["assets"]}
    bozuk = [n for n in dosyalar() if ozetler.get(n) != "sha256:" + hashlib.sha256((d / n).read_bytes()).hexdigest()]
    if r["tag_name"] != v or r["draft"] or r["target_commitish"] != sha or bozuk:
        sys.exit(f"Surum beklendigi gibi degil: {r['tag_name']} {bozuk}")
    print(f"Yayinda, dosyalar dogrulandi: {r['html_url']}")


if __name__ == "__main__":
    match sys.argv[1:]:
        case ["hazirla"]:
            hazirla()
        case ["hazirla", "--klasor", yol]:  # deneme: baska klasore paketler
            hazirla(Path(yol))
        case ["gonder", ozet]:
            gonder(ozet)
        case _:
            sys.exit(__doc__)
