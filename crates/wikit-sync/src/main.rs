use wikit_sync::{Store, provision, router};
#[tokio::main]
async fn main() {
    let db = Store::open(std::env::var("WIKIT_SYNC_DB").unwrap_or_else(|_| "sync.sqlite".into()))
        .expect("open database");
    match std::env::args().nth(1).as_deref() {
        Some("create") => {
            let label = std::env::args().nth(2).expect("create LABEL");
            println!(
                "{}",
                db.tx(move |t| provision(t, &label, i64::MAX, 16 * 1024 * 1024))
                    .await
                    .expect("create account")
            );
        }
        Some("serve") => {
            let addr = std::env::var("WIKIT_SYNC_BIND").unwrap_or_else(|_| "127.0.0.1:8890".into());
            let sock = tokio::net::TcpListener::bind(addr).await.expect("listen");
            axum::serve(sock, router(db)).await.expect("serve");
        }
        _ => {
            eprintln!("wikit-sync create LABEL | serve");
            std::process::exit(2)
        }
    }
}
