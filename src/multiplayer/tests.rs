use super::*;
use std::thread;

/// Elle: SERVER_ADDR=127.0.0.1:5077 (calisan dedicated sunucuya baglanir)
#[test]
#[ignore]
fn joins_dedicated_server() {
    let addr: SocketAddr = std::env::var("SERVER_ADDR").unwrap().parse().unwrap();
    let mut a = MultiplayerSession::join(addr, "Ayse").unwrap();
    let mut b = MultiplayerSession::join(addr, "Mehmet").unwrap();
    let (mut a_world, mut b_saw_chat, mut b_saw_name, mut sent) = (false, false, false, false);
    let (mut b_saw_state, mut b_saw_death, mut a_saw_item) = (false, false, false);
    for _ in 0..1000 {
        for e in a.tick_events(Vec::new).unwrap() {
            match e {
                NetEvent::World { .. } => a_world = true,
                NetEvent::ItemSpawn { id: 3, count: 2, .. } => a_saw_item = true,
                _ => {}
            }
        }
        for e in b.tick_events(Vec::new).unwrap() {
            match e {
                NetEvent::Chat(line) if line == "Ayse: selam" => b_saw_chat = true,
                NetEvent::Name { name, .. } if name == "Ayse" => b_saw_name = true,
                NetEvent::PlayerState { state, .. } if state.crouch => b_saw_state = true,
                NetEvent::System { text } if text == "[Ölüm] Ayse düştü" => b_saw_death = true,
                _ => {}
            }
        }
        if a_world {
            let state = PlayerStateData { p: [0.0, 30.0, 0.0], crouch: true, ..Default::default() };
            a.send_state(&state);
        }
        if a_world && b_saw_name && !sent {
            a.send_chat("selam");
            a.send_died(crate::survival::DeathCause::Fall, [0.0; 3], 0.0, Vec::new());
            a.spawn_item(3, 2, [0.0, 31.0, 0.0], [0.0; 3], 0.0);
            sent = true;
        }
        if b_saw_chat && b_saw_state && b_saw_death && a_saw_item {
            break;
        }
        thread::sleep(Duration::from_millis(5));
    }
    assert!(a_world && b_saw_name && b_saw_chat);
    assert!(b_saw_state && b_saw_death && a_saw_item);
}

// ---------------- Yerel host + istemci(ler) test duzenegi ----------------

type Snapshot = Vec<((i32, i32), Vec<u8>)>;

/// Host ve istemciler ayni makinede (127.0.0.1); butun olaylar biriktirilir.
struct Net {
    host: MultiplayerSession,
    host_addr: SocketAddr,
    clients: Vec<MultiplayerSession>,
    snapshot: Snapshot,
    host_events: Vec<NetEvent>,
    client_events: Vec<Vec<NetEvent>>,
}

/// Host + `names.len()` istemci; `setup` istemciler baglanmadan once
/// cagrilir (or. gorunum ayari). Herkes dunyayi alip host herkesin adini
/// ogrenene kadar bekler.
fn group(
    host_name: &str,
    names: &[&str],
    snapshot: Snapshot,
    setup: impl FnOnce(&mut MultiplayerSession, &mut [MultiplayerSession]),
) -> Net {
    // Bos port: once yoklanir, sonra host acilir. Testler paralel kostugu
    // icin arada baskasi kapabilir: birkac kez denenir.
    let (host, bind) = (0..10)
        .find_map(|_| {
            let probe = UdpSocket::bind("127.0.0.1:0").ok()?;
            let port = probe.local_addr().ok()?.port();
            drop(probe);
            let bind: SocketAddr = format!("127.0.0.1:{port}").parse().ok()?;
            MultiplayerSession::host(bind, vec![bind], 123.into(), [1.0, 2.0, 3.0], host_name)
                .ok()
                .map(|h| (h, bind))
        })
        .expect("host acilamadi");
    let clients: Vec<MultiplayerSession> = names
        .iter()
        .map(|n| MultiplayerSession::join(bind, n).unwrap())
        .collect();
    let n = clients.len();
    let mut net = Net {
        host,
        host_addr: bind,
        clients,
        snapshot,
        host_events: Vec::new(),
        client_events: vec![Vec::new(); n],
    };
    setup(&mut net.host, &mut net.clients);
    net.pump("baglanti", |_, _| {}, |net| {
        let names_known = net
            .host_events
            .iter()
            .filter(|e| matches!(e, NetEvent::Name { .. }))
            .count()
            >= n;
        names_known
            && net
                .client_events
                .iter()
                .all(|ev| ev.iter().any(|e| matches!(e, NetEvent::World { .. })))
    });
    net
}

/// Tek istemcili duzenek: host "Serdar", istemci "Ali"
fn pair() -> Net {
    group("Serdar", &["Ali"], Vec::new(), |_, _| {})
}

impl Net {
    fn tick_all(&mut self) {
        let snap = &self.snapshot;
        self.host_events
            .extend(self.host.tick_events(|| snap.clone()).unwrap());
        for (c, ev) in self.clients.iter_mut().zip(self.client_events.iter_mut()) {
            ev.extend(c.tick_events(Vec::new).unwrap());
        }
    }

    /// `step` her turda (unreliable mesajlar kaybolabilir: tekrar gonder),
    /// `done` olunca dur; zaman asiminda testi dusurur.
    fn pump(
        &mut self,
        what: &str,
        mut step: impl FnMut(&mut MultiplayerSession, &mut [MultiplayerSession]),
        mut done: impl FnMut(&Net) -> bool,
    ) {
        for _ in 0..1500 {
            step(&mut self.host, &mut self.clients);
            self.tick_all();
            if done(self) {
                return;
            }
            thread::sleep(Duration::from_millis(2));
        }
        panic!(
            "zaman asimi: {what}\nhost olaylari: {:?}\nistemci olaylari: {:?}",
            self.host_events, self.client_events
        );
    }

