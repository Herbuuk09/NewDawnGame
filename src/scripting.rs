//! MOD BETIKLERI (Rhai). Her mod `mod.json`'daki "script" ile bir .rhai dosyasi
//! verebilir. Oyun su olaylarda betikteki ayni adli fonksiyonu cagirir
//! (tanimli degilse atlanir):
//!
//!   on_load()                      dunyaya girilince
//!   on_tick(dt)                    her karede (oyun duraklatilmamisken)
//!   on_break(x, y, z, blok)        oyuncu bir blok kirinca
//!   on_place(x, y, z, blok)        oyuncu bir blok koyunca
//!   on_command(ad, argumanlar)     "/ad arg1 arg2" yazilinca; true donerse komut islendi
//!
//! Betikler oyunu dogrudan degistirmez: istekleri (blok koy, esya ver, mesaj
//! yaz...) bir listeye yazar, oyun cagri bittikten sonra uygular. Her cagrida
//! islem sayisi sinirlidir; sonsuz donguye giren betik oyunu donduramaz.
use crate::mods::registry;
use crate::world::World;
use macroquad::prelude::*;
use rhai::{Array, CallFnOptions, Dynamic, Engine, ImmutableString, Map, Scope, AST};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};

/// Betiklerin oyundan istedigi degisiklikler
#[derive(Debug, Clone, PartialEq)]
pub enum ModAction {
    SetBlock(i32, i32, i32, u8),
    Give(u8, u32),
    Say(String),
    Teleport(Vec3),
    Heal(i32),
    Damage(i32),
    SetTime(f32),
    SpawnItem(Vec3, u8, u32),
}

/// Cagri sirasinda betiklerin okuyabildigi oyun durumu
pub struct GameView<'a> {
    pub world: &'a World,
    pub player: Vec3,
    pub look: Vec3,
    pub player_name: &'a str,
    pub god_mode: bool,
}

struct Ctx {
    /// Sadece bir cagri suresince gecerli (cagri bitince null)
    world: *const World,
    player: Vec3,
    look: Vec3,
    name: String,
    god: bool,
    time: f32,
    current_mod: String,
    actions: Vec<ModAction>,
    /// Modlarin kalici degiskenleri (get_var / set_var)
    vars: HashMap<String, HashMap<String, Dynamic>>,
    rng: u64,
}

thread_local! {
    static CTX: RefCell<Ctx> = RefCell::new(Ctx {
        world: std::ptr::null(),
        player: Vec3::ZERO,
        look: Vec3::Z,
        name: String::new(),
        god: false,
        time: 0.0,
        current_mod: String::new(),
        actions: Vec::new(),
        vars: HashMap::new(),
        rng: 0x9E37_79B9_7F4A_7C15,
    });
}

fn with_ctx<R>(f: impl FnOnce(&mut Ctx) -> R) -> R {
    CTX.with(|c| f(&mut c.borrow_mut()))
}

fn push(a: ModAction) {
    with_ctx(|c| {
        // Tek cagrida asiri istek (ornegin dev dongu) oyunu bogmasin
        if c.actions.len() < 20_000 {
            c.actions.push(a);
        }
    });
}

thread_local! {
    /// Testlerde genel kayit yerine kullanilacak mod kaydi
    static REGISTRY_OVERRIDE: std::cell::Cell<Option<&'static crate::mods::Registry>> =
        const { std::cell::Cell::new(None) };
}

fn reg() -> &'static crate::mods::Registry {
    REGISTRY_OVERRIDE.with(|r| r.get()).unwrap_or_else(registry)
}

fn resolve(name: &str) -> Option<u8> {
    let m = with_ctx(|c| c.current_mod.clone());
    reg().resolve(name, &m)
}

fn id_arg(id: i64) -> Option<u8> {
    u8::try_from(id).ok()
}

/// Kayitli mod blogu mu? (testlerde REGISTRY_OVERRIDE'a da bakar)
fn mod_block(id: u8) -> bool {
    crate::mods::MOD_BLOCK_IDS.contains(&id) && reg().block(id).is_some()
}

/// Betik bu blogu dunyaya koyabilir mi: hava, su ya da yere konabilen blok
/// (komur, kazma, mod esyasi gibi esyalar dunyaya blok olarak konamaz)
fn settable_block(id: u8) -> bool {
    id == 0 || id == crate::WATER || crate::survival::is_placeable(id) || mod_block(id)
}

