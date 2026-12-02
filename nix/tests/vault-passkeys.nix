# VM check for Spectra Vault's passkeys end to end.
# Run: nix build .#checks.x86_64-linux.vault-passkeys -L
# A throwaway Vaultwarden on 127.0.0.1, the helper (uhid) for alice, alice's
# vault service with [passkeys] on and a scripted sheets app (test example
# sheets_answerer: save on the first matching login, sign in with the first
# passkey). libfido2 plays the browser: it registers a credential, verifies
# the attestation, signs in and verifies the signature; then the local
# cache is deleted, the service restarted and the passkey must come back
# from the server and sign again.
# spectra-workspace: the flake passes its own (crane, the same
# derivation as the packages), so the check reuses the cached build.
{
    pkgs,
    spectra-workspace ? pkgs.callPackage ../workspace.nix {},
}: let
    helper = pkgs.callPackage ../fido-helper.nix {inherit spectra-workspace;};
    vault = pkgs.callPackage ../package.nix {
        withTestTools = true;
        inherit spectra-workspace;
    };
    server = "http://127.0.0.1:8222";
    email = "alice@example.org";
    password = "correct horse battery staple";
    aliceEnv = "HOME=/home/alice XDG_RUNTIME_DIR=/tmp/alice-run XDG_STATE_HOME=/home/alice/.local/state XDG_CONFIG_HOME=/home/alice/.config";
