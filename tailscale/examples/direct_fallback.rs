//! A route's fallback gates as they serve while the route is down, for the namespace proof
//! (`tests/egress-run-namespace.sh`): `direct_fallback <socks5 port> <http port>` serves the
//! worker's own direct proxy, with the policy the worker dials with, on both loopback ports.

use tailscale::egress::direct;
use tokio::net::TcpListener;

#[tokio::main(flavor = "current_thread")]
async fn main() {
    let ports: Vec<u16> = std::env::args()
        .skip(1)
        .map(|port| port.parse().expect("a port"))
        .collect();
    let [socks5, http] = ports[..] else {
        panic!("usage: direct_fallback <socks5 port> <http port>");
    };
    let socks5 = TcpListener::bind(("127.0.0.1", socks5)).await.unwrap();
    let http = TcpListener::bind(("127.0.0.1", http)).await.unwrap();
    println!("ready");
    tokio::spawn(async move {
        loop {
            let (client, _) = socks5.accept().await.unwrap();
            tokio::spawn(direct::socks5(client, direct::PUBLIC));
        }
    });
    loop {
        let (client, _) = http.accept().await.unwrap();
        tokio::spawn(direct::http(client, direct::PUBLIC));
    }
}