/// Envantere verilebilir (kaydedilebilir) esya mi?
fn givable(id: u8) -> bool {
    crate::survival::known_item(id)
        || mod_block(id)
        || (crate::mods::MOD_ITEM_IDS.contains(&id) && reg().item(id).is_some())
}

fn vec_map(v: Vec3) -> Map {
    let mut m = Map::new();
    m.insert("x".into(), Dynamic::from(v.x));
    m.insert("y".into(), Dynamic::from(v.y));
    m.insert("z".into(), Dynamic::from(v.z));
    m
}

fn rand01() -> f32 {
    with_ctx(|c| {
        // xorshift64*
        c.rng ^= c.rng >> 12;
        c.rng ^= c.rng << 25;
        c.rng ^= c.rng >> 27;
        let v = c.rng.wrapping_mul(0x2545_F491_4F6C_DD1D);
        (v >> 40) as f32 / (1u64 << 24) as f32
    })
}

/// Betiklerin cagirabildigi fonksiyonlar
fn register_api(engine: &mut Engine) {
    // ---- Dunya
    engine.register_fn("block", |x: i64, y: i64, z: i64| -> i64 {
        with_ctx(|c| {
            if c.world.is_null() {
                return 0;
            }
            // SAFETY: isaretci yalnizca `ScriptHost::call` suresince ayarlidir ve o
            // sirada World'e baska erisim yoktur (cagiran &World tutuyor).
            let w = unsafe { &*c.world };
            w.get(x as i32, y as i32, z as i32) as i64
        })
    });
    engine.register_fn("set_block", |x: i64, y: i64, z: i64, id: i64| {
        if let Some(id) = id_arg(id).filter(|i| settable_block(*i)) {
            push(ModAction::SetBlock(x as i32, y as i32, z as i32, id));
        }
    });
    engine.register_fn("set_block", |x: i64, y: i64, z: i64, name: &str| {
        let id = if name == "air" { Some(0) } else { resolve(name) };
        if let Some(id) = id.filter(|i| settable_block(*i)) {
            push(ModAction::SetBlock(x as i32, y as i32, z as i32, id));
        }
    });
    engine.register_fn("id", |name: &str| -> i64 {
        if name == "air" {
            return 0;
        }
        resolve(name).map_or(-1, |i| i as i64)
    });
    engine.register_fn("block_name", |id: i64| -> String {
        id_arg(id).map_or("?".into(), |i| crate::blocks::block_name(i).to_string())
    });
    engine.register_fn("block_key", |id: i64| -> String {
        if id == 0 {
            return "air".into();
        }
        id_arg(id).and_then(|i| reg().key_of(i)).unwrap_or_default()
    });

    // ---- Oyuncu
    engine.register_fn("player_pos", || vec_map(with_ctx(|c| c.player)));
    engine.register_fn("look_dir", || vec_map(with_ctx(|c| c.look)));
    engine.register_fn("player_name", || with_ctx(|c| c.name.clone()));
    engine.register_fn("god_mode", || with_ctx(|c| c.god));
    engine.register_fn("give", |id: i64, count: i64| {
        if let Some(id) = id_arg(id).filter(|i| givable(*i)) {
            push(ModAction::Give(id, count.clamp(1, 64 * crate::survival::INVENTORY_SLOTS as i64) as u32));
        }
    });
    engine.register_fn("give", |name: &str, count: i64| {
        if let Some(id) = resolve(name).filter(|i| givable(*i)) {
            push(ModAction::Give(id, count.clamp(1, 64 * crate::survival::INVENTORY_SLOTS as i64) as u32));
        }
    });
    engine.register_fn("teleport", |x: f32, y: f32, z: f32| {
        push(ModAction::Teleport(vec3(x, y, z)));
    });
    engine.register_fn("teleport", |x: i64, y: i64, z: i64| {
        push(ModAction::Teleport(vec3(x as f32, y as f32, z as f32)));
    });
    // Eski modlarin olcusu: 1 = HEALTH_STEP (2) can puani; 5 tam can
    let hearts = |n: i64| n.clamp(0, crate::survival::MAX_HEALTH as i64) as i32 * crate::survival::HEALTH_STEP;
    engine.register_fn("heal", move |n: i64| push(ModAction::Heal(hearts(n))));
    engine.register_fn("damage", move |n: i64| push(ModAction::Damage(hearts(n))));
    engine.register_fn("spawn_item", |x: f32, y: f32, z: f32, name: &str, count: i64| {
        if let Some(id) = resolve(name).filter(|i| givable(*i)) {
            push(ModAction::SpawnItem(vec3(x, y, z), id, count.clamp(1, 64) as u32));
        }
    });

    // ---- Zaman / sohbet / yardimcilar
    engine.register_fn("time", || with_ctx(|c| c.time));
    engine.register_fn("set_time", |h: f32| push(ModAction::SetTime(h)));
    engine.register_fn("set_time", |h: i64| push(ModAction::SetTime(h as f32)));
    engine.register_fn("say", |s: &str| push(ModAction::Say(s.to_string())));
    engine.register_fn("random", rand01);
    engine.register_fn("random_int", |a: i64, b: i64| -> i64 {
        // i128: asiri uclarda (i64::MIN, i64::MAX) tasma / panik olmasin
        let (lo, hi) = if a <= b { (a as i128, b as i128) } else { (b as i128, a as i128) };
        let span = hi - lo; // 0 ..= 2^64 - 1
        let step = ((rand01() as f64 * (span + 1) as f64) as i128).clamp(0, span);
        (lo + step) as i64
    });
    engine.register_fn("get_var", |name: &str| -> Dynamic {
        with_ctx(|c| {
            c.vars
                .get(&c.current_mod)
                .and_then(|v| v.get(name))
                .cloned()
                .unwrap_or(Dynamic::UNIT)
        })
    });
    engine.register_fn("set_var", |name: &str, value: Dynamic| {
        with_ctx(|c| {
            let m = c.current_mod.clone();
            c.vars.entry(m).or_default().insert(name.to_string(), value);
        })
    });
}