    fn host_saw(&self, f: impl Fn(&NetEvent) -> bool) -> bool {
        self.host_events.iter().any(f)
    }

    fn client_saw(&self, i: usize, f: impl Fn(&NetEvent) -> bool) -> bool {
        self.client_events[i].iter().any(f)
    }

    fn count(events: &[NetEvent], f: impl Fn(&NetEvent) -> bool) -> usize {
        events.iter().filter(|e| f(e)).count()
    }

    /// Istemcinin konumu host'a ulassin (esya / blok istekleri buna gore dogrulanir)
    fn place_client(&mut self, i: usize, state: PlayerStateData) {
        let id = self.clients[i].local_id();
        self.pump(
            "istemci konumu",
            |_, c| c[i].send_state(&state),
            |net| net.host_saw(|e| matches!(e, NetEvent::PlayerState { id: x, state: s } if *x == id && *s == state)),
        );
    }
}

#[test]
fn client_gets_saved_world_names_and_validated_edits() {
    let saved_chunk = vec![7u8, 0, 64, 1, 2, 3];
    let mut net = group("Serdar", &["Ali"], vec![((4, -2), saved_chunk.clone())], |_, _| {});
    assert!(net.client_saw(0, |e| matches!(e, NetEvent::Chunk { cx: 4, cz: -2, data } if *data == saved_chunk)));
    assert!(net.client_saw(0, |e| matches!(e, NetEvent::Name { id: HOST_ID, name } if name == "Serdar")));
    // Katilma satiri sistem satiri olarak herkese
    assert!(net.client_saw(0, |e| matches!(e, NetEvent::System { text } if text == "[Ağ] Ali oyuna katıldı")));

    // Yukleme ekrani kendi adini bekler: dunya o ana dek gelmis olmali
    let own = net.clients[0].local_id();
    let at = |f: &dyn Fn(&NetEvent) -> bool| net.client_events[0].iter().position(f);
    let chunk = at(&|e| matches!(e, NetEvent::Chunk { .. }));
    let named = at(&|e| matches!(e, NetEvent::Name { id, .. } if *id == own));
    assert!(chunk.is_some() && named.is_some() && chunk < named);

    // Bakis yonu iki yone de ulasmali (istemcinin yaw'i sarilmis gelir)
    net.pump(
        "bakis yonu",
        |h, c| {
            h.send_state(&PlayerStateData { p: [1.0, 2.0, 3.0], yaw: -1.0, pitch: 0.25, ..Default::default() });
            c[0].send_state(&PlayerStateData { p: [0.0, 2.0, 0.0], yaw: 7.0, pitch: -0.5, ..Default::default() });
        },
        |net| {
            net.host_saw(|e| matches!(e, NetEvent::PlayerState { state, .. }
                if (state.yaw - (7.0 - std::f32::consts::TAU)).abs() < 1e-4 && (state.pitch + 0.5).abs() < 1e-6))
                && net.client_saw(0, |e| matches!(e, NetEvent::PlayerState { id: HOST_ID, state }
                    if state.yaw == -1.0 && state.pitch == 0.25))
        },
    );
    net.clients[0].send_block(0, -1, 0, 3); // dunya yuksekligi disi: reddedilmeli
    net.clients[0].send_block(900, 3, 3, 3); // cok uzak: reddedilmeli
    net.clients[0].send_block(1, 3, 3, 3); // erisim icinde: kabul
    // Agac: erimde olan ulasir, uzaktaki reddedilir
    net.clients[0].send_fell((900, 3, 3), [1.0, 0.0], vec![(0, 1, 0)]);
    net.clients[0].send_fell((1, 3, 3), [1.0, 0.0], vec![(0, 1, 0), (-3, 14, 3)]);
    net.clients[0].send_chat("merhaba");
    net.pump("blok ve sohbet", |_, _| {}, |net| {
        net.host_saw(|e| matches!(e, NetEvent::Chat(l) if l.starts_with("Ali:")))
    });
    assert!(net.host_saw(|e| matches!(e, NetEvent::Block { x: 1, y: 3, z: 3, id: 3 })));
    assert!(net.host_saw(|e| matches!(e, NetEvent::Fell { at: (1, 3, 3), cells, .. } if cells.len() == 2)));
    assert!(!net.host_saw(|e| matches!(e, NetEvent::Fell { at: (900, ..), .. })));
    assert!(!net.host_saw(|e| matches!(e, NetEvent::Block { x: 900, .. } | NetEvent::Block { y: -1, .. })));
    assert!(net.host_saw(|e| *e == NetEvent::Chat("Ali: merhaba".to_string())));
}