in
    pkgs.testers.runNixOSTest {
        name = "vault-passkeys";

        nodes.machine = {...}: {
            imports = [../nixos/fido.nix];
            virtualisation.memorySize = 2048;
            services.spectra-vault-fido = {
                enable = true;
                package = helper;
                users = ["alice"];
            };
            services.vaultwarden = {
                enable = true;
                config = {
                    ROCKET_ADDRESS = "127.0.0.1";
                    ROCKET_PORT = 8222;
                    SIGNUPS_ALLOWED = true;
                    SIGNUPS_VERIFY = false;
                    WEB_VAULT_ENABLED = false;
                };
            };
            users.users.alice = {
                isNormalUser = true;
                uid = 1000;
            };
            environment.systemPackages = [vault pkgs.libfido2 pkgs.sqlite pkgs.openssl];
        };

        testScript = ''
            def alice(cmd):
                return machine.succeed(f"su alice -s /bin/sh -c 'export ${aliceEnv}; {cmd}'")

            def start_service():
                machine.succeed(
                    "systemd-run --uid=alice --unit=vault "
                    + " ".join(f"--setenv={kv}" for kv in "${aliceEnv}".split())
                    + " spectra-vault serve"
                )
                machine.wait_for_file("/tmp/alice-run/spectra-vault.sock", timeout=30)
                machine.wait_until_succeeds("journalctl -u vault | grep 'passkeys: virtual key ready'", timeout=30)
                machine.succeed(
                    "systemd-run --uid=alice --unit=sheets "
                    + " ".join(f"--setenv={kv}" for kv in "${aliceEnv}".split())
                    + " --setenv=SHEETS_PASSWORD='${password}' sheets_answerer"
                )
                machine.wait_until_succeeds("journalctl -u sheets | grep 'sheets: connected'", timeout=30)

            def device():
                machine.wait_until_succeeds("fido2-token -L | grep -q hidraw", timeout=30)
                machine.succeed("udevadm settle")
                return machine.succeed("fido2-token -L | head -n1 | cut -d: -f1").strip()

            def assert_signs(dev, name):
                # Input: client data hash, rp id, credential id (from the registration).
                cred_id = machine.succeed("sed -n 5p /tmp/cred.out").strip()
                machine.succeed(
                    "(head -c 32 /dev/urandom | base64; echo example.org; echo " + cred_id + ") > /tmp/assert.in"
                )
                machine.succeed(f"fido2-assert -G -i /tmp/assert.in -o /tmp/{name}.out {dev}")
                machine.succeed(f"fido2-assert -V -i /tmp/{name}.out /tmp/pub.pem es256")

            machine.wait_for_unit("vaultwarden.service")
            machine.wait_for_open_port(8222)
            machine.wait_for_unit("spectra-vault-fido.service")
            machine.succeed("vw_register ${server} ${email} '${password}'")

            machine.succeed("install -d -m 700 -o alice /tmp/alice-run")
            machine.succeed("install -d -m 700 -o alice /home/alice/.config/spectra")
            machine.succeed("printf '[passkeys]\\nenable = true\\ndebug = true\\n' > /home/alice/.config/spectra/vault.toml")
            machine.succeed("chown alice /home/alice/.config/spectra/vault.toml")

            with subtest("the service connects to the helper; alice logs in"):
                start_service()
                alice("printf \"%s\\n\" \"${password}\" | spectra-vault login ${server} ${email} --name personal")
                alice("spectra-vault sync")
                out = alice("spectra-vault list example")
                assert "Example" in out, out
                dev = device()
                info = machine.succeed(f"fido2-token -I {dev}")
                print(info)
                assert "FIDO_2_0" in info, info

            with subtest("register: libfido2 makes a credential, it lands on the login"):
                machine.succeed(
                    "(head -c 32 /dev/urandom | base64; echo example.org; echo alice; head -c 16 /dev/urandom | base64) > /tmp/cred.in"
                )
                machine.succeed(f"fido2-cred -M -i /tmp/cred.in -o /tmp/cred.out {dev} es256")
                print(machine.succeed("cat /tmp/cred.out"))
                machine.succeed("fido2-cred -V -i /tmp/cred.out -o /tmp/cred.verified es256")
                machine.succeed("sed -n 2,100p /tmp/cred.verified > /tmp/pub.pem")
                machine.succeed("openssl pkey -pubin -in /tmp/pub.pem -noout")
                machine.succeed("journalctl -u sheets | grep 'passkey_save example.org'")
                machine.succeed("journalctl -u vault | grep 'saved a passkey for example.org'")
                rows = machine.succeed("sqlite3 /var/lib/vaultwarden/db.sqlite3 'select data from ciphers'")
                assert "fido2Credentials" in rows and '"fido2Credentials":[]' not in rows, rows

            with subtest("register with user verification (-v) on the same login"):
                machine.succeed(
                    "(head -c 32 /dev/urandom | base64; echo example.org; echo alice; head -c 16 /dev/urandom | base64) > /tmp/cred2.in"
                )
                machine.succeed(f"fido2-cred -M -r -v -i /tmp/cred2.in -o /tmp/cred2.out {dev} es256")
                machine.succeed("fido2-cred -V -v -i /tmp/cred2.out -o /tmp/cred2.verified es256")
                # Bitwarden keeps one passkey per login: the second replaced the first.
                machine.succeed("cp /tmp/cred2.out /tmp/cred.out")
                machine.succeed("sed -n 2,100p /tmp/cred2.verified > /tmp/pub.pem")

            with subtest("sign in: libfido2 checks the signature"):
                assert_signs(dev, "assert1")
                machine.succeed("journalctl -u sheets | grep 'passkey example.org'")
                machine.succeed("journalctl -u vault | grep 'signed in to example.org'")

            # fido2-assert -v is PIN mode (it reads a PIN, then libfido2 asks for a
            # clientPIN token, which we lack: PIN_NOT_SET); built-in UV is -t uv=true,
            # as Chromium sends it. (105).
            with subtest("probe, then built-in UV; usernameless -r gives the user id"):
                cred_id = machine.succeed("sed -n 5p /tmp/cred.out").strip()
                machine.succeed(
                    "(head -c 32 /dev/urandom | base64; echo example.org; echo " + cred_id + ") > /tmp/probe.in"
                )
                machine.succeed(f"fido2-assert -G -t up=false -i /tmp/probe.in -o /tmp/probe.out {dev}")
                machine.succeed(f"fido2-assert -G -t uv=true -i /tmp/probe.in -o /tmp/uv.out {dev}")
                machine.succeed("fido2-assert -V -v -i /tmp/uv.out /tmp/pub.pem es256")
                machine.succeed("(head -c 32 /dev/urandom | base64; echo example.org) > /tmp/rk.in")
                machine.succeed(f"fido2-assert -G -r -t uv=true -i /tmp/rk.in -o /tmp/rk.out {dev}")
                user_id = machine.succeed("sed -n 4p /tmp/cred2.in").strip()
                lines = machine.succeed("cat /tmp/rk.out").strip().split("\n")
                assert len(lines) == 5 and lines[4] == user_id, lines
                logs = machine.succeed("journalctl -u vault -o cat")
                assert "passkeys debug: get rp=example.org cdh=32B allow=0 up=1 uv=1" in logs, logs
                assert "flags=0x1d[UP UV BE BS] counter=0 user_handle=yes" in logs, logs
                assert "flags=0x18[BE BS]" in logs, logs
                assert user_id not in logs, logs

            # teams-for-linux 2.29's bridge, argv as in its app/webauthn/fido2Backend.js:
            # usernameless = fido2-token -L -k <rp> (credential management behind the
            # PIN), then fido2-assert -G -v with the listed id; the PIN goes in on
            # stdin without a tty, as its detached child gets it. PIN = the master
            # password (the sheet answers with it once, then it is known).
            with subtest("TW1: teams-for-linux's commands with the vault's PIN"):
                out = machine.succeed(
                    f"printf '%s\\n' '${password}' | setsid -w fido2-token -L -k example.org {dev}"
                )
                print(out)
                user_id = machine.succeed("sed -n 4p /tmp/cred2.in").strip()
                cred_id = machine.succeed("sed -n 5p /tmp/cred.out").strip()
                row = [l for l in out.splitlines() if l.startswith("00:")][0].split()
                if row[-1] in ("pay", "nopay"):
                    row.pop()
                # Its parser: id second, then user id, type, protection from the end.
                assert row[1] == cred_id and row[-3] == user_id and row[-2] == "es256", row
                machine.succeed(
                    "(head -c 32 /dev/urandom | base64; echo example.org; echo " + cred_id + ") > /tmp/pin.in"
                )
                machine.succeed(
                    f"printf '%s\\n' '${password}' | setsid -w fido2-assert -G -v -i /tmp/pin.in -o /tmp/pin.out {dev}"
                )
                machine.succeed("fido2-assert -V -v -i /tmp/pin.out /tmp/pub.pem es256")
                machine.fail(
                    f"printf 'wrong-pin\\n' | setsid -w fido2-assert -G -v -i /tmp/pin.in -o /tmp/bad.out {dev}"
                )
                logs = machine.succeed("journalctl -u vault -o cat")
                assert "security key PIN accepted" in logs and "wrong security key PIN" in logs, logs

            with subtest("the passkey comes from the server, not memory or the cache"):
                alice("spectra-vault quit")
                machine.wait_until_fails("systemctl is-active vault", timeout=30)
                machine.succeed("systemctl stop sheets || true")
                gone = machine.succeed("find /home/alice/.local/state/spectra/vault -name 'sync*' -type f -print -delete")
                assert "sync" in gone, gone
                start_service()
                alice("printf \"%s\\n\" \"${password}\" | spectra-vault unlock personal")
                alice("spectra-vault sync")
                dev = device()
                assert_signs(dev, "assert2")

            with subtest("nothing secret in the logs"):
                logs = machine.succeed("journalctl -u vault -o cat")
                print(logs)
                assert "${password}" not in logs
                assert "BEGIN" not in logs and "keyValue" not in logs
        '';
    }
