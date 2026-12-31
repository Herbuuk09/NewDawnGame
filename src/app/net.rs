//! Cok oyunculu: ag olaylari, baglanti durumu, diger oyuncular.
//!
//! Diger oyuncularin gorunen her seyi (konum, bakis, comelme, eldeki esya,
//! kol vurusu, olu mu) `PlayerState` ile gelir; gorunum `PlayerSkin` ile,
//! sistem satirlari (olum, katildi / ayrildi) `System` ile. Yerdeki esyalar
//! host-yetkili: bkz. `spawn_drop` ve `tick_items` (app/items.rs).
use super::*;

/// Bu kadar sn durum gelmeyen oyuncu gizlenir (kapanmis / kopmus; adi kalir)
const STALE_SECS: f64 = 3.0;
/// Kendi durumumuzu gonderme araligi (20 Hz)
const STATE_INTERVAL: f32 = 0.05;
/// Host: yerdeki esyalarin yerel fizikle bulunan konumunu bildirme araligi
const ITEM_REPORT_INTERVAL: f32 = 1.0;
/// Vurulunca itilme (player.rs hiz birimi: blok / tik)
const KNOCKBACK_H: f32 = 0.4;
const KNOCKBACK_UP: f32 = 0.3;

/// Bu oyuncunun aga giden gorunumu: yerel model ve envanter onizlemesiyle ayni
pub fn local_skin() -> SkinData {
    skin_from_look(&Look::local())
}

/// Sunucuya giris: dunyanin ham hali gelir, host'un yaptiklari az sonra. O
/// arada evler yok gorunmesin, oyuncu duvarin icine dusmesin.
#[derive(Default)]
pub struct Joining {
    /// Host kendi adimizi yolladi: butun degisiklikler ondan once gelir
    pub synced: bool,
    /// Ilk kez mi giriliyor (kayitli yeri yok)
    pub newcomer: bool,
    pub time: f32,
}

/// Bundan uzun surerse beklemeden oyuna girilir (sn)
const JOIN_WAIT: f32 = 10.0;

/// Bu bilgisayarda host baslatir ve modemde portu acmayi dener (UPnP).
pub fn open_host(
    terrain: Terrain,
    spawn: Vec3,
    name: &str,
) -> Result<(MultiplayerSession, Option<PortMapper>, Option<SocketAddr>), String> {
    let port = protocol::DEFAULT_PORT;
    let bind = SocketAddr::from(([0, 0, 0, 0], port));
    let lan = MultiplayerSession::local_lan_address(port).ok();
    let mut public = vec![SocketAddr::from(([127, 0, 0, 1], port))];
    public.extend(lan);
    let mut session =
        MultiplayerSession::host(bind, public, terrain, [spawn.x, spawn.y, spawn.z], name)
            .map_err(|e| {
                format!(
                    "{} portu açılamadı: {} | Başka bir oyun penceresi açık olabilir.",
                    port, e
                )
            })?;
    session.set_skin(local_skin());
    let mapper = lan.map(|a| PortMapper::start(port, a.ip()));
    Ok((session, mapper, lan))
}

/// Diger bir oyuncu: ad, gorunum, agdan gelen son durum ve cizim modeli
pub struct RemotePlayer {
    /// Bos: ad henuz gelmedi (isim etiketi cizilmez)
    pub name: String,
    pub look: Look,
    /// Son PlayerState. None: henuz gelmedi ya da eskidi (cizilmez, carpismaz)
    pub state: Option<PlayerStateData>,
    /// Son durumun geldigi an (get_time)
    pub last_seen: f64,
    pub avatar: RemoteAvatar,
}

impl RemotePlayer {
    pub fn new() -> Self {
        RemotePlayer {
            name: String::new(),
            look: Look::local(),
            state: None,
            last_seen: 0.0,
            avatar: RemoteAvatar::new(Vec3::ZERO),
        }
    }

