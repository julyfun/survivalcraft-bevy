mod replay;
use quinn::{ClientConfig, Endpoint, ServerConfig, rustls::pki_types::PrivatePkcs8KeyDer};
use replay::{Pipes, Trace};
use std::{
    io::{self, Write},
    sync::Arc,
    time::Duration,
};
use tokio::{
    io::AsyncReadExt,
    net::{TcpListener, TcpStream},
};

// The isolated link reflects packets addressed to the other end of this /30.
const LOCAL: &str = "10.0.0.1:4040";
const REMOTE: &str = "10.0.0.2:4040";

async fn tcp() -> Pipes {
    let listener = TcpListener::bind(LOCAL).await.unwrap();
    let (a, b) = tokio::join!(listener.accept(), TcpStream::connect(REMOTE));
    let (server, client) = (a.unwrap().0, b.unwrap());
    server.set_nodelay(true).unwrap();
    client.set_nodelay(true).unwrap();
    let (sr, sw) = server.into_split();
    let (cr, cw) = client.into_split();
    Pipes {
        input: (Box::new(cw), Box::new(sr)),
        play: (Box::new(sw), Box::new(cr)),
        terrain: None,
        datagrams: None,
    }
}

async fn quic(mode: &str) -> Pipes {
    let identity = rcgen::generate_simple_self_signed(vec!["localhost".into()]).unwrap();
    let key = PrivatePkcs8KeyDer::from(identity.signing_key.serialize_der());
    let cert = identity.cert.der().clone();
    let mut roots = quinn::rustls::RootCertStore::empty();
    roots.add(cert.clone()).unwrap();
    let config = ServerConfig::with_single_cert(vec![cert], key.into()).unwrap();
    let server = Endpoint::server(config, LOCAL.parse().unwrap()).unwrap();
    let mut client = Endpoint::client("10.0.0.1:0".parse().unwrap()).unwrap();
    client
        .set_default_client_config(ClientConfig::with_root_certificates(Arc::new(roots)).unwrap());
    let (s, c) = tokio::join!(
        async { server.accept().await.unwrap().await.unwrap() },
        client
            .connect(REMOTE.parse().unwrap(), "localhost")
            .unwrap()
    );
    let client = c.unwrap();
    let (mut sw, sr) = s.open_bi().await.unwrap();
    sw.write_all(&[0]).await.unwrap();
    let (cw, mut cr) = client.accept_bi().await.unwrap();
    assert_eq!(cr.read_u8().await.unwrap(), 0);
    let mut pipes = Pipes {
        input: (Box::new(cw), Box::new(sr)),
        play: (Box::new(sw), Box::new(cr)),
        terrain: None,
        datagrams: None,
    };
    if mode != "single" {
        let mut tx = s.open_uni().await.unwrap();
        tx.set_priority(-1).unwrap();
        tx.write_all(&[0]).await.unwrap();
        let mut rx = client.accept_uni().await.unwrap();
        assert_eq!(rx.read_u8().await.unwrap(), 0);
        pipes.terrain = Some((Box::new(tx), Box::new(rx)));
    }
    if mode == "datagram" {
        pipes.datagrams = Some((s, client));
    }
    pipes
}

#[tokio::main(flavor = "current_thread")]
async fn main() {
    let mut args = std::env::args().skip(1);
    let mode = args.next().unwrap();
    let trace = Trace::load(&std::fs::read(args.next().unwrap()).unwrap());
    let stride: usize = args.next().unwrap().parse().unwrap();
    let budget: u32 = args.next().unwrap().parse().unwrap();
    assert!(stride > 0);
    let pipes = match mode.as_str() {
        "tcp" => tcp().await,
        "single" | "dual" | "datagram" => quic(&mode).await,
        _ => panic!("expected tcp, single, dual or datagram"),
    };
    tokio::time::sleep(Duration::from_millis(300)).await;
    println!("ready");
    io::stdout().flush().unwrap();
    let mut line = String::new();
    assert_ne!(io::stdin().read_line(&mut line).unwrap(), 0);
    let result = replay::run(pipes, trace, stride, budget).await;
    println!("{result}");
    io::stdout().flush().unwrap();
    io::stdin().read_line(&mut line).unwrap();
}
