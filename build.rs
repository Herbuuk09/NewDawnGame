// Windows exe'lerine surum bilgisi (Dosya > Ozellikler > Ayrintilar) gomer.
// Bilgisi olmayan imzasiz exe'leri Windows Defender'in yapay zeka tabanli
// tarayicisi (ornegin "Trojan:Win32/Bearfoos.A!ml") daha kolay virus sanir.
fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    // Hibrit grafikli dizustulerde (dahili + harici ekran karti) suruculer,
    // exe bu iki sembolu disa acarsa oyunu GUCLU karta verir (NVIDIA Optimus,
    // AMD PowerXpress). Yoksa oyun cogu zaman zayif dahili kartta calisir.
    // Semboller src/main.rs'de tanimli.
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        println!("cargo:rustc-link-arg-bin=new_dawn=/EXPORT:NvOptimusEnablement");
        println!("cargo:rustc-link-arg-bin=new_dawn=/EXPORT:AmdPowerXpressRequestHighPerformance");
    }
    let mut res = winresource::WindowsResource::new();
    res.set("ProductName", "New Dawn")
        .set("FileDescription", "New Dawn - voxel oyunu")
        .set("CompanyName", "New Dawn")
        .set("LegalCopyright", "New Dawn")
        .set("OriginalFilename", "NewDawn.exe")
        // Exe ikonu (Gezgin, masaustu kisayolu, gorev cubugu)
        .set_icon("assets/icon.ico");
    println!("cargo:rerun-if-changed=assets/icon.ico");
    println!("cargo:rerun-if-changed=build.rs");
    if let Err(e) = res.compile() {
        // Surum bilgisi olmadan da derlensin
        println!("cargo:warning=surum bilgisi eklenemedi: {e}");
    }
}
