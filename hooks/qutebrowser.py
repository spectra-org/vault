# Spectra vault (105): tells the vault the page origin of qutebrowser's
# focused window, which its accessibility tree does not say. Sourced at the
# end of your config.py. While a window of this qutebrowser has the focus,
# $XDG_RUNTIME_DIR/spectra-vault/qutebrowser/<pid> holds its current tab's
# origin (scheme://host[:port]; never a path, a title or history); the file
# goes when no window has the focus, the page is no web page, or on quit.
# It also fills: `<pid>.sock` beside it (user only) takes one JSON line per
# request (origin, user name, password or code, submit) and sets the values
# in the focused field and the other half of its login, only when the
# focused window's current tab has that origin; nothing is typed, logged or
# kept. Driven by qutebrowser's own signals (the focus, the current tab's
# address, a tab switch, quit); it writes only changes.
import json
import os
import sys
import types

from qutebrowser.qt.core import QObject, Qt, QTimer, pyqtSignal
from qutebrowser.qt.network import QLocalServer
from qutebrowser.qt.widgets import QApplication

_STATE = "spectra_vault_qutebrowser"
_DEBUG = os.environ.get("SPECTRA_VAULT_DEBUG") == "1"
# A request line, at most.
_MAX = 64 * 1024
# How long a fill waits for a qutebrowser window to have the focus again.
_WAIT_MS = 1500

# The fill, in qutebrowser's own JavaScript world (the page's scripts can't
# see the code; they see the values set, as with typing). Like the browser
# extension's fill: the focused field and the other half of its login.
_FILL_JS = """(() => {
  const m = %s;
  if (location.origin !== m.origin) return "the page's origin changed";
  let el = document.activeElement;
  while (el && el.shadowRoot && el.shadowRoot.activeElement) el = el.shadowRoot.activeElement;
  if (!el || el.tagName !== "INPUT") return "no field has the focus";
  const set = (f, v) => {
    f.focus();
    f.value = v;
    f.dispatchEvent(new Event("input", { bubbles: true, composed: true }));
    f.dispatchEvent(new Event("change", { bubbles: true }));
  };
  const visible = (f) => f.type !== "hidden" && f.offsetParent !== null && !f.disabled;
  const scope = el.form || el.closest("form") || document;
  const inputs = [...scope.querySelectorAll("input")].filter(visible);
  const i = inputs.indexOf(el);
  const textish = (f) => ["text", "email", "tel", ""].includes((f.getAttribute("type") || "").toLowerCase());
  if (m.code != null) set(el, m.code);
  else if (el.type === "password") {
    if (m.password != null) set(el, m.password);
    const u = m.username != null && inputs.slice(0, i).reverse().find(textish);
    if (u && !u.value) set(u, m.username);
    el.focus();
  } else {
    if (m.username != null) set(el, m.username);
    const p = m.password != null && inputs.slice(i + 1).find((f) => f.type === "password");
    if (p) set(p, m.password);
  }
  if (m.submit) {
    const form = el.form || el.closest("form");
    if (form && form.requestSubmit) form.requestSubmit();
  }
  return "ok";
})()"""


def _path():
    run = os.environ.get("XDG_RUNTIME_DIR")
    if not run:
        return None
    return os.path.join(run, "spectra-vault", "qutebrowser", str(os.getpid()))


def _origin():
    """The focused window's current tab's origin, or None."""
    tabbed = getattr(QApplication.activeWindow(), "tabbed_browser", None)
    tab = tabbed.widget.currentWidget() if tabbed is not None else None
    if tab is None:
        return None
    url = tab.url()
    if not url.isValid() or url.scheme() not in ("http", "https"):
        return None
    host = url.host()
    if not host:
        return None
    if ":" in host:
        host = f"[{host}]"
    port = url.port()
    return f"{url.scheme()}://{host}" + (f":{port}" if port > 0 else "")