/// Her PlayerState alani ve her olay karsi tarafa ulasir.
#[test]
fn replication_matrix() {
    let host_skin = SkinData { shirt: [1, 2, 3], ..SkinData::default() };
    let ali_skin = SkinData { hair: [200, 10, 10], eyes: [9, 9, 9], ..SkinData::default() };
    let mut net = group("Serdar", &["Ali", "Veli"], Vec::new(), |h, c| {
        h.set_skin(host_skin);
        c[0].set_skin(ali_skin);
    });
    let ali = net.clients[0].local_id();
    let veli = net.clients[1].local_id();
    assert_ne!(ali, HOST_ID);

    // --- Gorunum: istemcininki host'a ve diger istemciye, host'unki istemcilere
    assert!(net.host_saw(|e| *e == NetEvent::PlayerSkin { id: ali, skin: ali_skin }));
    assert!(net.host_saw(|e| *e == NetEvent::PlayerSkin { id: veli, skin: SkinData::default() }));
    for i in 0..2 {
        assert!(net.client_saw(i, |e| *e == NetEvent::PlayerSkin { id: HOST_ID, skin: host_skin }));
    }
    net.pump("Ali'nin gorunumu Veli'ye", |_, _| {}, |net| {
        net.client_saw(1, |e| *e == NetEvent::PlayerSkin { id: ali, skin: ali_skin })
    });
    // Oyun icinde degisen gorunum
    let new_skin = SkinData { pants: [5, 6, 7], ..ali_skin };
    net.clients[0].set_skin(new_skin);
    net.host.set_skin(SkinData::default());
    assert_eq!(net.clients[0].local_skin(), new_skin);
    assert_eq!(net.host.local_skin(), SkinData::default());
    net.pump("gorunum guncellemesi", |_, _| {}, |net| {
        net.host_saw(|e| *e == NetEvent::PlayerSkin { id: ali, skin: new_skin })
            && net.client_saw(1, |e| *e == NetEvent::PlayerSkin { id: ali, skin: new_skin })
            && net.client_saw(0, |e| *e == NetEvent::PlayerSkin { id: HOST_ID, skin: SkinData::default() })
    });

    // --- PlayerState: her alan iki yone ve istemciden istemciye
    let ali_state = PlayerStateData {
        crawl: false,
        ledge: Some([0.5, 21.5, 0.0]),
        p: [0.0, 20.0, 0.0],
        yaw: 0.5,
        pitch: -0.25,
        crouch: true,
        flying: true,
        held: 101,
        swing_seq: 42,
        dead: true,
        god: true,
    };
    let host_state = PlayerStateData {
        crawl: false,
        ledge: None,
        p: [3.0, 21.0, -4.0],
        yaw: -1.0,
        pitch: 0.5,
        crouch: false,
        flying: true,
        held: 3,
        swing_seq: 7,
        dead: false,
        god: false,
    };
    net.pump(
        "oyuncu durumu",
        |h, c| {
            h.send_state(&host_state);
            c[0].send_state(&ali_state);
        },
        |net| {
            net.host_saw(|e| *e == NetEvent::PlayerState { id: ali, state: ali_state })
                && net.client_saw(0, |e| *e == NetEvent::PlayerState { id: HOST_ID, state: host_state })
                && net.client_saw(1, |e| *e == NetEvent::PlayerState { id: ali, state: ali_state })
                && net.client_saw(1, |e| *e == NetEvent::PlayerState { id: HOST_ID, state: host_state })
        },
    );
    // Gecersiz eldeki esya bos el olur
    let bad = PlayerStateData { held: 9, swing_seq: 43, ..ali_state };
    net.pump("gecersiz eldeki esya", |_, c| c[0].send_state(&bad), |net| {
        net.host_saw(|e| matches!(e, NetEvent::PlayerState { state, .. } if state.swing_seq == 43 && state.held == 0))
    });
    let alive = PlayerStateData { dead: false, swing_seq: 44, ..ali_state };
    net.place_client(0, alive);
    net.place_client(1, PlayerStateData { p: [100.0, 20.0, 0.0], ..Default::default() });

    // --- Olum: isim host tarafindan, herkese (olen dahil) System olarak
    net.clients[0].send_died(crate::survival::DeathCause::Void, [0.0; 3], 0.0, Vec::new());
    net.host.send_died(crate::survival::DeathCause::Fall, [0.0; 3], 0.0, Vec::new());
    net.pump("olum satirlari", |_, _| {}, |net| {
        (0..2).all(|i| {
            net.client_saw(i, |e| matches!(e, NetEvent::System { text } if text == "[Ölüm] Ali boşluğa düştü"))
                && net.client_saw(i, |e| matches!(e, NetEvent::System { text } if text == "[Ölüm] Serdar düştü"))
        }) && net.host_saw(|e| matches!(e, NetEvent::System { text } if text == "[Ölüm] Ali boşluğa düştü"))
            && net.host_saw(|e| matches!(e, NetEvent::System { text } if text == "[Ölüm] Serdar düştü"))
    });
    // Sohbet sistem satiri gibi gorunemez
    assert!(!net.host_saw(|e| matches!(e, NetEvent::Chat(l) if l.contains("[Ölüm]"))));

    // --- Esya atma: gecersizler reddedilir, gecerli olan herkese (atan dahil)
    let near = [1.0, 21.0, 1.0];
    net.clients[0].spawn_item(9, 1, near, [0.0; 3], 0.0); // bilinmeyen esya
    net.clients[0].spawn_item(0, 1, near, [0.0; 3], 0.0); // hava
    net.clients[0].spawn_item(3, 0, near, [0.0; 3], 0.0); // 0 adet
    net.clients[0].spawn_item(3, MAX_DROP_COUNT + 1, near, [0.0; 3], 0.0); // cok fazla
    net.clients[0].spawn_item(3, 1, [60.0, 21.0, 1.0], [0.0; 3], 0.0); // uzak
    net.clients[0].spawn_item(3, 5, near, [100.0, 0.0, 0.0], 0.0); // gecerli (hiz kirpilir)
    net.pump("ItemSpawn herkese", |_, _| {}, |net| {
        net.host_saw(|e| matches!(e, NetEvent::ItemSpawn { .. }))
            && (0..2).all(|i| net.client_saw(i, |e| matches!(e, NetEvent::ItemSpawn { .. })))
    });
    let spawns = |ev: &[NetEvent]| Net::count(ev, |e| matches!(e, NetEvent::ItemSpawn { .. }));
    assert_eq!(spawns(&net.host_events), 1, "gecersiz esya atma kabul edildi");
    let eid = net
        .host_events
        .iter()
        .find_map(|e| match e {
            NetEvent::ItemSpawn { eid, id: 3, count: 5, pos, vel, .. } if *pos == near => {
                assert!((vel[0] - MAX_ITEM_SPEED).abs() < 1e-3);
                Some(*eid)
            }
            _ => None,
        })
        .expect("dogru ItemSpawn yok");
    for i in 0..2 {
        assert!(net.client_saw(i, |e| matches!(e, NetEvent::ItemSpawn { eid: x, .. } if *x == eid)));
    }

    // --- Toplama: uzaktaki Veli alamaz; Ali iki kez ister, bir kez alir
    net.clients[1].request_pickup(eid);
    net.clients[0].request_pickup(eid);
    net.clients[0].request_pickup(eid);
    // Isaret: sonraki esya geldiginde onceki istekler islenmis demektir
    net.clients[0].spawn_item(1, 1, near, [0.0; 3], 0.0);
    net.clients[1].request_pickup(999_999);
    net.clients[1].spawn_item(1, 2, [100.0, 21.0, 0.0], [0.0; 3], 0.0);
    net.pump("toplama", |_, _| {}, |net| {
        (0..2).all(|i| {
            net.client_saw(i, |e| matches!(e, NetEvent::ItemSpawn { count: 2, .. }))
                && net.client_saw(i, |e| matches!(e, NetEvent::ItemSpawn { id: 1, count: 1, .. }))
        })
    });
    let granted = |ev: &[NetEvent]| {
        Net::count(ev, |e| matches!(e, NetEvent::PickupGranted { .. }))
    };
    assert_eq!(granted(&net.client_events[0]), 1, "ayni esya iki kez verildi");
    assert!(net.client_saw(0, |e| *e == NetEvent::PickupGranted { eid, id: 3, count: 5 }));
    assert_eq!(granted(&net.client_events[1]), 0, "uzaktaki oyuncu esya aldi");
    // Toplayana ItemRemove gitmez; host ve digerine gider
    assert!(!net.client_saw(0, |e| *e == NetEvent::ItemRemove { eid }));
    assert!(net.client_saw(1, |e| *e == NetEvent::ItemRemove { eid }));
    assert!(net.host_saw(|e| *e == NetEvent::ItemRemove { eid }));

    // --- Host'un kendi esyasi: tek kod yolu (host'a da ItemSpawn olayi)
    let host_eid = net.host.spawn_item(4, 3, [3.0, 22.0, -4.0], [0.0, 1.0, 0.0], 0.0).unwrap();
    assert!(host_eid > eid);
    net.pump("host esyasi", |_, _| {}, |net| {
        net.host_saw(|e| matches!(e, NetEvent::ItemSpawn { eid: x, .. } if *x == host_eid))
            && (0..2).all(|i| net.client_saw(i, |e| matches!(e, NetEvent::ItemSpawn { eid: x, id: 4, count: 3, .. } if *x == host_eid)))
    });
    // Host once alir; istemcinin sonraki istegi bos doner
    assert_eq!(net.host.pickup_local(host_eid), Some((4, 3)));
    assert_eq!(net.host.pickup_local(host_eid), None);
    net.clients[0].request_pickup(host_eid);
    net.clients[0].spawn_item(1, 7, near, [0.0; 3], 0.0); // isaret
    net.pump("host toplamasi", |_, _| {}, |net| {
        (0..2).all(|i| net.client_saw(i, |e| *e == NetEvent::ItemRemove { eid: host_eid }))
            && net.client_saw(0, |e| matches!(e, NetEvent::ItemSpawn { count: 7, .. }))
    });
    assert!(!net.client_saw(0, |e| matches!(e, NetEvent::PickupGranted { eid: x, .. } if *x == host_eid)));
    // Host'un request_pickup'i PickupGranted olayi uretir
    let last = net.host.spawn_item(5, 1, [0.0, 21.0, 0.0], [0.0; 3], 0.0).unwrap();
    net.host.request_pickup(last);
    net.pump("host request_pickup", |_, _| {}, |net| {
        net.host_saw(|e| *e == NetEvent::PickupGranted { eid: last, id: 5, count: 1 })
    });

    // --- Yeni gelen oyuncu yerdeki esyalari alir (hiz 0)
    let mut late = MultiplayerSession::join(net.host_addr, "Gec").unwrap();
    let mut late_events = Vec::new();
    for _ in 0..1500 {
        net.tick_all();
        late_events.extend(late.tick_events(Vec::new).unwrap());
        if late_events.iter().any(|e| matches!(e, NetEvent::ItemSpawn { count: 7, .. })) {
            break;
        }
        thread::sleep(Duration::from_millis(2));
    }
    let late_spawn = late_events
        .iter()
        .find(|e| matches!(e, NetEvent::ItemSpawn { count: 7, .. }))
        .expect("yeni oyuncu yerdeki esyayi almadi");
    assert!(matches!(late_spawn, NetEvent::ItemSpawn { vel, .. } if *vel == [0.0; 3]));
    // Toplanmis esyalar gelmez
    assert!(!late_events.iter().any(|e| matches!(e, NetEvent::ItemSpawn { eid: x, .. } if *x == eid || *x == host_eid)));
    assert!(late_events.contains(&NetEvent::PlayerSkin { id: ali, skin: new_skin }));

    // --- Cesetler: tek guvenilir Died mesajinda, esya atma sinirina takilmaz.
    // (Olum siniri: oyuncu basina 3 birden; Ali bir kez oldu, Veli hic.)
    use crate::survival::DeathCause;
    let veli_at = [100.0, 21.0, 0.0]; // Veli'nin yani (place_client)
    let full: Vec<ChestSlot> = (0..CORPSE_SLOT_COUNT as u8).map(|i| (i, 4, 64, 0)).collect();
    net.clients[1].send_died(DeathCause::Fall, veli_at, 0.5, full.clone());
    // Bosluk: ceset host'un dogus noktasina (Ali oradan uzak)
    let at_spawn = [1.0, 3.0, 3.0];
    net.clients[0].send_died(DeathCause::Void, at_spawn, 0.0, vec![(0, 5, 2, 0)]);
    // Uzak konum: ceset yok. Bilinmeyen esya karisik: sadece gecerli yigin
    net.clients[1].send_died(DeathCause::Fall, [0.0, 21.0, 0.0], 0.0, vec![(0, 7, 1, 0)]);
    net.clients[0].send_died(DeathCause::Fall, [0.0, 21.0, 0.0], 0.0, vec![(0, 9, 1, 0), (1, 8, 1, 0)]);
    let death_lines = |ev: &[NetEvent]| {
        Net::count(ev, |e| matches!(e, NetEvent::System { text } if text.starts_with("[Ölüm]")))
    };
    // Onceki 2 satir + 4 yeni; satir cesetten sonra gelir
    net.pump("cesetler", |_, _| {}, |net| {
        death_lines(&net.host_events) >= 6 && (0..2).all(|i| death_lines(&net.client_events[i]) >= 6)
    });
    let corpses = |ev: &[NetEvent]| -> Vec<CorpseData> {
        ev.iter().filter_map(|e| if let NetEvent::Corpse(c) = e { Some(c.clone()) } else { None }).collect()
    };
    let with = |list: &[CorpseData], item: u8| list.iter().find(|c| c.slots.iter().any(|s| s.1 == item)).cloned();
    let on_host = corpses(&net.host_events);
    for ev in [&net.client_events[0], &net.client_events[1]] {
        let got = corpses(ev);
        let c = with(&got, 4).expect("tum envanter gelmeli");
        assert_eq!((c.pos, c.yaw, c.name.as_str(), &c.slots), (veli_at, 0.5, "Veli", &full));
        assert_eq!(with(&got, 5).unwrap().pos, at_spawn, "bosluk olumu dogus noktasinda");
        assert!(with(&got, 7).is_none(), "uzaktaki ceset kabul edildi");
        assert_eq!(with(&got, 8).unwrap().slots, vec![(1, 8, 1, 0)], "gecersiz yigin digerini goturmez");
        for c in got.iter().filter(|c| !c.slots.is_empty()) {
            assert!(on_host.contains(c), "herkeste ayni numara ve icerik");
        }
    }
    // Icerik: cesedin yanindaki Veli alabilir, uzaktaki Ali alamaz
    let id = with(&on_host, 4).unwrap().id;
    net.clients[0].send_corpse_slots(id, vec![(0, 6, 9, 0)]);
    net.clients[1].send_corpse_slots(id, vec![(0, 6, 1, 0)]);
    let taken = NetEvent::CorpseSlots { id, slots: vec![(0, 6, 1, 0)] };
    net.pump("ceset icerigi", |_, _| {}, |net| net.host_saw(|e| *e == taken) && net.client_saw(0, |e| *e == taken));
    assert!(!net.host_saw(|e| matches!(e, NetEvent::CorpseSlots { slots, .. } if slots[0].2 == 9)));
    // Host'un kendi olumu ayni yol
    net.host.send_died(DeathCause::Other, [3.0, 22.0, -4.0], 0.0, vec![(0, 3, 10, 0)]);
    net.pump("host'un cesedi", |_, _| {}, |net| {
        with(&corpses(&net.host_events), 3).is_some() && (0..2).all(|i| with(&corpses(&net.client_events[i]), 3).is_some())
    });
}

