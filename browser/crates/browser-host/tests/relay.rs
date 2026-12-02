//! The real binary between a fake browser (its stdin/stdout) and a fake
//! vault socket: hello, `up`, the vault module's lines both ways, `down`
//! when the vault goes, the exit when the browser closes the port.

use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::net::UnixListener;
use std::process::{Command, Stdio};

use serde_json::Value;

fn frame(msg: &str) -> Vec<u8> {
    let mut v = (msg.len() as u32).to_ne_bytes().to_vec();
    v.extend_from_slice(msg.as_bytes());
    v
}

/// The next message of the relay (the theme module's own come any time).
fn next(r: &mut impl Read) -> Value {
    loop {
        let m = raw(r);
        if m["module"] != "theme" {
            return m;
        }
    }
}

fn raw(r: &mut impl Read) -> Value {
    let mut len = [0u8; 4];
    r.read_exact(&mut len).unwrap();
    let mut buf = vec![0; u32::from_ne_bytes(len) as usize];
    r.read_exact(&mut buf).unwrap();
    serde_json::from_slice(&buf).unwrap()
}

#[test]
fn relays_the_vault_module_both_ways() {
    let t = tempfile::tempdir().unwrap();
    let base = t.path().join("s");
    let vault = UnixListener::bind(t.path().join("s-vault")).unwrap();
    let mut host = Command::new(env!("CARGO_BIN_EXE_spectra-browser-host"))
        .arg("/nix/store/x/spectra_browser.json")
        .arg("browser@spectra-org.github.io")
        .env("SPECTRA_SOCKET", &base)
        .env("XDG_STATE_HOME", t.path())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut out = host.stdout.take().unwrap();
    let mut inp = host.stdin.take().unwrap();

    let hello = next(&mut out);
    assert_eq!(
        (hello["module"].as_str(), hello["version"].as_u64()),
        (Some("core"), Some(1))
    );
    assert_eq!(hello["modules"], serde_json::json!(["vault", "theme"]));

    let (conn, _) = vault.accept().unwrap();
    let mut lines = BufReader::new(conn.try_clone().unwrap()).lines();
    assert_eq!(
        lines.next().unwrap().unwrap(),
        r#"{"type":"hello","client":"browser","addon":"browser@spectra-org.github.io"}"#,
        "the add-on the browser started it for, for the vault's log"
    );
    assert_eq!(next(&mut out)["type"], "up");

    inp.write_all(&frame(r#"{"module":"core","type":"hello","version":1}"#))
        .unwrap();
    inp.write_all(&frame(
        r#"{"module":"vault","type":"browser_blur","tab":1,"frame":0,"field":"f"}"#,
    ))
    .unwrap();
    inp.write_all(&frame(r#"{"module":"elsewhere","type":"x"}"#))
        .unwrap();
    assert_eq!(
        next(&mut out)["type"],
        "hello",
        "the host answers the core hello"
    );
    let line: Value = serde_json::from_str(&lines.next().unwrap().unwrap()).unwrap();
    assert_eq!(line["type"], "browser_blur");
    assert!(line.get("module").is_none());

    let mut w = conn;
    w.write_all(b"{\"type\":\"browser_fill\",\"req\":2,\"tab\":1,\"frame\":0,\"field\":\"f\",\"origin\":\"https://x.org\"}\n").unwrap();
    let fill = next(&mut out);
    assert_eq!(
        (fill["module"].as_str(), fill["type"].as_str()),
        (Some("vault"), Some("browser_fill"))
    );

    drop(w);
    drop(lines);
    assert_eq!(next(&mut out)["type"], "down");

    drop(inp);
    let status = host.wait().unwrap();
    assert!(status.success(), "ends when the browser closes the port");
}

/// The theme module: the toolbar icon theming rendered, sent at start and
/// after a change; `null` once it is gone.
#[test]
fn sends_the_themed_icon() {
    let t = tempfile::tempdir().unwrap();
    let apps = t
        .path()
        .join("spectra/theming/share/icons/hicolor/scalable/apps");
    std::fs::create_dir_all(&apps).unwrap();
    std::fs::write(apps.join("spectra-browser.svg"), "<svg>one</svg>").unwrap();
    let mut host = Command::new(env!("CARGO_BIN_EXE_spectra-browser-host"))
        .env("SPECTRA_SOCKET", t.path().join("s"))
        .env("XDG_STATE_HOME", t.path())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut out = host.stdout.take().unwrap();
    let mut theme = || loop {
        let m = raw(&mut out);
        if m["module"] == "theme" {
            return m;
        }
    };
    let m = theme();
    assert_eq!(
        (m["type"].as_str(), m["svg"].as_str()),
        (Some("icon"), Some("<svg>one</svg>"))
    );
    std::fs::remove_file(apps.join("spectra-browser.svg")).unwrap();
    assert_eq!(theme()["svg"], Value::Null, "gone: the packaged icon");
    drop(host.stdin.take());
    host.wait().unwrap();
}
