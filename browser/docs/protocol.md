# Browser extension protocol (v1)

## Extension ↔ `spectra-browser-host`
WebExtension native messaging (stdio; each message a 32-bit native-endian
length, then UTF-8 JSON; at most 1 MB). Host name `spectra_browser`, the
extension id `browser@spectra-org.github.io` (the manifest's `allowed_extensions`).
Every message is an object with `module` and `type`.

- `core` (the link itself):
  - host → extension at start: `{"module":"core","type":"hello","version":1,"host":"0.1.0","modules":["vault","theme"]}`
  - extension → host on each new port: `{"module":"core","type":"hello","version":1}`;
    the host answers its hello, or `{"module":"core","type":"error","error":"version","version":1}`
    when it speaks another version.
- Any other module: the host routes it to that module's service with
  `module` taken out, and the service's lines back with `module` added.
  `{"module":m,"type":"up"|"down"}`: the service is reachable or not
  (tried again every 2 s). A module the host has no route for is dropped.
- `theme` (the host's own, no service; host → extension only): `{"module":"theme","type":"icon","svg":"<svg …>"|null}` at start and on every change of spectra-theming's `spectra-browser.svg` (`$XDG_STATE_HOME/spectra/theming/share/icons/hicolor/scalable/apps/`, polled every 2 s, a plain file under 64 KiB); `null`: none, the extension shows its packaged icon (decision 124).

A change a peer of another version could misread bumps `version`.

## `vault` ↔ spectra-vault (client `browser`)
The host connects to the vault socket (`<SPECTRA_SOCKET>-vault`, else
`$XDG_RUNTIME_DIR/spectra-vault.sock`) and says
`{"type":"hello","client":"browser","addon":"<extension id>"}` (`addon`: the
id the browser started the host for, for the vault's log only). The vault takes the browser to be the
socket peer's parent process. It sends `hello` (version 1), never `state`.
Types: `crates/vault-core/src/browser.rs`.

Extension → vault (`tab`, `frame` from the browser; `field` a random token
per element; `origin`, `path` from the frame's URL as the browser gives it):
- `browser_focus {tab, frame, field, origin, path, kind}`: a login field got
  the focus; `kind` `username` | `password` | `new_password` | `code`.
- `browser_blur {tab, frame, field}`
- `browser_submit {tab, frame, origin, path, username, password}`: a
  submitted sign-in (form submit, Enter, the submit button).
- `browser_filled {req, ok, error}`: the answer to `browser_fill`.

Vault → extension:
- `browser_fill {req, tab, frame, field, origin, username?, password?, code?, submit}`:
  fill the field (the other half of a login into its neighbour) only if
  the tab is active in the focused window, the frame still has `origin`
  and `field` still has the focus there.

Anything else from a `browser` client is refused.
