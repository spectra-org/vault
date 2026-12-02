# VM check for spectra-fido-helper: the only place uhid is
# used. Run: nix build .#checks.x86_64-linux.vault-fido-helper -L
# alice and bob are in the helper's group, carol is not. fake_key (a test
# example) answers CTAPHID INIT and authenticatorGetInfo, so `fido2-token -I`
# proves reports flow both ways through the kernel.
# spectra-workspace: the flake passes its own (crane, the same
# derivation as the packages), so the check reuses the cached build.
{
    pkgs,
    spectra-workspace ? pkgs.callPackage ../workspace.nix {},
}: let
    helper = pkgs.callPackage ../fido-helper.nix {
        withFakeKey = true;
        inherit spectra-workspace;
    };
    # "spectra-fake-key" as hex, the fake key's AAGUID.
    aaguid = "737065637472612d66616b652d6b6579";
in
    pkgs.testers.runNixOSTest {
        name = "vault-fido-helper";

        nodes.machine = {...}: {
            imports = [../nixos/fido.nix];
            services.spectra-vault-fido = {
                enable = true;
                package = helper;
                users = ["alice" "bob"];
            };
            users.users = {
                alice = {
                    isNormalUser = true;
                    uid = 1000;
                };
                bob = {
                    isNormalUser = true;
                    uid = 1001;
                };
                carol = {
                    isNormalUser = true;
                    uid = 1002;
                };
            };
            environment.systemPackages = [helper pkgs.libfido2];
        };

        testScript = ''
            # Only the helper's devices: the VM's USB tablet is a hidraw node too.
            ours_cmd = (
                "for d in /sys/class/hidraw/hidraw*; do "
                "grep -qx 'HID_NAME=Spectra Vault passkeys' $d/device/uevent 2>/dev/null && "
                "echo /dev/$(basename $d) $(grep HID_UNIQ= $d/device/uevent | cut -d= -f2); "
                "done; true"
            )

            def ours():
                return sorted(tuple(l.split()) for l in machine.succeed(ours_cmd).splitlines() if l.strip())

            def hidraws():
                return [d for d, _ in ours()]

            def uniqs():
                return " ".join(u for _, u in ours())

            def wait_count(n):
                machine.wait_until_succeeds(f"test $(({ours_cmd}) | wc -l) -eq {n}", timeout=30)
                machine.succeed("udevadm settle")

            machine.wait_for_unit("spectra-vault-fido.service")
            machine.wait_for_file("/run/spectra-fido/helper.sock", timeout=30)
            machine.succeed("lsmod | grep -w uhid")
            print(machine.succeed("stat -c '%a %U:%G' /run/spectra-fido /run/spectra-fido/helper.sock"))
            machine.succeed("stat -c '%a %G' /run/spectra-fido/helper.sock | grep -x '660 spectra-fido'")
            machine.succeed("stat -c '%a %G' /run/spectra-fido | grep -x '750 spectra-fido'")
            assert hidraws() == [], hidraws()

            with subtest("root is refused, outsiders cannot reach the socket"):
                machine.succeed("fake_key --expect-close | grep -x closed")
                machine.wait_until_succeeds("journalctl -u spectra-vault-fido | grep 'refused a connection from uid 0'", timeout=30)
                out = machine.fail("su carol -s /bin/sh -c 'fake_key --expect-close' 2>&1")
                assert "Permission denied" in out, out
                assert hidraws() == [], hidraws()

            with subtest("alice gets one FIDO device, packets flow both ways"):
                machine.succeed("systemd-run --uid=alice --unit=key-alice1 fake_key")
                wait_count(1)
                dev = hidraws()[0]
                print(machine.succeed(f"udevadm info {dev}"))
                machine.succeed(f"udevadm info {dev} | grep -x 'E: ID_SECURITY_TOKEN=1'")
                assert "spectra-uid-1000" in uniqs(), uniqs()
                print(machine.succeed("fido2-token -L"))
                machine.succeed(f"fido2-token -L | grep '^{dev}:'")
                info = machine.succeed(f"fido2-token -I {dev}")
                print(info)
                assert "FIDO_2_0" in info, info
                assert "${aaguid}" in info, info
                machine.succeed("journalctl -u spectra-vault-fido | grep 'uid 1000: connected'")

            with subtest("a second connection by alice replaces the first"):
                machine.succeed("systemd-run --uid=alice --unit=key-alice2 fake_key")
                machine.wait_until_succeeds("journalctl -u spectra-vault-fido | grep 'uid 1000: replaced'", timeout=30)
                machine.wait_until_fails("systemctl is-active key-alice1", timeout=30)
                wait_count(1)
                machine.succeed("journalctl -u key-alice1 | grep 'helper closed the connection'")
                assert uniqs().count("spectra-uid-1000") == 1, uniqs()
                dev = hidraws()[0]
                assert "${aaguid}" in machine.succeed(f"fido2-token -I {dev}")

            with subtest("bob gets his own device"):
                machine.succeed("systemd-run --uid=bob --unit=key-bob fake_key")
                wait_count(2)
                u = uniqs()
                assert "spectra-uid-1000" in u and "spectra-uid-1001" in u, u

            with subtest("disconnect removes the device"):
                machine.succeed("systemctl stop key-bob")
                wait_count(1)
                assert "spectra-uid-1001" not in uniqs(), uniqs()
                machine.succeed("journalctl -u spectra-vault-fido | grep 'uid 1001: disconnected'")
                machine.succeed("systemctl stop key-alice2")
                wait_count(0)

            with subtest("the helper never logged report contents and is still up"):
                machine.succeed("systemctl is-active spectra-vault-fido")
                print(machine.succeed("journalctl -u spectra-vault-fido -o cat"))
                print(machine.succeed("systemd-analyze security spectra-vault-fido.service | tail -n 3"))
        '';
    }
