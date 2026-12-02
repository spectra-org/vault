//! `spectra-browser-host`: the Spectra browser extension's
//! native-messaging host. The browser starts it (argv: the manifest path
//! and the extension id, named in its vault hello) and talks over stdin/stdout; it relays
//! the vault module's messages to the vault service as client "browser".
//! The vault service, not the host, decides and enforces what may happen.
//! It also sends the toolbar icon in Spectra's colours (`theme`).

mod frame;
mod relay;
mod route;
mod theme;

use std::sync::{Arc, Mutex};

use relay::{Link, Out};

fn vault_socket() -> Option<std::path::PathBuf> {
    spectra_servicekit::paths::beside_spectra_socket(
        &spectra_servicekit::env::env,
        "-vault",
        "spectra-vault.sock",
    )
}

/// The hello on the vault socket; `addon`: the extension id the browser
/// started the host for (argv), so the vault's log names an old add-on.
fn vault_hello(addon: Option<&str>) -> String {
    match addon {
        Some(a) => format!(
            "{{\"type\":\"hello\",\"client\":\"browser\",\"addon\":{}}}\n",
            serde_json::Value::from(a)
        ),
        None => "{\"type\":\"hello\",\"client\":\"browser\"}\n".into(),
    }
}

fn main() {
    let out: Out = Arc::new(Mutex::new(Box::new(std::io::stdout())));
    relay::send(&out, &route::hello());
    if let Some(icon) = theme::icon_path(&spectra_servicekit::env::env) {
        let out = out.clone();
        std::thread::spawn(move || theme::run(icon, out));
    }
    let mut links = Vec::new();
    match vault_socket() {
        Some(socket) => links.push(Arc::new(Link {
            module: "vault",
            socket,
            hello: vault_hello(std::env::args().nth(2).as_deref()),
            conn: Mutex::new(None),
        })),
        None => eprintln!("spectra-browser-host: no XDG_RUNTIME_DIR: the vault can't be reached"),
    }
    for l in &links {
        let first = l.connect(&out);
        let (l, out) = (l.clone(), out.clone());
        std::thread::spawn(move || l.run(out, first));
    }
    relay::from_browser(&mut std::io::stdin().lock(), &links, &out);
}