/// Olum satiri sinirlansa da ceset dogar (cesedin kendi, daha
/// comert siniri var)
#[test]
fn rate_limited_death_line_still_spawns_corpse() {
    let bind: SocketAddr = "127.0.0.1:0".parse().unwrap();
    let mut session =
        MultiplayerSession::host(bind, vec![bind], 1.into(), [0.0, 30.0, 0.0], "Host").unwrap();
    let host = session.host.as_mut().unwrap();
    let sender = 42;
    host.positions.insert(sender, [0.0, 20.0, 0.0]);
    for _ in 0..6 {
        host.handle_message(
            sender,
            Msg::Died { cause: DEATH_FALL, at: [0.0, 21.0, 0.0], yaw: 0.0, stacks: vec![(0, 2, 1, 0)], killer: None },
        );
    }
    let lines = Net::count(&host.local_events, |e| matches!(e, NetEvent::System { .. }));
    let items = Net::count(&host.local_events, |e| matches!(e, NetEvent::Corpse(_)));
    assert_eq!(lines, 3, "olum satiri seli sinirlanmali");
    assert_eq!(items, 5, "satir sustugunda ceset yine dogmali (5 birden)");
}

#[test]
fn host_shutdown_reaches_client_immediately() {
    let mut net = pair();
    net.host.shutdown("Host oyunu kapatti");
    let mut got = None;
    for _ in 0..500 {
        for e in net.clients[0].tick_events(Vec::new).unwrap() {
            if let NetEvent::Disconnected { reason } = e {
                got = Some(reason);
            }
        }
        if got.is_some() {
            break;
        }
        thread::sleep(Duration::from_millis(2));
    }
    assert_eq!(got.as_deref(), Some("Host oyunu kapatti"));
    // Sonraki tick hata doner (eski yol da boyle kopar)
    assert_eq!(net.clients[0].tick_events(Vec::new).unwrap_err(), "Host oyunu kapatti");
    // Kapanmis host bir sey gondermez / patlamaz
    assert!(net.host.tick_events(Vec::new).unwrap().is_empty());
    assert!(net.host.spawn_item(3, 1, [0.0; 3], [0.0; 3], 0.0).is_none());
}