struct LoadedScript {
    mod_id: String,
    mod_name: String,
    ast: AST,
    scope: Scope<'static>,
    functions: HashSet<String>,
    /// Hata veren olaylar bir daha cagrilmaz (her karede hata yagmasin)
    disabled: HashSet<String>,
}

pub struct ScriptHost {
    engine: Engine,
    scripts: Vec<LoadedScript>,
    /// Sohbette gosterilecek yukleme / calisma hatalari
    pub messages: Vec<String>,
}

impl ScriptHost {
    pub fn new() -> Self {
        let mut engine = Engine::new();
        engine.set_max_operations(200_000);
        engine.set_max_call_levels(48);
        engine.set_max_expr_depths(64, 64);
        engine.set_max_string_size(10_000);
        engine.set_max_array_size(10_000);
        engine.set_max_map_size(10_000);
        engine.on_print(|s| push(ModAction::Say(s.to_string())));
        engine.on_debug(|s, _, _| eprintln!("[mod debug] {s}"));
        register_api(&mut engine);

        let mut host = ScriptHost {
            engine,
            scripts: Vec::new(),
            messages: Vec::new(),
        };
        for m in registry().mods.iter().filter(|m| m.ok()) {
            let Some(path) = &m.script else {
                continue;
            };
            let source = match std::fs::read_to_string(path) {
                Ok(s) => s,
                Err(e) => {
                    host.messages.push(format!("[Mod {}] betik okunamadi: {e}", m.name));
                    continue;
                }
            };
            if let Err(e) = host.add_script(&m.id, &m.name, &source) {
                host.messages.push(format!("[Mod {}] betik hatasi: {e}", m.name));
            }
        }
        host
    }

    /// Betigi derler ve ust duzeydeki kodu bir kez calistirir
    pub fn add_script(&mut self, mod_id: &str, mod_name: &str, source: &str) -> Result<(), String> {
        let ast = self.engine.compile(source).map_err(|e| e.to_string())?;
        let functions = ast.iter_functions().map(|f| f.name.to_string()).collect();
        let mut scope = Scope::new();
        with_ctx(|c| c.current_mod = mod_id.to_string());
        let result = self.engine.run_ast_with_scope(&mut scope, &ast);
        let leftover = with_ctx(|c| std::mem::take(&mut c.actions));
        result.map_err(|e| e.to_string())?;
        for a in leftover {
            if let ModAction::Say(s) = a {
                self.messages.push(s);
            }
        }
        self.scripts.push(LoadedScript {
            mod_id: mod_id.to_string(),
            mod_name: mod_name.to_string(),
            ast,
            scope,
            functions,
            disabled: HashSet::new(),
        });
        Ok(())
    }

