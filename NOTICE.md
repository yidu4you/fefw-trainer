# Notice of modification

This program is a modified version of **EmblemWeave**
(Copyright (c) 2026 XiON, <https://github.com/XiONDiGiTaL/EmblemWeave>,
commit `c48c9400ba1d445a9e772f6622d23d058a404913`), licensed under the
GNU General Public License v3.0 only.

Modified by **etree**, November 2026. The modified program is distributed under
the same license (GPL-3.0-only); see [LICENSE](LICENSE).

## Summary of changes from upstream

- Extracted the cheat/trainer features into a standalone Windows program
  (`fefw-cheats-standalone`), with a Korean user interface.
- Added `fefw-recomp` (`fefw.exe`) as a target alongside ObeliskChamber and made it
  the default target (with a one-time migration of older settings).
- Reworked the battle-map unit scan: no 2 GiB scan cap, page-level retry of failed
  reads, cancellation, a 120 s time limit, progress reporting and a diagnostics file.
- Fixed unit validation that rejected valid records whose base HP differs from the
  displayed max HP; HP hold now uses an explicit per-unit target value.
- Adapted the save-based item and clock features to the standalone program (the save
  file is read, never written).
- Moved scan diagnostics into a collapsed "troubleshooting" section.
- Renamed the default colour scheme label from the upstream brand name to "Graphite".
- Developer probe and screenshot tools are only built with `--features dev-tools`.

The full per-version history is in [docs/CHANGELOG.md](docs/CHANGELOG.md).
