//! A stand-in for spectra-vault and a login page, for the headless check
//! (tools/browser-ext/test.sh): `fake_vault <vault socket> [autofocus]`. Serves the
//! page on 127.0.0.1 (prints `PORT <n>`), answers the extension's
//! user-name focus report with a fill of alice / pw-test, and prints what
//! comes back (`FILLED …`, `SUBMIT …`); exits 0 after the caught sign-in.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::os::unix::net::UnixListener;

use serde_json::{Value, json};

const PAGE: &str = r#"<!doctype html><title>Sign in</title>
<form id="f" action="/done" method="post">
<input id="u" name="username" autocomplete="username">
<input id="p" type="password" name="password" autocomplete="current-password">
<button type="submit">Sign in</button></form>
<script>
const u = document.getElementById("u"), p = document.getElementById("p");
setTimeout(() => u.focus(), 3000);
p.addEventListener("input", () => setTimeout(() => document.getElementById("f").requestSubmit(), 300));
</script>"#;

/// Shaped like Authelia's sign-in: the user name field autofocused while
/// the page loads, before the extension's content script runs.
const AUTOFOCUS: &str = r#"<!doctype html><title>Login - Authelia</title>
<form id="f" action="/done" method="post"><div class="MuiFormControl-root">
<input id="username-textfield" name="username" type="text" autocomplete="username" autofocus></div>
<div class="MuiFormControl-root"><input id="password-textfield" name="password" type="password" autocomplete="current-password"></div>
<button type="submit">Sign in</button></form>
<script>
const p = document.getElementById("password-textfield");
p.addEventListener("input", () => setTimeout(() => document.getElementById("f").requestSubmit(), 300));
</script>"#;

fn serve(http: TcpListener, page: &'static str) {
    for c in http.incoming().flatten() {
        std::thread::spawn(move || {
            let mut c = c;
            let mut buf = [0u8; 4096];
            let n = c.read(&mut buf).unwrap_or(0);
            let req = String::from_utf8_lossy(&buf[..n]);
            let body = if req.starts_with("GET / ") {
                page
            } else {
                "done"
            };
            let _ = write!(
                c,
                "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
        });
    }
}

fn main() {
    let socket = std::env::args().nth(1).expect("the vault socket path");
    let http = TcpListener::bind("127.0.0.1:0").unwrap();
    println!("PORT {}", http.local_addr().unwrap().port());
    let page = match std::env::args().nth(2).as_deref() {
        Some("autofocus") => AUTOFOCUS,
        _ => PAGE,
    };
    std::thread::spawn(move || serve(http, page));
    let _ = std::fs::remove_file(&socket);
    let vault = UnixListener::bind(&socket).unwrap();
    loop {
        let (conn, _) = vault.accept().unwrap();
        let mut w = conn.try_clone().unwrap();
        let _ = w.write_all(b"{\"type\":\"hello\",\"version\":1,\"pid\":1}\n");
        for line in BufReader::new(conn).lines() {
            let Ok(line) = line else { break };
            let m: Value = serde_json::from_str(&line).unwrap_or_default();
            match m["type"].as_str() {
                Some("hello") => println!("HELLO {} addon={}", m["client"], m["addon"]),
                Some("browser_focus") => {
                    println!("FOCUS kind={} origin={}", m["kind"], m["origin"]);
                    if m["kind"] == "username" {
                        let fill = json!({
                            "type": "browser_fill", "req": 1,
                            "tab": m["tab"], "frame": m["frame"], "field": m["field"],
                            "origin": m["origin"], "username": "alice", "password": "pw-test",
                        });
                        let _ = w.write_all(format!("{fill}\n").as_bytes());
                    }
                }
                Some("browser_filled") => println!("FILLED ok={} error={}", m["ok"], m["error"]),
                Some("browser_submit") => {
                    println!(
                        "SUBMIT username={} password={}",
                        m["username"], m["password"]
                    );
                    std::process::exit(0);
                }
                Some(t) => println!("OTHER {t}"),
                None => {}
            }
            let _ = std::io::stdout().flush();
        }
    }
}
