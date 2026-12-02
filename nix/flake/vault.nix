{self, ...}: {
    # The vault (service, CLI, sheets and Passwords app), its passkey helper, the
    # browser extension's host and XPI; their home-manager and NixOS modules (with
    # or without the shell's); the QML probes, the extension's JS tests, the
    # qutebrowser autofill check and the two VM checks (the only place uhid runs).
    flake = {
        # The docs site's page of this app (spectra-org.github.io, 147).
        lib.docs.fragments.vault = ../../docs;
        homeManagerModules = rec {
            default = {imports = [../home ../../browser/nix/home];};
            spectra-vault = {imports = [../home];};
            spectra-browser = {imports = [../../browser/nix/home];};
        };
        nixosModules = rec {
            default = {imports = [../nixos];};
            spectra-vault = default;
            # Passkeys' privileged half alone, with the flake's helper.
            spectra-vault-fido = {
                pkgs,
                lib,
                ...
            }: {
                imports = [../nixos/fido.nix];
                services.spectra-vault-fido.package =
                    lib.mkDefault self.packages.${pkgs.stdenv.hostPlatform.system}.spectra-fido-helper;
            };
        };
    };
    perSystem = {
        config,
        inputs',
        lib,
        pkgs,
        ...
    }: let
        ws = config.packages.spectra-workspace;
        kit = inputs'.kit.packages.spectra-qml-kit;
        tree = pkgs.callPackage ../linked.nix {spectra-qml-kit = kit;} (lib.fileset.toSource {
            root = ../..;
            fileset = lib.fileset.unions [../../shell ../../tools/vault-keys-test ../../tools/vault-bubble-test ../../links.txt];
        });
        qmlTest = name:
            pkgs.runCommand name {
                nativeBuildInputs = with pkgs; [bash coreutils gnugrep gnused quickshell];
                LANG = "C.UTF-8";
                FONTCONFIG_FILE = pkgs.makeFontsConf {fontDirectories = [];};
            } ''
                export HOME=$TMPDIR
                bash ${tree}/tools/${name}/run.sh
                touch $out
            '';

        # The vault's lib test binary: its gated AT-SPI live tests (atspi.sh runs them).
        vaultTests = ws.craneLib.mkCargoDerivation (ws.commonArgs
            // {
                pname = "spectra-vault-live-tests";
                src = ../..;
                CARGO_PROFILE = "";
                cargoArtifacts = ws.devDeps;
                doInstallCargoArtifacts = false;
                buildPhaseCargoCommand = ''
                    cargoWithProfile test --locked -p spectra-vault --lib --no-run --message-format=json >tests.json
                '';
                installPhaseCommand = ''
                    bin=$(grep -o '"executable":"[^"]*/spectra_vault-[^"]*"' tests.json | tail -1 | cut -d\" -f4)
                    install -Dm755 "$bin" $out/bin/spectra-vault-live-tests
                '';
            });
        atspiApps = with pkgs; [at-spi2-core xvfb dbus xdotool python3 python3Packages.pygobject3 gtk3 gtk4 gobject-introspection qutebrowser];
        atspiClosure = pkgs.closureInfo {rootPaths = atspiApps;};
        tools = lib.fileset.toSource {
            root = ../..;
            fileset = lib.fileset.unions [../../tools/lib ../../tools/vault-test/atspi.sh ../../hooks];
        };
    in {
        packages = {
            spectra-vault = pkgs.callPackage ../package.nix {
                spectra-workspace = ws;
                spectra-qml-kit = kit;
            };
            spectra-fido-helper = pkgs.callPackage ../fido-helper.nix {spectra-workspace = ws;};
            # The browser extension's host (and the unsigned XPI).
            spectra-browser = pkgs.callPackage ../../browser/nix/package.nix {spectra-workspace = ws;};
            # The extension for home-manager's profiles.<p>.extensions.packages.
            spectra-browser-xpi = pkgs.callPackage ../../browser/nix/xpi.nix {inherit (config.packages) spectra-browser;};
        };
        checks = {
            vault-keys-test = qmlTest "vault-keys-test";
            vault-bubble-test = qmlTest "vault-bubble-test";
            browser-extension-tests =
                pkgs.runCommand "browser-extension-tests" {
                    nativeBuildInputs = [pkgs.nodejs];
                    src = lib.fileset.toSource {
                        root = ../../browser;
                        fileset = lib.fileset.unions [../../browser/extension ../../browser/tests];
                    };
                } ''
                    cd $src
                    node --test tests/*.test.mjs
                    touch $out
                '';
            # qutebrowser's password field through AT-SPI, the focus watcher, the bubble and the vault's config.py bridge.
            # atspi.sh reports instead of failing: the log decides.
            app-qutebrowser-autofill =
                pkgs.runCommand "app-qutebrowser-autofill" {
                    nativeBuildInputs = with pkgs; [bash coreutils findutils gnugrep gnused gawk iproute2 dbus xvfb imagemagick util-linux procps xdotool getconf];
                } ''
                    export HOME=$TMPDIR/home XDG_RUNTIME_DIR=$TMPDIR/run SPECTRA_IN_NETNS=1
                    mkdir -p $HOME $XDG_RUNTIME_DIR
                    cp -r ${tools} src && chmod -R u+w src && cd src
                    ATSPI_BIN=${vaultTests}/bin/spectra-vault-live-tests ATSPI_CLOSURE=${atspiClosure}/store-paths ATSPI_CORE=${pkgs.at-spi2-core} \
                      bash tools/vault-test/atspi.sh qutebrowser qutebrowser-bridge 2>&1 | tee log
                    if grep -E "FAILED|panicked" log; then exit 1; fi
                    [ "$(grep -c "test result: ok" log)" -ge 5 ]
                    touch $out
                '';
            # The only place uhid is ever used (never on the host).
            vault-fido-helper = import ../tests/vault-fido-helper.nix {
                inherit pkgs;
                spectra-workspace = ws;
            };
            # Passkeys end to end: Vaultwarden, the helper, the vault service, libfido2.
            vault-passkeys = import ../tests/vault-passkeys.nix {
                inherit pkgs;
                spectra-workspace = ws;
            };
        };
    };
}
