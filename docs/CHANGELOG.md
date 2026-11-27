# Changelog

## 0.0.1
- First public release. Same features as internal build 0.3.4.
- Repository preparation: license headers, NOTICE.md, README.md, GitHub Actions build,
  default scheme label renamed to "Graphite".

## Internal builds before the public release

### 0.3.4
- Removed the hard-coded unit reference UI (HP 55 / level 31) and reference-match badges.
- Collapsed search diagnostics under "문제 해결 정보"; removed the PID from the normal header.
- Default target is now fefw-recomp, with a one-time migration of legacy ObeliskChamber
  defaults; later manual target choices are remembered.
- Developer probe/capture tools are excluded from the normal release build.

### 0.3.3
- Fixed unit candidates being rejected when the base HP value was mistaken for max HP.

### 0.3.2
- Removed the remaining host-side scan cap; scans run for up to 120 seconds.
- Diagnostics include bounded nearby values for field-layout comparison.

### 0.3.1
- Fixed the 2 GiB scan limit that could miss units.
- Fixed handling of failed memory reads (page-level retry, reported instead of silent).
- Added the unit-scan diagnostics file.
