//! New Dawn relay / bulusma sunucusu (CGNAT arkasindaki oyuncular icin).
//!
//! Herkesin ulasabildigi (public IP'li) bir makinede calistir: ucretsiz bir VPS
//! ya da internet saglayicisi CGNAT kullanmayan bir bilgisayar.
//!
//! Kullanim:  new_dawn_relay [--bind 0.0.0.0:5100]
//! Sunucunun guvenlik duvarinda / bulut panelinde UDP 5100 acik olmali.
#[path = "../relay_proto.rs"]
mod relay_proto;
#[path = "../relay_server.rs"]
mod relay_server;

use std::net::{SocketAddr, UdpSocket};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().collect();
    let bind = args
        .iter()
        .position(|a| a == "--bind")
        .and_then(|i| args.get(i + 1))
        .cloned()
        .unwrap_or_else(|| format!("0.0.0.0:{}", relay_proto::DEFAULT_RELAY_PORT));
    let bind: SocketAddr = bind.parse()?;
    let socket = UdpSocket::bind(bind)?;
    println!("New Dawn relay calisiyor: UDP {}", bind);
    println!(
        "Oyuncular ayarlar.txt'ye su satiri yazar: relay_server=<BU_MAKINENIN_IP'SI>:{}",
        bind.port()
    );
    println!("Bulut sunucusundaysan panelden UDP {} portunu ac. Durdurmak icin CTRL+C.", bind.port());
    relay_server::serve(socket)?;
    Ok(())
}
