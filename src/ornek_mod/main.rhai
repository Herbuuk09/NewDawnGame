// Gunes Madeni - ornek betik (testlerde mod API'sini bastan sona dener).
// Belgeler: mods/README.txt   Dil: https://rhai.rs/book/

// Kayitli degiskeni oku; hic yazilmadiysa varsayilan degeri dondur
fn var_or(name, fallback) {
    let v = get_var(name);
    if type_of(v) == "()" { fallback } else { v }
}

// Yazi sayiysa sayiya cevir, degilse varsayilani dondur ("abc" -> fallback)
fn to_number(text, fallback) {
    if text.len() == 0 || text.len() > 9 { return fallback; }
    for c in text {
        if c < '0' || c > '9' { return fallback; }
    }
    parse_int(text)
}

fn on_load() {
    say("[Gunes Madeni] Yuklendi! Yer altinda (y 2-28) sari cevherler ara.");
    say("[Gunes Madeni] Komutlar: /gunes [adet], /kule, /gunes_yardim");
}

fn on_tick(dt) {
    set_var("zaman", var_or("zaman", 0.0) + dt);
}

fn on_break(x, y, z, b) {
    if b == id("gunes_madeni:gunes_cevheri") {
        set_var("kirilan", var_or("kirilan", 0) + 1);
    }
}

fn on_place(x, y, z, b) {
    if b == id("gunes_madeni:gunes_blogu") {
        heal(1); // kalp cinsinden
    }
}

fn on_command(name, args) {
    if name == "gunes" {
        let n = 5;
        if args.len() > 0 {
            n = to_number(args[0], 5);
        }
        give("gunes_parcasi", n);
        give("gunes_cevheri", 2);
        say("[Gunes Madeni] " + n + " parca ve 2 cevher verildi.");
        return true;
    }
    if name == "kule" {
        let p = player_pos();
        let x = p.x.floor().to_int() + 3;
        let y = p.y.floor().to_int();
        let z = p.z.floor().to_int();
        for i in 0..6 {
            set_block(x, y + i, z, "gunes_blogu");
        }
        say("[Gunes Madeni] Kule dikildi!");
        return true;
    }
    if name == "gunes_yardim" {
        say("[Gunes Madeni] 9 parca = 1 blok. Cevheri firinda eritirsen parca olur.");
        say("Su ana kadar kirdigin cevher: " + var_or("kirilan", 0));
        return true;
    }
    false
}
