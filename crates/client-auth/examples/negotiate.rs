//! Kerberos denemesi: `cargo run -p client-auth --example negotiate -- HTTP/sunucu.sirket.local`
//!
//! Hiçbir yere istek göndermez; yalnızca mevcut oturumla token üretilip üretilemediğini söyler.

use client_auth::{NegotiateProvider, NegotiateTarget, SystemNegotiate, authorization_value};

fn main() {
    let Some(spn) = std::env::args().nth(1) else {
        eprintln!("Kullanım: negotiate HTTP/<host>");
        std::process::exit(2);
    };
    let target = NegotiateTarget {
        spn,
        delegate: false,
        channel_binding: None,
    };
    let result = SystemNegotiate
        .start(&target)
        .and_then(|mut context| context.step(None))
        .and_then(|token| authorization_value(&token, &target.spn).map(|_| token.len()));
    match result {
        Ok(size) => println!("Kerberos token'ı üretildi ({size} bayt): {}", target.spn),
        Err(error) => {
            eprintln!("{error}");
            std::process::exit(1);
        }
    }
}