    /// Agdan gelen durum: model (konum, bakis, comelme, eldeki esya, vurus) guncellenir
    pub fn apply_state(&mut self, state: PlayerStateData, now: f64) {
        self.state = Some(state);
        self.last_seen = now;
        self.avatar.apply_state(&state);
    }

    /// Model ve isim etiketi cizilsin mi? (durumu var ve olu degil)
    pub fn visible(&self) -> bool {
        self.state.is_some_and(|s| !s.dead)
    }

    /// Ayak konumu (ag durumu); gorunmuyorsa None (blok koymayi engellemez)
    pub fn feet(&self) -> Option<Vec3> {
        self.state
            .filter(|s| !s.dead)
            .map(|s| vec3(s.p[0], s.p[1], s.p[2]))
    }

    /// STALE_SECS'tir durum gelmediyse gizle (adi ve gorunumu kalir)
    pub fn expire_stale(&mut self, now: f64) {
        if self.state.is_some() && now - self.last_seen > STALE_SECS {
            self.state = None;
            self.avatar = RemoteAvatar::new(Vec3::ZERO);
        }
    }
}

impl Net {
    /// Oyuncunun kaydi (yoksa acilir)
    fn remote_mut(&mut self, id: u64) -> &mut RemotePlayer {
        self.remotes.entry(id).or_insert_with(RemotePlayer::new)
    }

    pub fn remove_remote(&mut self, id: u64) {
        self.remotes.remove(&id);
    }

    pub fn clear_remotes(&mut self) {
        self.remotes.clear();
    }
}

impl App {
    /// Bu dunyayi paylas (host ol). Basariliysa true.
    pub(super) fn start_hosting(&mut self, terrain: Terrain, spawn: Vec3) -> Result<(), String> {
        let (mut session, mapper, lan) = open_host(terrain, spawn, &self.settings.player_name)?;
        // Yerdeki (yerel) esyalar host'un kaydina gecer: katilanlar da gorur
        for (pos, id, count) in self.game.dropped.take_local() {
            session.spawn_item(id, count, pos.to_array(), [0.0; 3], 0.0);
        }
        for c in &self.game.world.corpses {
            session.register_corpse(c.id, c.pos.to_array());
        }
        // Dunyanin PvP ayari (kayitli; yeni gelenler Welcome ile ogrenir)
        session.set_pvp(self.game.pvp, false);
        self.net.session = Some(session);
        self.net.port_mapper = mapper;
        self.net.host_lan_address = lan;
        if let Some(lan) = lan {
            self.chat.push(format!("[Ağ] Aynı ağdakiler için: {}", lan));
        }
        Ok(())
    }