    pub fn is_empty(&self) -> bool {
        self.scripts.is_empty()
    }

    fn has(&self, event: &str) -> bool {
        self.scripts.iter().any(|s| s.functions.contains(event))
    }

    /// Olayi tanimlayan her betikte cagirir; donus degerleri ve istekler
    fn call<A: rhai::FuncArgs + Clone>(
        &mut self,
        event: &str,
        args: A,
        view: &GameView,
    ) -> (Vec<Dynamic>, Vec<ModAction>) {
        let mut results = Vec::new();
        if !self.has(event) {
            return (results, Vec::new());
        }
        with_ctx(|c| {
            c.world = view.world as *const World;
            c.player = view.player;
            c.look = view.look;
            c.name = view.player_name.to_string();
            c.god = view.god_mode;
            c.time = view.world.time_of_day;
            let nanos = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.subsec_nanos() as u64);
            c.rng = (c.rng ^ nanos).max(1);
        });
        for s in &mut self.scripts {
            if !s.functions.contains(event) || s.disabled.contains(event) {
                continue;
            }
            with_ctx(|c| c.current_mod = s.mod_id.clone());
            let options = CallFnOptions::new().eval_ast(false).rewind_scope(true);
            match self.engine.call_fn_with_options::<Dynamic>(
                options,
                &mut s.scope,
                &s.ast,
                event,
                args.clone(),
            ) {
                Ok(v) => results.push(v),
                Err(e) => {
                    // Her karede calisan olay hata verirse kapatilir (sohbet dolmasin);
                    // digerleri sadece bildirilir.
                    let note = if event == "on_tick" {
                        s.disabled.insert(event.to_string());
                        " (bu olay kapatildi)"
                    } else {
                        ""
                    };
                    self.messages
                        .push(format!("[Mod {}] {} hatasi{}: {}", s.mod_name, event, note, e));
                }
            }
        }
        let actions = with_ctx(|c| {
            c.world = std::ptr::null();
            std::mem::take(&mut c.actions)
        });
        (results, actions)
    }

    pub fn on_load(&mut self, view: &GameView) -> Vec<ModAction> {
        self.call("on_load", (), view).1
    }

    pub fn on_tick(&mut self, dt: f32, view: &GameView) -> Vec<ModAction> {
        self.call("on_tick", (dt,), view).1
    }

    pub fn on_break(&mut self, cell: (i32, i32, i32), id: u8, view: &GameView) -> Vec<ModAction> {
        self.call("on_break", (cell.0 as i64, cell.1 as i64, cell.2 as i64, id as i64), view).1
    }

    pub fn on_place(&mut self, cell: (i32, i32, i32), id: u8, view: &GameView) -> Vec<ModAction> {
        self.call("on_place", (cell.0 as i64, cell.1 as i64, cell.2 as i64, id as i64), view).1
    }

    /// "/ad a b" -> (islendi mi, istekler)
    pub fn on_command(&mut self, line: &str, view: &GameView) -> (bool, Vec<ModAction>) {
        let mut parts = line.trim_start_matches('/').split_whitespace();
        let name = parts.next().unwrap_or("").to_lowercase();
        let args: Array = parts.map(|a| Dynamic::from(ImmutableString::from(a))).collect();
        let (results, actions) = self.call("on_command", (ImmutableString::from(name), args), view);
        let handled = results.iter().any(|r| r.as_bool().unwrap_or(false));
        (handled, actions)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn view(world: &World) -> GameView<'_> {
        GameView {
            world,
            player: vec3(1.0, 30.0, 2.0),
            look: Vec3::X,
            player_name: "Test",
            god_mode: false,
        }
    }

    #[test]
    fn events_commands_and_limits() {
        let world = World::new(1);
        let mut host = ScriptHost {
            engine: {
                let mut e = Engine::new();
                e.set_max_operations(50_000);
                register_api(&mut e);
                e
            },
            scripts: Vec::new(),
            messages: Vec::new(),
        };
        host.add_script(
            "t",
            "Test",
            r#"
            fn on_command(name, args) {
                if name == "kule" {
                    let p = player_pos();
                    for i in 0..3 { set_block(p.x.to_int(), p.y.to_int() + i, p.z.to_int(), "stone"); }
                    say("kule " + args.len());
                    set_var("n", (get_var("n") ?? 0) + 1);
                    return true;
                }
                false
            }
            fn on_break(x, y, z, b) { give("coal", 2); }
            fn on_tick(dt) { loop { } }
            "#,
        )
        .unwrap();

        let v = view(&world);
        let (handled, acts) = host.on_command("/kule a b", &v);
        assert!(handled);
        assert_eq!(acts[0], ModAction::SetBlock(1, 30, 2, crate::STONE));
        assert_eq!(acts.len(), 4);
        assert_eq!(acts[3], ModAction::Say("kule 2".into()));
        let (handled, _) = host.on_command("/yok", &v);
        assert!(!handled);
        assert_eq!(host.on_break((0, 0, 0), 2, &v), vec![ModAction::Give(crate::COAL, 2)]);
        // Sonsuz dongu: islem siniri durdurur, olay kapatilir, oyun donmaz
        assert!(host.on_tick(0.016, &v).is_empty());
        assert_eq!(host.messages.len(), 1);
        assert!(host.on_tick(0.016, &v).is_empty());
        assert_eq!(host.messages.len(), 1);
        // set_var degeri cagrilar arasinda kalir
        host.on_command("/kule", &v);
        assert_eq!(
            with_ctx(|c| c.vars["t"]["n"].as_int().unwrap()),
            2
        );
    }

    /// src/ornek_mod ornek modunu gecici bir klasorde bastan sona calistirir.
    /// (Oyunun mods klasorune hicbir sey yazilmaz.)
    #[test]
    fn example_mod_gunes_madeni_works() {
        let dir = std::env::temp_dir().join(format!("new_dawn_gunes_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let dst = dir.join("gunes_madeni");
        std::fs::create_dir_all(dst.join("textures")).unwrap();
        std::fs::write(dst.join("mod.json"), include_str!("ornek_mod/mod.json")).unwrap();
        std::fs::write(dst.join("main.rhai"), include_str!("ornek_mod/main.rhai")).unwrap();
        // Doku dosyalarinin var olmasi yeter (testte cizilmez)
        for f in ["gunes_cevheri", "gunes_blogu", "gunes_blogu_ust", "gunes_parcasi"] {
            std::fs::write(dst.join("textures").join(format!("{f}.png")), b"png").unwrap();
        }
        let reg: &'static crate::mods::Registry =
            Box::leak(Box::new(crate::mods::Registry::load(&dir)));
        REGISTRY_OVERRIDE.with(|r| r.set(Some(reg)));

        // ---- Veri: bloklar, esya, tarifler, firin, doku yollari
        let m = &reg.mods[0];
        assert!(m.ok(), "{:?}", m.error);
        assert!(m.warnings.is_empty(), "{:?}", m.warnings);
        assert_eq!((m.blocks, m.items), (2, 1));
        let ore = reg.resolve("gunes_madeni:gunes_cevheri", "").unwrap();
        let block = reg.resolve("gunes_madeni:gunes_blogu", "").unwrap();
        let shard = reg.resolve("gunes_madeni:gunes_parcasi", "").unwrap();
        assert_eq!(reg.block(ore).unwrap().drop, Some(shard));
        assert!(reg.block(ore).unwrap().texture.is_some());
        assert_eq!(reg.smelt(ore), Some(shard));
        assert_eq!(reg.item(shard).unwrap().fuel, Some(80.0));
        assert!(reg.recipes().iter().any(|r| r.input == (shard, 9) && r.output == (block, 1)));

        // ---- Maden uretimi: y=2..28 arasinda, tasin kucuk bir kismi
        let mut hits = 0;
        let mut total = 0;
        for x in 0..64 {
            for z in 0..64 {
                for y in 1..40 {
                    total += 1;
                    if reg.ore_at(x, y, z, 12345) == Some(ore) {
                        hits += 1;
                        assert!((2..=28).contains(&y));
                    }
                }
            }
        }
        let ratio = hits as f32 / total as f32;
        assert!(hits > 20 && ratio < 0.02, "maden orani {ratio} ({hits})");

        // ---- Betik: olaylar ve komutlar
        let world = World::new(1);
        let mut host = ScriptHost {
            engine: {
                let mut e = Engine::new();
                e.set_max_operations(200_000);
                register_api(&mut e);
                e
            },
            scripts: Vec::new(),
            messages: Vec::new(),
        };
        let source = std::fs::read_to_string(dst.join("main.rhai")).unwrap();
        host.add_script("gunes_madeni", "Gunes Madeni", &source).unwrap();
        let v = GameView {
            world: &world,
            player: vec3(10.0, 30.0, 10.0),
            look: Vec3::X,
            player_name: "Test",
            god_mode: false,
        };
        let says = |a: &[ModAction]| a.iter().filter(|x| matches!(x, ModAction::Say(_))).count();

        assert_eq!(says(&host.on_load(&v)), 2);
        let (ok, acts) = host.on_command("/gunes 3", &v);
        assert!(ok);
        assert!(acts.contains(&ModAction::Give(shard, 3)) && acts.contains(&ModAction::Give(ore, 2)));
        let (ok, acts) = host.on_command("/gunes abc", &v); // hatali sayi -> varsayilan 5
        assert!(ok && acts.contains(&ModAction::Give(shard, 5)));
        let (ok, acts) = host.on_command("/kule", &v);
        assert!(ok);
        let tower: Vec<_> = acts.iter().filter(|a| matches!(a, ModAction::SetBlock(13, _, 10, b) if *b == block)).collect();
        assert_eq!(tower.len(), 6);
        for _ in 0..3 {
            host.on_break((5, 10, 5), ore, &v);
        }
        let (ok, acts) = host.on_command("/gunes_yardim", &v);
        assert!(ok && acts.contains(&ModAction::Say("Su ana kadar kirdigin cevher: 3".into())));
        assert!(host.on_break((5, 10, 5), crate::STONE, &v).is_empty());
        assert!(host.on_place((1, 1, 1), block, &v).contains(&ModAction::Heal(2)));
        assert!(!host.on_command("/bilinmeyen", &v).0);
        for _ in 0..200 {
            host.on_tick(0.016, &v);
        }
        assert!(host.messages.is_empty(), "{:?}", host.messages);

        REGISTRY_OVERRIDE.with(|r| r.set(None));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Esyalar (komur, kazma) dunyaya blok olarak konamaz; su verilemez;
    /// random_int asiri uclarda panik olmaz.
    #[test]
    fn set_block_give_filters_and_random_int_extremes() {
        let world = World::new(1);
        let mut host = ScriptHost {
            engine: {
                let mut e = Engine::new();
                e.set_max_operations(50_000);
                register_api(&mut e);
                e
            },
            scripts: Vec::new(),
            messages: Vec::new(),
        };
        host.add_script(
            "f",
            "Filtre",
            r#"
            fn on_command(name, args) {
                if name == "esya" {
                    set_block(0, 10, 0, 100);
                    set_block(0, 10, 0, "coal");
                    set_block(0, 10, 0, 101);
                    give("water", 1);
                    give(10, 1);
                    spawn_item(0.0, 10.0, 0.0, "water", 1);
                } else if name == "blok" {
                    set_block(0, 10, 0, "water");
                    set_block(0, 10, 0, 0);
                    set_block(0, 10, 0, "stone");
                } else if name == "zar" {
                    let a = random_int(-9223372036854775807 - 1, 9223372036854775807);
                    let b = random_int(9223372036854775807, -9223372036854775807 - 1);
                    if random_int(5, 5) == 5 { say("bes"); }
                }
                true
            }
            "#,
        )
        .unwrap();
        let v = view(&world);
        let (ok, acts) = host.on_command("/esya", &v);
        assert!(ok && acts.is_empty(), "{:?}", acts);
        let (_, acts) = host.on_command("/blok", &v);
        assert_eq!(
            acts,
            vec![
                ModAction::SetBlock(0, 10, 0, crate::WATER),
                ModAction::SetBlock(0, 10, 0, 0),
                ModAction::SetBlock(0, 10, 0, crate::STONE),
            ]
        );
        let (_, acts) = host.on_command("/zar", &v);
        assert_eq!(acts, vec![ModAction::Say("bes".into())]);
        assert!(host.messages.is_empty(), "{:?}", host.messages);
    }

    #[test]
    fn syntax_error_is_reported() {
        let mut host = ScriptHost {
            engine: Engine::new(),
            scripts: Vec::new(),
            messages: Vec::new(),
        };
        assert!(host.add_script("x", "X", "fn on_load( {").is_err());
        assert!(host.is_empty());
    }
}
