//! New Dawn dedicated sunucu (pencere yok, 7/24 acik kalabilir).
//!
//! Kullanim:
//!   new_dawn_server --bind 0.0.0.0:5000 --seed 20261126 [--spawn 0,30,0] [--world server_world.json] [--pvp on|off]
//!
//! PvP varsayilan acik; `--pvp` verilirse dunya dosyasina da yazilir.
//!
//! Blok degisiklikleri `--world` dosyasina 30 saniyede bir ve kapanirken kaydedilir.
#[path = "../protocol.rs"]
mod protocol;

use protocol::*;
use renet::{ConnectionConfig, DefaultChannel, RenetServer, ServerEvent};
use renet_netcode::{NetcodeServerTransport, ServerAuthentication, ServerConfig};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    env,
    net::{SocketAddr, UdpSocket},
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
    sync::Arc,
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

fn default_true() -> bool {
    true
}

#[derive(Serialize, Deserialize)]
struct ServerWorld {
    seed: u32,
    /// Nehirli arazi (eski dosya: nehirsiz kalir)
    #[serde(default)]
    rivers: bool,
    /// Uzun agaclar (eski dosya: eski agaclariyla kalir)
    #[serde(default)]
    tall_trees: bool,
    /// Cimendeki otlar (eski dosya: nehirliyse otludur)
    #[serde(default)]
    wild_grass: Option<bool>,
    edits: Vec<(i32, i32, i32, u8)>,
    /// Sandiklarin icerigi (konum, yuvalar)
    #[serde(default)]
    chests: Vec<((i32, i32, i32), Vec<protocol::ChestSlot>)>,
    /// Cesetler, eskiden yeniye
    #[serde(default)]
    corpses: Vec<protocol::CorpseData>,
    /// Buyuyen ekinler (konum, yas)
    #[serde(default)]
    crops: Vec<([i32; 3], f32)>,
    /// Oyuncular birbirine vurabilir mi (eski dosya: acik)
    #[serde(default = "default_true")]
    pvp: bool,
}

fn arg_value(args: &[String], name: &str, default: &str) -> String {
    args.iter()
        .position(|a| a == name)
        .and_then(|i| args.get(i + 1))
        .cloned()
        .unwrap_or_else(|| default.to_string())
}

type Chests = HashMap<(i32, i32, i32), Vec<protocol::ChestSlot>>;

fn save_edits(path: &PathBuf, (seed, rivers, tall_trees, wild_grass): (u32, bool, bool, bool), edits: &HashMap<(i32, i32, i32), u8>, chests: &Chests, corpses: &[protocol::CorpseData], crops: &Crops, pvp: bool) {
    let data = ServerWorld {
        seed,
        rivers,
        tall_trees,
        wild_grass: Some(wild_grass),
        edits: edits.iter().map(|(p, id)| (p.0, p.1, p.2, *id)).collect(),
        chests: chests.iter().map(|(p, s)| (*p, s.clone())).collect(),
        corpses: corpses.to_vec(),
        crops: crops.to_list(),
        pvp,
    };
    let bytes = match serde_json::to_vec(&data) {
        Ok(b) => b,
        Err(e) => {
            eprintln!("Dunya kaydedilemedi (JSON): {e}");
            return;
        }
    };
    let tmp = path.with_extension("tmp");
    if let Err(e) = std::fs::write(&tmp, bytes) {
        eprintln!("Dunya kaydedilemedi ({}): {e}", tmp.display());
    } else if let Err(e) = std::fs::rename(&tmp, path) {
        eprintln!("Dunya kaydedilemedi ({} -> {}): {e}", tmp.display(), path.display());
    }
}

/// Bozuk dunya dosyasi icin kullanilmayan yedek adi: <isim>.bak, varsa <isim>.bak.<n>
fn backup_path(path: &Path) -> PathBuf {
    let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    let first = path.with_file_name(format!("{name}.bak"));
    if !first.exists() {
        return first;
    }
    (1..10_000)
        .map(|n| path.with_file_name(format!("{name}.bak.{n}")))
        .find(|p| !p.exists())
        .unwrap_or_else(|| {
            let secs = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
            path.with_file_name(format!("{name}.bak.{secs}"))
        })
}

