# Changelog
## 0.4.5 - 2026-12-03

### Changes
- vault: the qutebrowser-bridge check sources hooks/qutebrowser.py (the monorepo path broke it after the split) (72b8e06)
- vault: each qutebrowser round of the AT-SPI check its own basedir (the killed round's crash dialog took the focus) (81bd566)
- ci: a pushed v<x.y.z> tag becomes a GitHub Release with its changelog section (shell 152) (3116645)
- nix: the package takes links.txt, so the kit's QML (AppWindow, Look, blocks) is copied in; the build fails without it (ca45eb8)

## 0.4.4 - 2026-12-02

### Changes
- First public release, split out of the Spectra monorepo (144, 145).
