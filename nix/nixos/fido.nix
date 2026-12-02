# Spectra Vault passkeys, the privileged half: runs
# spectra-fido-helper as a sandboxed root system service. It alone opens
# /dev/uhid and gives each user in `users` exactly one virtual FIDO HID key,
# relaying raw 64-byte CTAPHID reports over /run/spectra-fido/helper.sock
# (SOCK_SEQPACKET, group `group`). No udev rule hands /dev/uhid to users: the
# hidraw node the key creates gets the seat user's access from systemd's own
# 60-fido-id.rules (ID_SECURITY_TOKEN=1) + uaccess, like a real security key.
#
#   imports = [ spectra.nixosModules.spectra-vault-fido ];
#   services.spectra-vault-fido = { enable = true; users = [ "alice" ]; };
{
    config,
    lib,
    pkgs,
    ...
}: let
    cfg = config.services.spectra-vault-fido;
in {
    options.services.spectra-vault-fido = {
        enable = lib.mkEnableOption "Spectra Vault's passkey helper (one virtual FIDO key per user via /dev/uhid)";
        package = lib.mkOption {
            type = lib.types.package;
            default = pkgs.callPackage ../fido-helper.nix {};
            defaultText = lib.literalExpression "spectra's spectra-fido-helper";
            description = "The spectra-fido-helper package.";
        };
        users = lib.mkOption {
            type = lib.types.listOf lib.types.str;
            default = [];
            example = ["alice"];
            description = "Users added to the group, so they can reach the helper's socket.";
        };
        group = lib.mkOption {
            type = lib.types.str;
            default = "spectra-fido";
            description = "Group owning the helper's socket (/run/spectra-fido/helper.sock).";
        };
    };

    config = lib.mkIf cfg.enable {
        boot.kernelModules = ["uhid"];

        # The group's members, not users.users.<name>.extraGroups: a list
        # derived from config.users.users would recurse into itself.
        users.groups.${cfg.group}.members = cfg.users;

        systemd.services.spectra-vault-fido = {
            description = "Spectra Vault passkey helper (virtual FIDO keys over uhid)";
            wantedBy = ["multi-user.target"];
            after = ["systemd-modules-load.service"];
            serviceConfig = {
                ExecStart = "${lib.getExe cfg.package} --socket /run/spectra-fido/helper.sock --group ${cfg.group}";
                Restart = "on-failure";
                # Root for /dev/uhid (root:root 0600), but no capabilities at all:
                # owning the node is enough, and running with the group as primary
                # gid lets it hand the socket to that group without CAP_CHOWN.
                User = "root";
                Group = cfg.group;
                CapabilityBoundingSet = "";
                AmbientCapabilities = "";
                NoNewPrivileges = true;
                RuntimeDirectory = "spectra-fido";
                RuntimeDirectoryMode = "0750";
                UMask = "0077";

                DevicePolicy = "closed";
                DeviceAllow = ["/dev/uhid rw"];
                PrivateNetwork = true;
                RestrictAddressFamilies = ["AF_UNIX"];
                IPAddressDeny = "any";

                ProtectSystem = "strict";
                ProtectHome = true;
                PrivateTmp = true;
                ProtectKernelTunables = true;
                ProtectKernelModules = true;
                ProtectKernelLogs = true;
                ProtectControlGroups = true;
                ProtectClock = true;
                ProtectHostname = true;
                ProtectProc = "invisible";
                ProcSubset = "pid";
                RestrictNamespaces = true;
                RestrictRealtime = true;
                RestrictSUIDSGID = true;
                LockPersonality = true;
                MemoryDenyWriteExecute = true;
                SystemCallArchitectures = "native";
                SystemCallFilter = ["@system-service" "~@privileged @resources"];
                SystemCallErrorNumber = "EPERM";
            };
        };
    };
}