    /// Ag olaylari, baglanti durumu bildirimleri, uzak bloklar ve durum gonderimi
    pub(super) fn tick_network(&mut self, f: &Frame) {
        self.receive_network_events();
        self.watch_connection(f.dt);
        self.report_network_status();

        // Uzaktan gelen blok degisikliklerini uygula. World::set yuklenmemis
        // chunk'lar icin degisikligi saklar; chunk uretilince uygulanir.
        // Firin kayitlari da guncellenir; blok tekrar yayinlanmaz. Firin
        // icerigi ag ile ESLENMEZ: her oyuncunun kopyasinda sadece kendi koydugu
        // var. Bu yuzden uzaktan kirilan firinin BU oyuncudaki icerigi de
        // sacilir (spawn_drop -> ag): kopya olmaz, kimsenin esyasi kaybolmaz.
        // Sinir: istemcide host atani dogrular (gozunden en fazla
        // MAX_DROP_DISTANCE); firindan uzaktaysan bu esyalar reddedilir.
        if self.game.in_game && !self.net.pending_blocks.is_empty() {
            for (x, y, z, id) in std::mem::take(&mut self.net.pending_blocks) {
                let g = &mut self.game;
                let at = vec3(x as f32, y as f32, z as f32);
                if id == AIR {
                    self.block_sounds.broken(g.world.get(x, y, z), at.distance(g.player.pos));
                }
                for s in g.set_block_with_furnace(x, y, z, id) {
                    spawn_drop(&mut g.dropped, self.net.session.as_mut(), at, s.id, s.count, 3.0, 0.4);
                }
                // Baskasinin kirdigi yere su girdi: su burada da bosluklara yayilir
                if id == WATER {
                    let w = &g.world;
                    let cells = super::interact::water_fill((x, y, z), |a, b, c| if (a, b, c) == (x, y, z) { AIR } else { w.get(a, b, c) });
                    for c in cells {
                        g.world.set(c.0, c.1, c.2, WATER);
                    }
                }
            }
        }
        // Devrilen agaclar: kesilen blok yukarida kalkti
        if self.game.in_game {
            for (at, dir, cells) in std::mem::take(&mut self.net.pending_fells) {
                let cells: Vec<Cell> = cells.iter().map(|c| (at.0 + c.0 as i32, at.1 + c.1 as i32, at.2 + c.2 as i32)).collect();
                let g = &mut self.game;
                g.falling.fell(&mut g.world, at, Vec2::from_array(dir), &cells, None);
            }
        }
        // Blok yonleri: bloklardan sonra (yeni blok yonunu siler, bkz. World::set)
        if self.game.in_game && !self.net.pending_facings.is_empty() {
            for (x, y, z, rot) in std::mem::take(&mut self.net.pending_facings) {
                self.game.world.set_facing(x, y, z, rot);
            }
        }
        // Durumu gelmeyen oyuncu gizlenir (kapanmis / kopmus)
        let now_time = get_time();
        for r in self.net.remotes.values_mut() {
            r.expire_stale(now_time);
        }
        if self.net.session.is_none() && !self.net.remotes.is_empty() {
            self.net.clear_remotes();
        }
        if self.game.in_game {
            self.net.position_timer += f.dt;
            if self.net.position_timer >= STATE_INTERVAL {
                self.net.position_timer = 0.0;
                self.send_player_state();
            }
            self.report_item_positions(f.dt);
        }
    }

    /// Bu oyuncunun ag durumu (konum, bakis, comelme, ucma, eldeki esya, vurus, olu mu)
    fn local_state(&self) -> PlayerStateData {
        let g = &self.game;
        let p = g.player.pos;
        PlayerStateData {
            p: [p.x, p.y, p.z],
            yaw: g.player.yaw,
            pitch: g.player.pitch,
            crouch: g.player.crouching,
            flying: g.player.flying,
            crawl: g.player.crawling,
            ledge: g.player.grip().map(|p| p.to_array()),
            held: g.inventory.selected_block(g.selected).unwrap_or(0),
            swing_seq: g.swing_seq,
            dead: g.health.dead,
            god: g.god_mode,
        }
    }

    /// Durumu hemen gonder (20 Hz akisin disinda da: dunyaya girince, olunce)
    pub(super) fn send_player_state(&mut self) {
        let state = self.local_state();
        if let Some(session) = self.net.session.as_mut() {
            session.send_state(&state);
        }
    }

    /// Host: yerdeki esyalarin yerel fizik konumu (istemcilerin toplama
    /// uzakligi buna gore olculur; yoksa dogdugu yer kullanilir)
    fn report_item_positions(&mut self, dt: f32) {
        let net = &mut self.net;
        net.item_report_timer += dt;
        if net.item_report_timer < ITEM_REPORT_INTERVAL {
            return;
        }
        net.item_report_timer = 0.0;
        let Some(session) = net.session.as_mut().filter(|s| s.is_host()) else {
            return;
        };
        for (eid, p) in self.game.dropped.networked_positions() {
            session.update_item_position(eid, p.to_array());
        }
    }

