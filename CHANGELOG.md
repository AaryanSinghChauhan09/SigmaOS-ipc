# Changelog

## Unreleased

### Added

- Add ipc channel self-test CLI (2026-12-07, `17d1971`)

### Fixed

- scope unsafe_code forbid to modules that are actually safe (2026-12-15, `7cf90ce`)
- mutex poison recovery via into_inner (2026-12-08, `22c6b01`)
- recover from mutex poisoning instead of unwrap in IPC channel (2026-12-08, `48a5f54`)

### Changed

- compile the orphaned 34-file IPC subsystem; real async I/O (2026-12-08, `743fddc`)
- Update wiki: Standardize format with AAA pattern, principles, architecture (2026-11-22, `a3d621c`)