class _Bridge(QObject):
    # config.py is read before the app exists: a queued call runs `start`
    # once the event loop does.
    ready = pyqtSignal()

    def __init__(self):
        super().__init__()
        self.path = _path()
        self.shown = None
        self.pending = None  # a fill waiting for the focus: (connection, request)
        self.server = None
        self.ready.connect(self.start, Qt.ConnectionType.QueuedConnection)
        self.ready.emit()

    def start(self):
        app = QApplication.instance()
        # A focus change is settled only after its signal: look right after.
        later = lambda *_: QTimer.singleShot(0, self.sync)  # noqa: E731
        app.focusWindowChanged.connect(later)
        app.applicationStateChanged.connect(later)
        app.focusChanged.connect(later)
        app.aboutToQuit.connect(self.clear)
        app.aboutToQuit.connect(self.close_fills)
        self.sync()
        self.listen()

    def listen(self):
        """The fill socket `<pid>.sock` beside the origin file (user only)."""
        if self.path is None:
            return
        sock = f"{self.path}.sock"
        try:
            os.makedirs(os.path.dirname(sock), mode=0o700, exist_ok=True)
            os.chmod(os.path.dirname(sock), 0o700)
        except OSError as e:
            print(f"spectra vault: {e}", file=sys.stderr)
            return
        QLocalServer.removeServer(sock)
        self.server = QLocalServer(self)
        self.server.setSocketOptions(QLocalServer.SocketOption.UserAccessOption)
        self.server.newConnection.connect(self.accept)
        if not self.server.listen(sock):
            print(f"spectra vault: no fill socket: {self.server.errorString()}", file=sys.stderr)
            self.server = None

    def close_fills(self):
        if self.server is not None:
            self.server.close()

    def accept(self):
        while (conn := self.server.nextPendingConnection()) is not None:
            conn.setParent(self)
            buf = bytearray()

            def read(conn=conn, buf=buf):
                buf += bytes(conn.readAll())
                if len(buf) > _MAX:
                    conn.abort()
                elif b"\n" in buf:
                    conn.readyRead.disconnect()
                    line = bytes(buf.split(b"\n", 1)[0])
                    buf[:] = b"\0" * len(buf)
                    self.fill(conn, line)

            conn.readyRead.connect(read)
            conn.disconnected.connect(conn.deleteLater)

    def fill(self, conn, line):
        """One fill request: into the focused field of the focused window's
        current tab, only when that tab's origin is the request's."""

        def answer(error):
            self.reply(conn, error)

        try:
            req = json.loads(line)
        except ValueError:
            return answer("not a request")
        del line
        if not isinstance(req, dict) or not all(
            req.get(k) is None or isinstance(req.get(k), str) for k in ("username", "password", "code")
        ):
            return answer("not a request")
        if not isinstance(req.get("origin"), str):
            return answer("not a request")
        if _origin() is None and self.pending is None:
            # The bubble may still hold the keyboard: once a window has the
            # focus again (`sync`), or not at all.
            self.pending = (conn, req)
            QTimer.singleShot(_WAIT_MS, self.expire)
            return None
        self.run_fill(conn, req, answer)

    def expire(self):
        pending, self.pending = self.pending, None
        if pending is not None:
            conn, req = pending
            req.clear()
            self.reply(conn, "no qutebrowser window has the focus")

    def reply(self, conn, error):
        if _DEBUG:
            print(f"spectra vault: fill: {error or 'ok'}", file=sys.stderr)
        conn.write((json.dumps({"ok": not error, "error": error or ""}) + "\n").encode())
        conn.flush()
        conn.disconnectFromServer()

    def run_fill(self, conn, req, answer=None):
        answer = answer or (lambda error: self.reply(conn, error))
        if req["origin"] != _origin():
            req.clear()
            return answer("another page has the focus")
        tabbed = getattr(QApplication.activeWindow(), "tabbed_browser", None)
        tab = tabbed.widget.currentWidget() if tabbed is not None else None
        if tab is None:
            return answer("no tab")
        js = _FILL_JS % json.dumps(
            {
                "origin": req["origin"],
                "username": req.get("username"),
                "password": req.get("password"),
                "code": req.get("code"),
                "submit": bool(req.get("submit")),
            }
        )
        req.clear()

        def done(result):
            answer(None if result == "ok" else str(result or "the page did not answer"))

        tab.run_js_async(js, done)

    def follow(self, tabbed):
        """The window's own signals: its current tab's address, a tab switch."""
        if tabbed is None or getattr(tabbed, "_spectra_vault", False):
            return
        tabbed._spectra_vault = True
        tabbed.cur_url_changed.connect(lambda *_: self.sync())
        tabbed.current_tab_changed.connect(lambda *_: self.sync())

    def sync(self):
        if self.path is None:
            return
        try:
            self.follow(getattr(QApplication.activeWindow(), "tabbed_browser", None))
            origin = _origin()
        except Exception as e:  # a window being built or torn down
            if _DEBUG:
                print(f"spectra vault: no origin: {e!r}", file=sys.stderr)
            origin = None
        pending = self.pending
        if pending is not None and origin is not None:
            self.pending = None
            self.run_fill(*pending)
        if origin == self.shown:
            return
        if _DEBUG:
            print(f"spectra vault: origin {'set' if origin else 'cleared'}", file=sys.stderr)
        if origin is None:
            self.clear()
            return
        try:
            os.makedirs(os.path.dirname(self.path), mode=0o700, exist_ok=True)
            tmp = f"{self.path}.tmp"
            fd = os.open(tmp, os.O_WRONLY | os.O_CREAT | os.O_TRUNC, 0o600)
            with os.fdopen(fd, "w") as f:
                f.write(origin + "\n")
            os.replace(tmp, self.path)
            self.shown = origin
        except OSError as e:
            print(f"spectra vault: {e}", file=sys.stderr)

    def clear(self):
        self.shown = None
        if self.path is not None:
            try:
                os.unlink(self.path)
            except OSError:
                pass


# One bridge per process; this file runs again with every read of config.py.
_home = sys.modules.setdefault(_STATE, types.ModuleType(_STATE))
if getattr(_home, "bridge", None) is None:
    _home.bridge = _Bridge()
    if _DEBUG:
        print(f"spectra vault: bridge at {_home.bridge.path}", file=sys.stderr)