    fn receive_network_events(&mut self) {
        let Some(session) = self.net.session.as_mut() else {
            return;
        };
        if session.is_host() {
            session.set_clock(self.game.world.time_of_day, self.game.world.day);
        }
        // Yeni gelen oyuncuya dunyadaki tum degisiklikler gonderilir.
        let world = &self.game.world;
        let result = session.tick_events(|| world.modified_chunks());
        let local_id = session.local_id();
        match result {
            Ok(events) => {
                for event in events {
                    self.apply_network_event(event, local_id);
                    if self.net.session.is_none() {
                        break; // baglanti koptu: oyundan cikildi
                    }
                }
            }
            Err(error) => self.connection_lost(error),
        }
    }

    /// Baglanti koptu (hata ya da Disconnected olayi). Istemci: oyun cevrimdisi
    /// DEVAM ETMEZ; dunya kaydedilir, cok oyunculu menusune donulur ve sebep
    /// gosterilir. Host: kendi dunyasi, tek oyunculu devam eder.
    fn connection_lost(&mut self, reason: String) {
        let was_host = self.net.session.as_ref().is_some_and(|s| s.is_host());
        if was_host {
            self.chat.push(format!("[Ağ] Bağlantı koptu: {}", reason));
            self.net.session = None;
            self.net.port_mapper = None;
            self.net.clear_remotes();
            // Ag kaydi yok artik: yerdeki esyalar dogrudan toplanabilsin
            self.game.dropped.forget_network_ids();
            return;
        }
        if self.game.in_game {
            self.leave_world();
            self.net.status = format!("Bağlantı koptu: {}", reason);
        } else {
            self.net.session = None;
            self.net.status = format!("Bağlantı hatası: {}", reason);
        }
        self.net.wait_timer = 0.0;
        self.state = State::Multiplayer;
    }

    /// Yukleme ekrani: host'un degisiklikleri islenip cevre cizilir olunca oyun baslar
    pub(super) fn step_joining(&mut self) {
        let Some(join) = self.net.joining.as_mut() else {
            return;
        };
        join.time += get_frame_time();
        let g = &mut self.game;
        let c = cell_of(g.player.pos);
        let (cx, cz) = (c.0.div_euclid(16), c.2.div_euclid(16));
        let drawn = |i: i32| g.world.chunks.get(&(cx + i % 3 - 1, cz + i / 3 - 1)).is_some_and(|c| c.has_mesh() && !c.dirty);
        let ready = join.synced && self.net.pending_blocks.is_empty() && (0..9).all(drawn);
        if !ready && join.time < JOIN_WAIT {
            return;
        }
        if join.newcomer {
            let at = super::loading::clear_of_blocks(&g.world, g.player.pos);
            g.player.place(at);
        }
        self.net.joining = None;
        self.state = State::Playing;
        self.send_player_state();
        self.grab_mouse();
    }

