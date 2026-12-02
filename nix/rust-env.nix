# The Rust build environment of the dev shell, also given to the git hooks: a push
# from outside the dev shell then finds cargo, and both share one target/ without rebuilds.
{pkgs}: {
    tools = with pkgs; [cargo rustc clippy rustfmt mold stdenv.cc];
    env = {
        # mold: an incremental rebuild of a leaf crate links in 0.8 s instead of 2.4 s.
        CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_RUSTFLAGS = "-C link-arg=-fuse-ld=mold";
        # Baked into dev builds (option_env!), so mpv and qs are found outside
        # the dev shell's PATH too.
        SPECTRA_MPV_FALLBACK = "${pkgs.mpv-unwrapped}/bin/mpv";
        SPECTRA_QS_FALLBACK = "${pkgs.quickshell}/bin/qs";
    };
}