#[test]
fn kicked_client_gets_reason() {
    let mut net = pair();
    let ali = net.clients[0].local_id();
    net.host.kick(ali, "Atildin");
    let (mut got, mut err) = (None, None);
    for _ in 0..500 {
        net.host.tick_events(Vec::new).unwrap();
        // Once Disconnected olayi, sonraki tick hata
        match net.clients[0].tick_events(Vec::new) {
            Ok(events) => {
                for e in events {
                    if let NetEvent::Disconnected { reason } = e {
                        got = Some(reason);
                    }
                }
            }
            Err(e) => {
                err = Some(e);
                break;
            }
        }
        thread::sleep(Duration::from_millis(2));
    }
    assert_eq!(got.as_deref(), Some("Atildin"));
    assert_eq!(err.as_deref(), Some("Atildin"));
}

#[test]
fn silent_host_is_detected() {
    let mut net = pair();
    net.clients[0].client.as_mut().unwrap().silence_timeout = Duration::from_millis(300);
    // Host artik tick etmiyor (donmus / kablo cekildi)
    let start = Instant::now();
    let mut got = None;
    while start.elapsed() < Duration::from_secs(5) && got.is_none() {
        for e in net.clients[0].tick_events(Vec::new).unwrap() {
            if let NetEvent::Disconnected { reason } = e {
                got = Some(reason);
            }
        }
        thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(got.as_deref(), Some(LOST_CONNECTION_TEXT));
}

#[test]
fn heartbeat_keeps_idle_connection_alive() {
    let mut net = pair();
    net.clients[0].client.as_mut().unwrap().silence_timeout = Duration::from_millis(1500);
    // Kimse durum gondermiyor: sadece Heartbeat
    let start = Instant::now();
    while start.elapsed() < Duration::from_millis(2500) {
        net.tick_all();
        thread::sleep(Duration::from_millis(5));
    }
    assert!(!net.client_saw(0, |e| matches!(e, NetEvent::Disconnected { .. })));
}

#[test]
fn skin_look_conversion_and_ids_match_game() {
    // Yerel model / envanter onizlemesi (Look::local) ile baskalarinin
    // gordugu (look_from_skin) birebir ayni
    let local = crate::character::Look::local();
    assert_eq!(skin_from_look(&local), SkinData::default());
    assert!(look_from_skin(&skin_from_look(&local)) == local, "Look::local gidip donunce degisti");
    let other = SkinData { skin: [1, 2, 3], hair: [250, 0, 7], eyes: [9, 99, 199], ..SkinData::default() };
    assert_eq!(skin_from_look(&look_from_skin(&other)), other);
    for id in 0..=255u8 {
        assert_eq!(known_item(id), crate::survival::known_item(id), "esya id {id}");
    }
}

/// PvP satirlari (replication_matrix'in devami; olum satiri siniri ayri
/// olsun diye ayri duzenek): vurus hedefe bir kez ulasir, bekleme suresi,
/// uzak / olu hedef reddi, host <-> istemci, olduren adiyla olum satiri, /pvp.
#[test]
fn replication_matrix_pvp() {
    use crate::survival::DeathCause;
    let mut net = group("Serdar", &["Ali", "Veli"], Vec::new(), |_, _| {});
    let ali = net.clients[0].local_id();
    let veli = net.clients[1].local_id();
    // Yeni gelen PvP durumunu Welcome ile ogrenir (varsayilan acik)
    for i in 0..2 {
        assert!(net.client_saw(i, |e| matches!(e, NetEvent::World { pvp: true, .. })));
    }
    let at = |x: f32| PlayerStateData { p: [x, 20.0, 0.0], ..Default::default() };
    net.place_client(0, at(0.0));
    net.place_client(1, at(2.0));
    net.host.send_state(&at(100.0)); // host uzakta
    let hurts = |ev: &[NetEvent], from: u64| Net::count(ev, |e| matches!(e, NetEvent::Hurt { from: f, .. } if *f == from));
    // Isaret: Ali'nin sohbeti herkese, ondan once gonderilenler islenmis olur
    let mut marks = 0;
    let mut mark = |net: &mut Net| {
        marks += 1;
        let text = format!("isaret{marks}");
        net.clients[0].send_chat(&text);
        let line = format!("Ali: {text}");
        net.pump("isaret", |_, _| {}, |net| {
            net.host_saw(|e| *e == NetEvent::Chat(line.clone()))
                && net.client_saw(1, |e| *e == NetEvent::Chat(line.clone()))
        });
    };
    let cooldown = || thread::sleep(Duration::from_millis(ATTACK_COOLDOWN_MS + 100));

    // --- Vurus hedefe BIR kez ulasir (ikincisi bekleme suresinde), itme hedefe dogru
    net.clients[0].attack(veli);
    net.clients[0].attack(veli);
    mark(&mut net);
    assert_eq!(hurts(&net.client_events[1], ali), 1, "bekleme suresi: tek vurus");
    assert!(net.client_saw(1, |e| *e == NetEvent::Hurt { amount: PVP_DAMAGE, from: ali, dir: [1.0, 0.0, 0.0] }));
    assert_eq!(hurts(&net.client_events[0], ali), 0, "saldirana Hurt gitmez");
    assert_eq!(hurts(&net.host_events, ali), 0);

    // --- Uzaktaki hedef (host 100 blok �tede) ve kendine vurus reddedilir
    cooldown();
    net.clients[0].attack(HOST_ID);
    net.clients[0].attack(ali);
    mark(&mut net);
    assert_eq!(hurts(&net.host_events, ali), 0, "uzak hedef vuruldu");
    assert_eq!(hurts(&net.client_events[0], ali), 0, "kendine vurus");

    // --- Olu hedef reddedilir
    cooldown();
    net.place_client(1, PlayerStateData { dead: true, swing_seq: 1, ..at(2.0) });
    net.clients[0].attack(veli);
    mark(&mut net);
    assert_eq!(hurts(&net.client_events[1], ali), 1, "olu hedef vuruldu");
    net.place_client(1, PlayerStateData { swing_seq: 2, ..at(2.0) });

    // --- Host istemciye, istemci host'a vurur (ayni kurallar, ayni kod yolu)
    net.host.send_state(&at(-1.0));
    net.host.attack(ali);
    net.clients[1].attack(HOST_ID);
    net.pump("host <-> istemci vuruslari", |_, _| {}, |net| {
        net.client_saw(0, |e| matches!(e, NetEvent::Hurt { from: HOST_ID, dir, .. } if dir[0] > 0.9))
            && net.host_saw(|e| matches!(e, NetEvent::Hurt { from, dir, .. } if *from == veli && dir[0] < -0.9))
    });

    // --- God modu: god modundaki oyuncu vurulamaz ama vurabilir (PlayerState.god)
    cooldown();
    net.place_client(1, PlayerStateData { god: true, swing_seq: 5, ..at(2.0) });
    net.clients[0].attack(veli); // hedef god modunda
    net.clients[1].attack(ali); // saldiran god modunda
    mark(&mut net);
    assert_eq!(hurts(&net.client_events[1], ali), 1, "god modundaki hedef vuruldu");
    assert_eq!(hurts(&net.client_events[0], veli), 1, "god modundaki oyuncu vurabilmeli");
    net.place_client(1, PlayerStateData { swing_seq: 6, ..at(2.0) });
    // Host god modunda: ona da vurulamaz (ayni kural, host'un kendi durumu)
    net.host.send_state(&PlayerStateData { god: true, ..at(-1.0) });
    net.clients[1].attack(HOST_ID);
    mark(&mut net);
    assert_eq!(hurts(&net.host_events, veli), 1, "god modundaki host vuruldu");
    net.host.send_state(&at(-1.0));

    // --- Olum satiri olduren adiyla; yalanci "katil" kabul edilmez
    cooldown();
    net.clients[0].attack(veli);
    mark(&mut net);
    assert_eq!(hurts(&net.client_events[1], ali), 2);
    net.clients[1].send_died(DeathCause::Player { killer: ali }, [2.0, 21.0, 0.0], 0.0, vec![(0, 3, 4, 0)]);
    let kill = "[Ölüm] Veli, Ali tarafından öldürüldü";
    net.pump("olduren adiyla olum satiri", |_, _| {}, |net| {
        net.host_saw(|e| matches!(e, NetEvent::System { text } if text == kill))
            && (0..2).all(|i| net.client_saw(i, |e| matches!(e, NetEvent::System { text } if text == kill)))
    });
    // Ceset PvP olumunde de kalir
    assert!(net.host_saw(|e| matches!(e, NetEvent::Corpse(c) if c.slots == vec![(0, 3, 4, 0)])));
    // Veli yeniden dogar ve host'u (hic vurmamis) katil gosterir: satir "oldu"
    net.place_client(1, PlayerStateData { swing_seq: 3, ..at(2.0) });
    net.clients[1].send_died(DeathCause::Player { killer: HOST_ID }, [2.0, 21.0, 0.0], 0.0, Vec::new());
    net.pump("yalanci katil", |_, _| {}, |net| {
        net.host_saw(|e| matches!(e, NetEvent::System { text } if text == "[Ölüm] Veli öldü"))
    });
    assert!(!net.host_saw(|e| matches!(e, NetEvent::System { text } if text.contains("Serdar tarafından"))));
    // Host'un kendi PvP olumu (Veli az once vurdu): ayni satir bicimi
    net.host.send_died(DeathCause::Player { killer: veli }, [-1.0, 21.0, 0.0], 0.0, Vec::new());
    net.pump("host'un PvP olumu", |_, _| {}, |net| {
        (0..2).all(|i| net.client_saw(i, |e| matches!(e, NetEvent::System { text } if text == "[Ölüm] Serdar, Veli tarafından öldürüldü")))
    });

    // --- /pvp off: herkese Pvp ve System satiri; sonra vurus reddedilir
    net.host.send_state(&at(-1.0)); // host yeniden canli
    net.place_client(1, PlayerStateData { swing_seq: 4, ..at(2.0) });
    net.host.set_pvp(false, true);
    net.pump("PvP kapali", |_, _| {}, |net| {
        (0..2).all(|i| {
            net.client_saw(i, |e| *e == NetEvent::Pvp { on: false })
                && net.client_saw(i, |e| matches!(e, NetEvent::System { text } if *text == pvp_text(false)))
        }) && net.host_saw(|e| matches!(e, NetEvent::System { text } if *text == pvp_text(false)))
    });
    cooldown();
    net.clients[0].attack(veli);
    mark(&mut net);
    assert_eq!(hurts(&net.client_events[1], ali), 2, "PvP kapaliyken vuruldu");
    // Sonradan gelen PvP kapali ogrenir
    let mut late = MultiplayerSession::join(net.host_addr, "Gec").unwrap();
    let mut late_events = Vec::new();
    for _ in 0..1500 {
        net.tick_all();
        late_events.extend(late.tick_events(Vec::new).unwrap());
        if late_events.iter().any(|e| matches!(e, NetEvent::World { .. })) {
            break;
        }
        thread::sleep(Duration::from_millis(2));
    }
    assert!(late_events.iter().any(|e| matches!(e, NetEvent::World { pvp: false, .. })));
}

/// Sesli sohbet: istemcinin karesi host'a ve diger istemciye ulasir (gercek
/// gonderen numarasiyla), gonderene geri donmez; host'un karesi herkese;
/// bozuk boyutlu kare dagitilmaz.
#[test]
fn voice_forward_reaches_others_not_sender() {
    let mut net = group("Serdar", &["Ali", "Veli"], Vec::new(), |_, _| {});
    let ali = net.clients[0].local_id();
    let frame = |b: u8| {
        let mut f = vec![b; VOICE_FRAME_BYTES];
        f[2] = 10; // gecerli adim numarasi
        f
    };
    // Bozuk kare: send_voice hic gondermez; ham mesaj olarak gonderilse de host atar
    net.clients[0].send_voice(99, vec![0; 10]);
    let bad = encode(&Msg::Voice { id: 0, seq: 98, data: vec![0; VOICE_FRAME_BYTES + 5] });
    net.clients[0].client.as_mut().unwrap().client.send_message(DefaultChannel::Unreliable, bad);
    // Istemci baskasi gibi konusamaz: yazdigi id yok sayilir
    let fake = encode(&Msg::Voice { id: HOST_ID, seq: 1, data: frame(0x11) });
    net.pump(
        "ses dagitimi",
        |h, c| {
            c[0].client.as_mut().unwrap().client.send_message(DefaultChannel::Unreliable, fake.clone());
            h.send_voice(7, frame(0x22));
        },
        |net| {
            net.host_saw(|e| matches!(e, NetEvent::Voice { id, seq: 1, data } if *id == ali && data[5] == 0x11))
                && net.client_saw(1, |e| matches!(e, NetEvent::Voice { id, seq: 1, data } if *id == ali && data[5] == 0x11))
                && (0..2).all(|i| net.client_saw(i, |e| matches!(e, NetEvent::Voice { id: HOST_ID, seq: 7, data } if data[5] == 0x22)))
        },
    );
    assert!(!net.client_saw(0, |e| matches!(e, NetEvent::Voice { id, .. } if *id == ali)), "gonderene geri dondu");
    assert!(
        !net.client_saw(1, |e| matches!(e, NetEvent::Voice { id: HOST_ID, data, .. } if data[5] == 0x11)),
        "istemci host gibi konustu"
    );
    let bad_seen = |e: &NetEvent| matches!(e, NetEvent::Voice { seq: 98 | 99, .. });
    assert!(!net.host_saw(bad_seen) && !net.client_saw(1, bad_seen), "bozuk kare dagitildi");
}

/// Atilan esyanin toplama gecikmesi aga tasinir ve kirpilir
#[test]
fn item_pickup_delay_is_networked_and_clamped() {
    let mut net = pair();
    net.place_client(0, PlayerStateData { p: [0.0, 20.0, 0.0], ..Default::default() });
    let near = [1.0, 21.0, 1.0];
    net.clients[0].spawn_item(3, 1, near, [0.0; 3], 1.5);
    net.clients[0].spawn_item(4, 1, near, [0.0; 3], 99.0);
    net.clients[0].spawn_item(5, 1, near, [0.0; 3], f32::NAN);
    net.pump("gecikmeli esyalar", |_, _| {}, |net| {
        [3u8, 4, 5].iter().all(|&k| net.client_saw(0, |e| matches!(e, NetEvent::ItemSpawn { id, .. } if *id == k)))
    });
    let delay_of = |k: u8| {
        net.client_events[0].iter().find_map(|e| match e {
            NetEvent::ItemSpawn { id, delay, .. } if *id == k => Some(*delay),
            _ => None,
        })
    };
    assert_eq!(delay_of(3), Some(1.5));
    assert_eq!(delay_of(4), Some(MAX_PICKUP_DELAY));
    assert_eq!(delay_of(5), Some(MIN_PICKUP_DELAY));
    assert!(net.host_saw(|e| matches!(e, NetEvent::ItemSpawn { id: 3, delay, .. } if *delay == 1.5)));
}

#[test]
fn replication_mobs_snapshot_and_attack() {
    let mut net = group("Serdar", &["Ali", "Veli"], Vec::new(), |_, _| {});
    let ali = net.clients[0].local_id();
    let veli = net.clients[1].local_id();
    let at = |x: f32| PlayerStateData { p: [x, 20.0, 0.0], ..Default::default() };
    net.place_client(0, at(0.0));
    net.place_client(1, at(500.0));
    // Her istemciye sadece kendi yakinindakiler; bozuk kayit hic gitmez
    let cow = MobSnap { id: 1, kind: MOB_COW, p: [3.0, 20.0, 0.0], yaw: 0.25, flags: 0 };
    let sheep = MobSnap { id: 2, kind: MOB_SHEEP, p: [480.0, 20.0, 0.0], yaw: 0.0, flags: MOB_FLAG_HURT };
    let bad = MobSnap { id: 3, p: [f32::NAN, 0.0, 0.0], ..cow };
    let has = |e: &NetEvent, want: &MobSnap| matches!(e, NetEvent::Mobs(l) if l.len() == 1 && l[0] == *want);
    net.pump(
        "hayvan listesi",
        |h, _| h.send_mobs(&[cow, sheep, bad]),
        |net| net.client_saw(0, |e| has(e, &cow)) && net.client_saw(1, |e| has(e, &sheep)),
    );
    assert!(!net.client_saw(0, |e| matches!(e, NetEvent::Mobs(l) if l.iter().any(|m| m.id != 1))));
    assert!(!net.client_saw(1, |e| matches!(e, NetEvent::Mobs(l) if l.iter().any(|m| m.id != 2))));
    // Vurus host'a BIR kez ulasir (ikincisi bekleme suresinde); host kendi
    // vurusunu yerelde uygular (aga gitmez)
    net.clients[0].attack_mob(1);
    net.clients[0].attack_mob(1);
    net.host.attack_mob(1);
    net.pump("hayvan vurusu", |_, _| {}, |net| {
        net.host_saw(|e| *e == NetEvent::MobAttacked { attacker: ali, id: 1 })
    });
    // Isaret: Ali'nin sohbeti geldiyse ondan onceki her sey islendi
    net.clients[0].send_chat("isaret");
    net.pump("isaret", |_, _| {}, |net| net.host_saw(|e| *e == NetEvent::Chat("Ali: isaret".to_string())));
    let attacks = Net::count(&net.host_events, |e| matches!(e, NetEvent::MobAttacked { .. }));
    assert_eq!(attacks, 1, "bekleme suresi: tek vurus");
    // Olu oyuncunun vurusu reddedilir
    thread::sleep(Duration::from_millis(ATTACK_COOLDOWN_MS + 100));
    net.place_client(1, PlayerStateData { dead: true, ..at(500.0) });
    net.clients[1].attack_mob(2);
    net.clients[1].send_chat("isaret2");
    net.pump("isaret2", |_, _| {}, |net| net.host_saw(|e| *e == NetEvent::Chat("Veli: isaret2".to_string())));
    assert!(!net.host_saw(|e| matches!(e, NetEvent::MobAttacked { attacker, .. } if *attacker == veli)));
}