    fn apply_network_event(&mut self, event: NetEvent, local_id: u64) {
        match event {
            NetEvent::World {
                seed,
                rivers,
                tall_trees,
                wild_grass,
                spawn: remote_spawn,
                pvp,
            } => {
                let (loaded, loaded_spawn) = start_world(Terrain { seed, rivers, tall_trees, wild_grass });
                self.game.world = loaded;
                let mut spawn = vec3(remote_spawn[0], remote_spawn[1], remote_spawn[2]);
                if spawn == Vec3::ZERO {
                    spawn = loaded_spawn;
                }
                self.game.spawn = spawn;
                self.reset_for_new_world(spawn);
                let g = &mut self.game;
                g.seed_label = seed.to_string();
                // Istemci dunyayi (bloklar, harita, logo) KAYDETMEZ: dunya host'un
                // ve listede gorunmemeli. Klasor yok; save_now sadece oyuncu
                // verisini yazar (saves::save_client_player).
                let played = client_play_time(seed);
                g.world_info = SaveInfo {
                    name: seed.to_string(),
                    folder: String::new(),
                    created: now_secs(),
                    play_time: played,
                    client_of: Some(seed),
                };
                g.play_secs = played as f64;
                g.thumb_timer = None;
                g.pvp = pvp;
                // Bu bilgisayarda BU ADIN bu sunucudaki kaydi (envanter, konum,
                // can, xp): istemci envanteri host'ta degil burada saklanir
                // (host-yetkili envanter yok; istemciye guvenilir).
                let saved = load_client_player(seed, &self.settings.player_name);
                let newcomer = saved.as_ref().is_none_or(|p| p.pos.is_none());
                g.apply_player_save(saved, self.net.session.as_mut());
                let g = &mut self.game;
                // Kayitli konum dogus noktasindan uzak olabilir: ayaginin alti hazir olsun
                let pc = cell_of(g.player.pos);
                prepare_area(&mut g.world, pc.0.div_euclid(16), pc.2.div_euclid(16), 2);
                g.in_game = true;
                g.loading_new = false;
                self.net.joining = Some(Joining { newcomer, ..Default::default() });
                self.state = State::Loading;
                self.net.status = "Bağlandı".to_string();
                // Host esya / blok isteklerini son bilinen konuma gore dogrular:
                // ilk istekten once konumumuz bilinsin
                self.send_player_state();
                self.net.position_timer = 0.0;
            }
            NetEvent::Chat(message) => {
                // Adi sunucu yazar ("ad: yazi"); ag uyarisi kimseninkine uymaz
                let says = |r: &&RemotePlayer| !r.name.is_empty() && message.strip_prefix(r.name.as_str()).is_some_and(|m| m.starts_with(": "));
                match self.net.remotes.values().find(says).map(|r| r.look) {
                    Some(look) => self.chat.push_player(message, look),
                    None => self.chat.push(message),
                }
            }
            NetEvent::System { text } => self.chat.push_system(text),
            NetEvent::Block { x, y, z, id } => self.net.pending_blocks.push((x, y, z, id)),
            NetEvent::Fell { at, dir, cells } => self.net.pending_fells.push((at, dir, cells)),
            NetEvent::Chunk { cx, cz, data } => self.game.world.apply_remote_chunk(cx, cz, data),
            // Host kendi adimizi / gorunumumuzu da bize yollar: kendimizi cizmeyiz
            NetEvent::Name { id, .. } if id == local_id => {
                if let Some(join) = self.net.joining.as_mut() {
                    join.synced = true;
                }
            }
            NetEvent::PlayerSkin { id, .. } | NetEvent::PlayerState { id, .. }
                if id == local_id => {}
            NetEvent::Name { id, name } => {
                // Host: yeni gelen oyuncu dunyadaki blok yonlerini de alsin
                if let Some(session) = self.net.session.as_mut().filter(|s| s.is_host()) {
                    let list = self.game.world.facing_list();
                    if !list.is_empty() {
                        session.send_facings_to(id, &list);
                    }
                    for (pos, chest) in &self.game.world.chests {
                        session.send_chest_to(id, *pos, chest.to_net());
                    }
                    for c in &self.game.world.corpses {
                        session.send_corpse_to(id, c.to_data());
                    }
                }
                self.net.remote_mut(id).name = name;
            }
            NetEvent::Facing(list) => self.net.pending_facings.extend(list),
            NetEvent::Chest { pos, slots } => {
                self.game.world.chests.insert(pos, crate::survival::Chest::from_net(&slots));
                self.game.world.unsaved_changes = true;
            }
            NetEvent::Corpse(data) => {
                let mut corpse = Corpse::from_data(data);
                corpse.start = self.dying_player(corpse.pos);
                push_corpse(&mut self.game.world.corpses, corpse);
                self.game.world.unsaved_changes = true;
            }
            NetEvent::CorpseSlots { id, slots } => {
                if let Some(c) = self.game.world.corpses.iter_mut().find(|c| c.id == id) {
                    c.chest = Chest::from_net_sized(&slots, protocol::CORPSE_SLOT_COUNT);
                    self.game.world.unsaved_changes = true;
                }
            }
            NetEvent::PlayerSkin { id, skin } => self.net.remote_mut(id).look = look_from_skin(&skin),
            NetEvent::PlayerState { id, state } => self.net.remote_mut(id).apply_state(state, get_time()),
            NetEvent::Leave { id } => self.net.remove_remote(id),
            NetEvent::ItemSpawn { eid, id, count, pos, vel, delay } => {
                self.game
                    .dropped
                    .insert_networked(eid, Vec3::from_array(pos), Vec3::from_array(vel), id, count, delay);
            }
            NetEvent::Hurt { amount, from, dir } => self.apply_hurt(amount, from, dir),
            NetEvent::Pvp { on } => self.game.pvp = on,
            // Sunucunun saati gecerli: gun ve gokyuzu herkeste ayni
            NetEvent::Time { hour, day } => {
                self.game.world.time_of_day = hour;
                self.game.world.day = day;
            }
            NetEvent::Voice { id, seq, data } if id != local_id => self.receive_voice(id, seq, &data),
            NetEvent::Voice { .. } => {}
            NetEvent::ItemRemove { eid } => {
                self.game.dropped.remove_eid(eid);
            }
            NetEvent::PickupGranted { eid, id, count } => {
                let g = &mut self.game;
                g.dropped.remove_eid(eid);
                let left = g.inventory.add(id, count);
                if left < count {
                    g.name_timer = g.name_timer.max(1.2);
                }
                // Bu arada envanter dolduysa artan yine yere (aga) atilir
                let at = g.player.pos + vec3(0.0, 1.2, 0.0);
                spawn_drop(&mut g.dropped, self.net.session.as_mut(), at, id, left, 2.0, 1.0);
            }
            NetEvent::Disconnected { reason } => self.connection_lost(reason),
            NetEvent::Mobs(snaps) => self.apply_mob_snapshot(&snaps),
            NetEvent::MobAttacked { attacker, id } => self.hit_mob_remote(attacker, id),
        }
    }