/// Dogrulanmis esyayi kaydeder ve atan dahil herkese duyurur (herkes esyayi
/// ItemSpawn ile yaratir). Kayit doluysa en eskiler herkesten silinir.
fn spawn_world_item(
    server: &mut RenetServer,
    items: &mut ItemRegistry,
    id: u8,
    count: u32,
    pos: [f32; 3],
    vel: [f32; 3],
    delay: f32,
    now: Instant,
) {
    let (eid, evicted) = items.spawn(id, count, pos, now);
    for old in evicted {
        server.broadcast_message(DefaultChannel::ReliableOrdered, encode(&Msg::ItemRemove { eid: old }));
    }
    server.broadcast_message(
        DefaultChannel::ReliableOrdered,
        encode(&Msg::ItemSpawn { eid, id, count, pos, vel, delay }),
    );
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = env::args().collect();
    let bind: SocketAddr = arg_value(&args, "--bind", "0.0.0.0:5000").parse()?;
    let world_path = PathBuf::from(arg_value(&args, "--world", "server_world.json"));
    let spawn_text = arg_value(&args, "--spawn", "0,30,0");
    let spawn_parts: Vec<f32> = spawn_text.split(',').map(str::parse).collect::<Result<_, _>>()?;
    if spawn_parts.len() != 3 {
        return Err("--spawn X,Y,Z biçiminde olmalı".into());
    }
    let spawn = [spawn_parts[0], spawn_parts[1], spawn_parts[2]];

    // Kayitli dunya varsa onun seed'i ve degisiklikleri kullanilir.
    // Dosya var ama okunamiyorsa uzerine yazilmadan once yedeklenir.
    let saved: Option<ServerWorld> = match std::fs::read(&world_path) {
        Ok(bytes) => match serde_json::from_slice(&bytes) {
            Ok(w) => Some(w),
            Err(e) => {
                let backup = backup_path(&world_path);
                match std::fs::rename(&world_path, &backup) {
                    Ok(()) => eprintln!(
                        "UYARI: dunya dosyasi {} okunamadi ({e}); {} olarak yedeklendi, yeni dunya baslatiliyor.",
                        world_path.display(),
                        backup.display()
                    ),
                    Err(re) => {
                        return Err(format!(
                            "Dunya dosyasi {} okunamadi ({e}) ve yedeklenemedi ({re}); uzerine yazmamak icin sunucu baslatilmadi.",
                            world_path.display()
                        )
                        .into())
                    }
                }
                None
            }
        },
        // Sadece "dosya yok" yeni dunya demektir; baska okuma hatasinda (izin,
        // kilit...) yeni dunya acilirsa sonra gercek dunyanin uzerine yazilirdi.
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => {
            return Err(format!(
                "Dunya dosyasi {} okunamadi ({e}); uzerine yazmamak icin sunucu baslatilmadi.",
                world_path.display()
            )
            .into())
        }
    };
    let seed: u32 = match &saved {
        Some(w) => w.seed,
        None => arg_value(&args, "--seed", "20261126").parse()?,
    };
    let rivers = saved.as_ref().is_none_or(|w| w.rivers);
    let tall_trees = saved.as_ref().is_none_or(|w| w.tall_trees);
    let wild_grass = saved.as_ref().is_none_or(|w| w.wild_grass.unwrap_or(w.rivers));
    // PvP: komut satiri dosyadakinin onune gecer
    let pvp = match arg_value(&args, "--pvp", "").to_lowercase().as_str() {
        "on" | "1" | "true" => true,
        "off" | "0" | "false" => false,
        _ => saved.as_ref().is_none_or(|w| w.pvp),
    };
    let mut corpses = saved.as_ref().map(|w| w.corpses.clone()).unwrap_or_default();
    let mut crops = saved.as_ref().map(|w| Crops::from_list(&w.crops)).unwrap_or_default();
    let mut chests: Chests = saved
        .as_ref()
        .map(|w| {
            w.chests
                .iter()
                .map(|(p, s)| (*p, protocol::sanitize_chest(s.clone(), protocol::valid_item_id_any_mod)))
                .collect()
        })
        .unwrap_or_default();
    let mut edits: HashMap<(i32, i32, i32), u8> = saved
        .map(|w| w.edits.into_iter().map(|(x, y, z, id)| ((x, y, z), id)).collect())
        .unwrap_or_default();

    let socket = UdpSocket::bind(bind)?;
    let config = ServerConfig {
        current_time: SystemTime::now().duration_since(UNIX_EPOCH)?,
        max_clients: MAX_CLIENTS,
        protocol_id: PROTOCOL_ID,
        // Unsecure modda kontrol edilmez; istemci hangi adresle gelirse gelsin kabul.
        public_addresses: vec![SocketAddr::from(([127, 0, 0, 1], bind.port()))],
        authentication: ServerAuthentication::Unsecure,
    };
    let mut transport = NetcodeServerTransport::new(config, socket)?;
    let mut server = RenetServer::new(ConnectionConfig::default());
    let mut names: HashMap<u64, String> = HashMap::new();
    let mut skins: HashMap<u64, SkinData> = HashMap::new();
    let mut positions: HashMap<u64, [f32; 3]> = HashMap::new();
    // Yerdeki esyalar (oyundaki host ile ayni kurallar: protocol.rs ItemRegistry)
    let mut items = ItemRegistry::new();
    let mut drop_limits: HashMap<u64, RateLimiter> = HashMap::new();
    let mut death_limits: HashMap<u64, RateLimiter> = HashMap::new();
    let mut death_drop_limits: HashMap<u64, RateLimiter> = HashMap::new();
    // PvP (oyundaki host ile ayni kurallar: protocol.rs validate_attack)
    let mut dead: HashMap<u64, bool> = HashMap::new();
    // God modundaki oyuncu vurulamaz (PlayerState.god); kendisi vurabilir
    let mut gods: HashMap<u64, bool> = HashMap::new();
    // Sesli sohbet: sunucu sesi sadece dagitir (oynatmaz); sel sinirli
    let mut voice_limits: HashMap<u64, RateLimiter> = HashMap::new();
    let mut last_attack: HashMap<u64, Instant> = HashMap::new();
    let mut attack_limits: HashMap<u64, RateLimiter> = HashMap::new();
    let mut last_hurt_by: HashMap<u64, (u64, Instant)> = HashMap::new();
    let mut last_heartbeat = Instant::now();
    // Sunucunun oyun saati: herkes buna esitlenir (sabah baslar)
    let (mut hour, mut day) = (1.0f32, 1u32);
    let mut last_time_sync = Instant::now();
    let mut last_expire = Instant::now();

    let running = Arc::new(AtomicBool::new(true));
    {
        let running = Arc::clone(&running);
        let _ = ctrlc_like(move || running.store(false, Ordering::Relaxed));
    }

    println!("New Dawn dedicated server başlatıldı.");
    println!("Dinleme adresi: {bind}  |  Dünya seed: {seed}  |  Kayıtlı değişiklik: {}", edits.len());
    println!("Dünya dosyası: {}", world_path.display());
    println!("PvP: {}", if pvp { "açık" } else { "kapalı" });
    println!("İnternetten bağlantı için modemde UDP {} yönlendirmesi gerekir (ya da playit.gg tüneli).", bind.port());
    println!("Durdurmak için CTRL+C.");

    let tick = Duration::from_millis(16);
    let mut last = Instant::now();
    let mut last_save = Instant::now();
    let mut dirty = false;
    while running.load(Ordering::Relaxed) {
        let now = Instant::now();
        let dt = now.duration_since(last);
        last = now;

        server.update(dt);
        if let Err(err) = transport.update(dt, &mut server) {
            eprintln!("Ağ güncelleme uyarısı: {err}");
        }

        while let Some(event) = server.get_event() {
            match event {
                ServerEvent::ClientConnected { client_id } => {
                    println!("Bağlantı: {client_id}");
                    let send = |server: &mut RenetServer, msg: &Msg| {
                        server.send_message(client_id, DefaultChannel::ReliableOrdered, encode(msg))
                    };
                    send(&mut server, &Msg::Welcome { seed, rivers, tall_trees, wild_grass, spawn, pvp });
                    send(&mut server, &Msg::Time { hour, day });
                    for (id, name) in &names {
                        let skin = skins.get(id).copied().unwrap_or_default();
                        send(&mut server, &Msg::Name { id: *id, name: name.clone(), skin });
                    }
                    let all: Vec<(i32, i32, i32, u8)> =
                        edits.iter().map(|(p, id)| (p.0, p.1, p.2, *id)).collect();
                    for part in all.chunks(300) {
                        send(&mut server, &Msg::Edits(part.to_vec()));
                    }
                    for (pos, slots) in &chests {
                        send(&mut server, &Msg::Chest { pos: *pos, slots: slots.clone() });
                    }
                    for c in &corpses {
                        send(&mut server, &Msg::Corpse(c.clone()));
                    }
                    for msg in items.spawn_messages() {
                        send(&mut server, &msg);
                    }
                }
                ServerEvent::ClientDisconnected { client_id, reason } => {
                    positions.remove(&client_id);
                    skins.remove(&client_id);
                    drop_limits.remove(&client_id);
                    death_limits.remove(&client_id);
                    death_drop_limits.remove(&client_id);
                    dead.remove(&client_id);
                    gods.remove(&client_id);
                    voice_limits.remove(&client_id);
                    last_attack.remove(&client_id);
                    attack_limits.remove(&client_id);
                    last_hurt_by.remove(&client_id);
                    if let Some(name) = names.remove(&client_id) {
                        println!("{name} ayrıldı ({reason})");
                        server.broadcast_message(
                            DefaultChannel::ReliableOrdered,
                            encode(&Msg::System { text: format!("[Ağ] {} oyundan ayrıldı", name) }),
                        );
                    }
                    server.broadcast_message(
                        DefaultChannel::ReliableOrdered,
                        encode(&Msg::Leave { id: client_id }),
                    );
                }
            }
        }

        let mut incoming = Vec::new();
        for client_id in server.clients_id() {
            while let Some(msg) = server.receive_message(client_id, DefaultChannel::Unreliable) {
                incoming.push((client_id, msg.to_vec()));
            }
            while let Some(msg) = server.receive_message(client_id, DefaultChannel::ReliableOrdered) {
                incoming.push((client_id, msg.to_vec()));
            }
        }

        for (sender, bytes) in incoming {
            match decode(&bytes) {
                Some(Msg::PlayerState { state, .. }) => {
                    // Bozuk konum / bakis atilir; bilinmeyen eldeki esya bos el olur
                    let Some(state) = validate_player_state(&state, valid_item_id_any_mod) else {
                        continue;
                    };
                    positions.insert(sender, state.p);
                    dead.insert(sender, state.dead);
                    gods.insert(sender, state.god);
                    server.broadcast_message_except(
                        sender,
                        DefaultChannel::Unreliable,
                        encode(&Msg::PlayerState { id: sender, state }),
                    );
                }
                Some(Msg::Block { x, y, z, id }) => {
                    let ok = valid_block_id_any_mod(id)
                        && valid_block_y(y)
                        && positions.get(&sender).is_some_and(|p| within_reach(*p, x, y, z));
                    if ok {
                        edits.insert((x, y, z), id);
                        crops.note((x, y, z), id);
                        // Sandik kirildi / yerine baska blok kondu: icerigi gider
                        if id != BLOCK_CHEST {
                            chests.remove(&(x, y, z));
                        }
                        dirty = true;
                        server.broadcast_message_except(
                            sender,
                            DefaultChannel::ReliableOrdered,
                            encode(&Msg::Block { x, y, z, id }),
                        );
                    }
                }
                Some(Msg::Fell { at, dir, cells }) => {
                    if positions.get(&sender).is_some_and(|p| valid_fell(*p, at, dir, &cells)) {
                        for &(x, y, z) in &cells {
                            edits.insert((at.0 + x as i32, at.1 + y as i32, at.2 + z as i32), 0);
                        }
                        dirty = true;
                        server.broadcast_message_except(
                            sender,
                            DefaultChannel::ReliableOrdered,
                            encode(&Msg::Fell { at, dir, cells }),
                        );
                    }
                }
                // Blok yonleri: erim dogrulanip digerlerine dagitilir (sunucu saklamaz)
                // Sandik: erim dogrulanip saklanir ve digerlerine dagitilir
                Some(Msg::Chest { pos, slots }) => {
                    let near = positions.get(&sender).is_some_and(|p| within_reach(*p, pos.0, pos.1, pos.2));
                    if near && protocol::valid_block_y(pos.1) {
                        let slots = protocol::sanitize_chest(slots, protocol::valid_item_id_any_mod);
                        chests.insert(pos, slots.clone());
                        server.broadcast_message_except(sender, DefaultChannel::ReliableOrdered, encode(&Msg::Chest { pos, slots }));
                    }
                }
                Some(Msg::CorpseSlots { id, slots }) => {
                    let Some(c) = corpses.iter_mut().find(|c| c.id == id) else {
                        continue;
                    };
                    if positions.get(&sender).is_some_and(|p| corpse_in_reach(*p, c.pos)) {
                        c.slots = sanitize_slots(slots, CORPSE_SLOT_COUNT, valid_item_id_any_mod);
                        dirty = true;
                        let msg = Msg::CorpseSlots { id, slots: c.slots.clone() };
                        server.broadcast_message_except(sender, DefaultChannel::ReliableOrdered, encode(&msg));
                    }
                }
                Some(Msg::Facing(list)) => {
                    let ok: Vec<_> = sanitize_facings(list)
                        .into_iter()
                        .filter(|&(x, y, z, _)| positions.get(&sender).is_some_and(|p| within_reach(*p, x, y, z)))
                        .collect();
                    if !ok.is_empty() {
                        server.broadcast_message_except(sender, DefaultChannel::ReliableOrdered, encode(&Msg::Facing(ok)));
                    }
                }
                Some(Msg::Chat { text }) => {
                    let text = sanitize_chat(&text);
                    if text.is_empty() {
                        continue;
                    }
                    let name = names.get(&sender).cloned().unwrap_or_else(|| "Oyuncu".to_string());
                    let line = format!("{name}: {text}");
                    println!("{line}");
                    server.broadcast_message_except(
                        sender,
                        DefaultChannel::ReliableOrdered,
                        encode(&Msg::Chat { text: line }),
                    );
                }
                Some(Msg::Hello { name, skin }) if !names.contains_key(&sender) => {
                    let base = sanitize_name(&name);
                    let mut name = base.clone();
                    let mut n = 2;
                    while names.values().any(|v| *v == name) {
                        name = format!("{base}{n}");
                        n += 1;
                    }
                    println!("{name} katıldı ({sender})");
                    names.insert(sender, name.clone());
                    skins.insert(sender, skin);
                    server.broadcast_message(
                        DefaultChannel::ReliableOrdered,
                        encode(&Msg::Name { id: sender, name: name.clone(), skin }),
                    );
                    server.broadcast_message(
                        DefaultChannel::ReliableOrdered,
                        encode(&Msg::System { text: format!("[Ağ] {} oyuna katıldı", name) }),
                    );
                }
                Some(Msg::Skin { skin, .. }) if names.contains_key(&sender) => {
                    if skins.get(&sender) != Some(&skin) {
                        skins.insert(sender, skin);
                        server.broadcast_message_except(
                            sender,
                            DefaultChannel::ReliableOrdered,
                            encode(&Msg::Skin { id: sender, skin }),
                        );
                    }
                }
                Some(Msg::Died { cause, at, yaw, stacks, killer }) => {
                    let now = Instant::now();
                    dead.insert(sender, true);
                    // Envanter cesette kalir (oyundaki host ile ayni kural).
                    // Gecersiz yiginlar tek tek atlanir.
                    let sender_pos = positions.get(&sender).copied();
                    let valid = validate_death_drop(cause, at, &stacks, sender_pos, spawn, valid_item_id_any_mod);
                    let limit = death_drop_limits.entry(sender).or_insert_with(|| RateLimiter::for_death_drops(now));
                    if let Some(slots) = valid.filter(|_| limit.allow(now)) {
                        let corpse = CorpseData {
                            id: new_corpse_id(),
                            pos: at,
                            yaw: if yaw.is_finite() { yaw } else { 0.0 },
                            name: names.get(&sender).cloned().unwrap_or_else(|| "Oyuncu".to_string()),
                            skin: skins.get(&sender).copied().unwrap_or_default(),
                            age: 0.0,
                            slots,
                        };
                        if let Some(old) = corpse_to_evict(corpses.iter().map(|c| c.slots.is_empty())) {
                            corpses.remove(old);
                        }
                        server.broadcast_message(DefaultChannel::ReliableOrdered, encode(&Msg::Corpse(corpse.clone())));
                        corpses.push(corpse);
                        dirty = true;
                    }
                    // Olum satiri seli sinirlanir (sadece satir susar, ceset dustu)
                    let limit = death_limits.entry(sender).or_insert_with(|| RateLimiter::for_deaths(now));
                    if !limit.allow(now) {
                        continue;
                    }
                    let name = names.get(&sender).cloned().unwrap_or_else(|| "Oyuncu".to_string());
                    // PvP: olduren sunucunun kaydiyla dogrulanir, ismi sunucunun tablosundan
                    let credited = credited_killer(killer, last_hurt_by.remove(&sender), now);
                    let text = match (cause, credited.and_then(|k| names.get(&k))) {
                        (DEATH_PVP, Some(k)) => kill_text(&name, k),
                        _ => death_text(&name, cause),
                    };
                    println!("{text}");
                    // Olen dahil herkese: satiri istemci degil sunucu yazar
                    server.broadcast_message(DefaultChannel::ReliableOrdered, encode(&Msg::System { text }));
                }
                Some(Msg::Attack { target }) => {
                    let now = Instant::now();
                    let limit = attack_limits.entry(sender).or_insert_with(|| RateLimiter::for_attacks(now));
                    if !limit.allow(now) {
                        continue;
                    }
                    let fighter = |id: u64| {
                        positions.get(&id).map(|p| Fighter {
                            p: *p,
                            dead: dead.get(&id).copied().unwrap_or(false),
                            god: gods.get(&id).copied().unwrap_or(false),
                        })
                    };
                    let last = last_attack.get(&sender).copied();
                    let Some(dir) = validate_attack(pvp, sender, target, fighter(sender), fighter(target), last, now) else {
                        continue;
                    };
                    last_attack.insert(sender, now);
                    last_hurt_by.insert(target, (sender, now));
                    server.send_message(
                        target,
                        DefaultChannel::ReliableOrdered,
                        encode(&Msg::Hurt { amount: PVP_DAMAGE, from: sender, dir }),
                    );
                }
                Some(Msg::Voice { seq, data, .. }) if names.contains_key(&sender) => {
                    // Oyundaki host ile ayni kural (protocol.rs forward_voice):
                    // gercek gonderen yazilir, gonderene geri gitmez
                    let now = Instant::now();
                    let limit = voice_limits.entry(sender).or_insert_with(|| RateLimiter::for_voice(now));
                    if !limit.allow(now) {
                        continue;
                    }
                    if let Some(msg) = forward_voice(sender, seq, data) {
                        server.broadcast_message_except(sender, DefaultChannel::Unreliable, encode(&msg));
                    }
                }
                Some(Msg::DropRequest { id, count, pos, vel, delay }) => {
                    let now = Instant::now();
                    let limit = drop_limits.entry(sender).or_insert_with(|| RateLimiter::for_drops(now));
                    if !limit.allow(now) {
                        continue;
                    }
                    let sender_pos = positions.get(&sender).copied();
                    let Some(vel) = validate_drop(id, count, pos, vel, sender_pos, valid_item_id_any_mod) else {
                        continue;
                    };
                    spawn_world_item(&mut server, &mut items, id, count, pos, vel, clamp_pickup_delay(delay), now);
                }
                Some(Msg::PickupRequest { eid }) => {
                    let Some(player) = positions.get(&sender).copied() else {
                        continue;
                    };
                    // Ilk gelen kazanir
                    if let Some(item) = items.take(eid, Some(player)) {
                        server.send_message(
                            sender,
                            DefaultChannel::ReliableOrdered,
                            encode(&Msg::PickupGranted { eid, id: item.id, count: item.count }),
                        );
                        server.broadcast_message_except(
                            sender,
                            DefaultChannel::ReliableOrdered,
                            encode(&Msg::ItemRemove { eid }),
                        );
                    }
                }
                _ => {}
            }
        }

        // Suresi dolan esyalar ve "buradayim" sinyali (saniyede bir)
        if last_expire.elapsed() >= Duration::from_secs(1) {
            last_expire = Instant::now();
            for eid in items.expire(last_expire) {
                server.broadcast_message(DefaultChannel::ReliableOrdered, encode(&Msg::ItemRemove { eid }));
            }
        }
        advance_clock(&mut hour, &mut day, dt.as_secs_f32());
        for ((x, y, z), id) in crops.tick(dt.as_secs_f32()) {
            edits.insert((x, y, z), id);
            crops.note((x, y, z), id);
            server.broadcast_message(DefaultChannel::ReliableOrdered, encode(&Msg::Block { x, y, z, id }));
        }
        dirty |= !crops.is_empty();
        for c in &mut corpses {
            c.age += dt.as_secs_f32();
            dirty = true;
        }
        // Kemikler tozlasti (oyuncular kendi dunyalarinda ayni surede kaldirir)
        corpses.retain(|c| c.age < CORPSE_GONE_SECS);
        if last_time_sync.elapsed() >= Duration::from_millis(TIME_SYNC_INTERVAL_MS) {
            last_time_sync = Instant::now();
            server.broadcast_message(DefaultChannel::Unreliable, encode(&Msg::Time { hour, day }));
        }
        if last_heartbeat.elapsed() >= Duration::from_millis(HEARTBEAT_INTERVAL_MS) {
            last_heartbeat = Instant::now();
            server.broadcast_message(DefaultChannel::Unreliable, encode(&Msg::Heartbeat));
        }

        transport.send_packets(&mut server);
        if dirty && last_save.elapsed() > Duration::from_secs(30) {
            save_edits(&world_path, (seed, rivers, tall_trees, wild_grass), &edits, &chests, &corpses, &crops, pvp);
            last_save = Instant::now();
            dirty = false;
        }
        thread::sleep(tick.saturating_sub(last.elapsed()));
    }

    println!("Kapatılıyor, dünya kaydediliyor...");
    save_edits(&world_path, (seed, rivers, tall_trees, wild_grass), &edits, &chests, &corpses, &crops, pvp);
    // Oyunculara hemen haber ver (15 sn zaman asimi beklemesinler): guvenilir
    // kanal + 3 kopya guvenilmez kanal, sonra netcode kapanisi.
    let bye = encode(&Msg::Disconnect { reason: HOST_CLOSED_TEXT.to_string() });
    server.broadcast_message(DefaultChannel::ReliableOrdered, bye.clone());
    for _ in 0..3 {
        server.broadcast_message(DefaultChannel::Unreliable, bye.clone());
        transport.send_packets(&mut server);
    }
    transport.disconnect_all(&mut server);
    Ok(())
}

/// Bagimlilik eklemeden CTRL+C yakalama (Windows konsolu).
#[cfg(windows)]
fn ctrlc_like(handler: impl Fn() + Send + Sync + 'static) -> bool {
    use std::sync::OnceLock;
    static HANDLER: OnceLock<Box<dyn Fn() + Send + Sync>> = OnceLock::new();
    #[link(name = "kernel32")]
    extern "system" {
        fn SetConsoleCtrlHandler(routine: Option<unsafe extern "system" fn(u32) -> i32>, add: i32) -> i32;
    }
    unsafe extern "system" fn routine(_ctrl: u32) -> i32 {
        if let Some(h) = HANDLER.get() {
            h();
        }
        // Ana dongu kaydedip cikabilsin diye biraz bekle
        std::thread::sleep(std::time::Duration::from_millis(1500));
        1
    }
    let _ = HANDLER.set(Box::new(handler));
    unsafe { SetConsoleCtrlHandler(Some(routine), 1) != 0 }
}

#[cfg(not(windows))]
fn ctrlc_like(_handler: impl Fn() + Send + Sync + 'static) -> bool {
    false
}