    /// Bir oyuncu (host dogruladi) ya da zombi bize vurdu. Hasari bu oyun uygular: god
    /// modunda ya da oluyken yok sayilir. Kucuk bir itme ve kizarma; olduyse
    /// olum nedeni olduren oyuncudur (satiri host yazar).
    pub(super) fn apply_hurt(&mut self, amount: u8, from: u64, dir: [f32; 3]) {
        let g = &mut self.game;
        if g.god_mode || g.health.dead || !g.in_game {
            return;
        }
        g.health.damage(amount as i32);
        // Itme (player.rs hizi blok / tik): yatay 0.4, hafif yukari
        g.player.vel.x += dir[0] * KNOCKBACK_H;
        g.player.vel.z += dir[2] * KNOCKBACK_H;
        if !g.player.flying {
            g.player.vel.y = g.player.vel.y.max(KNOCKBACK_UP);
        }
        if g.health.take_death() {
            let zombie = from == protocol::ZOMBIE_ATTACKER;
            self.on_death(if zombie { DeathCause::Zombie } else { DeathCause::Player { killer: from } });
        }
    }

    /// Bu yerde yeni olen oyuncunun son ani (bkz. `Corpse::start`)
    fn dying_player(&self, at: Vec3) -> Option<(Vec3, Pose, Vec3)> {
        const NEAR: f32 = 1.5;
        let g = &self.game;
        if g.health.dead && g.player.pos.distance(at) < NEAR {
            return Some(super::draw::last_moment(g));
        }
        let r = self.net.remotes.values().map(|r| &r.avatar).find(|a| a.pos.distance(at) < NEAR)?;
        Some((r.pos, r.pose(), r.velocity()))
    }

    /// Katilmaya calisirken 15 sn'de baglanamazsa vazgec
    fn watch_connection(&mut self, dt: f32) {
        let net = &mut self.net;
        if self.state == State::Multiplayer && net.session.as_ref().is_some_and(|s| !s.is_host()) {
            net.wait_timer += dt;
            if net.wait_timer > 15.0 {
                net.status = "15 saniyede bağlanılamadı: adres yanlış ya da host kapalı.".to_string();
                net.session = None;
                net.wait_timer = 0.0;
            }
        }
    }

    /// UPnP durumu degisince sohbete yaz
    fn report_network_status(&mut self) {
        let net = &mut self.net;
        if let Some(mapper) = &net.port_mapper {
            let status = mapper.status();
            if Some(&status) != net.last_nat_status.as_ref() {
                for line in status.describe() {
                    self.chat.push(line);
                }
                net.last_nat_status = Some(status);
            }
        } else {
            net.last_nat_status = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state(p: [f32; 3]) -> PlayerStateData {
        PlayerStateData { p, ..Default::default() }
    }

    #[test]
    fn remote_player_state_visibility_and_stale() {
        let mut r = RemotePlayer::new();
        assert!(!r.visible() && r.feet().is_none(), "durum gelmeden cizilmez");
        r.apply_state(state([1.0, 20.0, 2.0]), 10.0);
        assert!(r.visible());
        assert_eq!(r.feet(), Some(vec3(1.0, 20.0, 2.0)));
        assert_eq!(r.avatar.pos, vec3(1.0, 20.0, 2.0));
        // Olu: model ve isim gizli, blok koymayi engellemez
        r.apply_state(PlayerStateData { dead: true, ..state([1.0, 20.0, 2.0]) }, 11.0);
        assert!(!r.visible() && r.feet().is_none());
        r.apply_state(state([1.0, 20.0, 2.0]), 12.0);
        assert!(r.visible());
        // Eskiyen durum gizlenir; ad kalir
        r.name = "Ali".to_string();
        r.expire_stale(12.0 + STALE_SECS - 0.1);
        assert!(r.visible());
        r.expire_stale(12.0 + STALE_SECS + 0.1);
        assert!(!r.visible() && r.state.is_none());
        assert_eq!(r.name, "Ali");
    }

    #[test]
    fn remote_player_swing_seq_triggers_one_swing() {
        let mut r = RemotePlayer::new();
        r.apply_state(PlayerStateData { swing_seq: 9, crouch: true, ..state([0.0, 20.0, 0.0]) }, 0.0);
        r.avatar.tick(1.0 / 60.0, &|_| None);
        assert_eq!(r.avatar.pose().swing, 0.0, "ilk durum vurus degil");
        assert!(r.avatar.pose().crouch);
        r.apply_state(PlayerStateData { swing_seq: 10, ..state([0.0, 20.0, 0.0]) }, 0.05);
        r.avatar.tick(1.0 / 60.0, &|_| None);
        assert!(r.avatar.pose().swing > 0.0);
        assert!(!r.avatar.pose().crouch);
    }

    #[test]
    fn net_remove_and_clear_remotes() {
        let mut net = Net::new();
        net.remote_mut(5).name = "Ali".to_string();
        net.remote_mut(6).apply_state(state([0.0; 3]), 0.0);
        net.remote_mut(5).look = look_from_skin(&SkinData { shirt: [1, 2, 3], ..SkinData::default() });
        assert_eq!(net.remotes.len(), 2);
        assert_eq!(net.remotes[&5].name, "Ali");
        net.remove_remote(5);
        assert!(!net.remotes.contains_key(&5));
        net.clear_remotes();
        assert!(net.remotes.is_empty());
    }

    #[test]
    fn local_skin_matches_local_model_exactly() {
        assert_eq!(local_skin(), SkinData::default());
        assert!(look_from_skin(&local_skin()) == Look::local());
    }
}
