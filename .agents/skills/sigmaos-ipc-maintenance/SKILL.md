---
name: sigmaos-ipc-maintenance
description: "Maintain SigmaOS-ipc (system): SigmaOS inter-process communication primitives"
---

# SigmaOS-ipc Maintenance & Parity Skill

Use this skill whenever modifying `SigmaOS-ipc` code, manifests, tests, or documentation.

## 1. Current Component Status (Observed)

- **Component:** `SigmaOS-ipc` · **Version:** `0.1.0` · **Category:** `system` · **Maturity:** `Implemented`
- **Primary Language:** `Rust` · **Source Files:** 40 (13569 non-empty LOC) · **Dedicated Test Files:** 1
- **Rust Safety Guard (`#![forbid(unsafe_code)]`):** Yes
- **Provides:** `component`
- **Depends On:** `SigmaOS-system`
- **Test Evidence:** Compiles and passes AAA unit tests
- **Next Milestone:** Hardware and runtime integration

## 2. Source of Truth

- `COMPONENT.toml`: component contract (`provides`, `depends_on`), version, and maturity.
- `STATUS.md` & `wiki/`: current working status, connections, and dated roadmap.
- `tools-sigmaos.sh`: fleet interconnect hook.
- Key source files: `src/ipc/advanced_lpc.rs`, `src/ipc/alpc.rs`, `src/ipc/async_io.rs`, `src/ipc/binder_ring_buffer.rs`, `src/ipc/bus.rs`, `src/ipc/dbus_sovereign.rs`, `src/ipc/fuchsia_fidl.rs`, `src/ipc/futex.rs`, `src/ipc/helenos_async.rs`, `src/ipc/ipc.rs`, `src/ipc/ipc_namespace.rs`, `src/ipc/mechanism.rs`

## 3. Domain Rules & Open-Source OS Parity (Networking, IPC & Protocols)

- **Competitor Parity Benchmarks (Internal Reference Only):** NetworkManager, systemd-networkd, iproute2, OpenBSD pf, WireGuard, Redox scheme IPC, D-Bus.
- **SigmaOS Core Mandates:**
  - **No Demo & No Stub:** ship real, tested code; never leave `todo!()` or dummy outputs.
  - **SigmaOS Identity Only:** never leak upstream/external project names into shipped code, comments, or UI. Maintain `GPL-3.0-or-later`.
  - **SOLID, GRASP & Systems Discipline:** Single Responsibility, Interface Segregation, Separation of Mechanism & Policy, Fail-Fast, Secure Defaults, DRY/KISS/YAGNI.
  - **Git & Security Hygiene:** single `main` branch (feature branches only for isolated tests, merged after passing), zero hardcoded secrets, no stale tags/releases.
- **Domain-Specific Rules:**
  - Bound all buffers, timeouts, and retry backoffs; never block event loops on unbounded I/O.
  - Validate hostnames, IPv4/IPv6 literals, ports, and URLs strictly before socket or config operations.
  - Use explicit typed errors and structured diagnostics without leaking credentials in connection strings.
  - Ensure protocol parsers handle truncated, malformed, and adversarial payloads safely.

## 4. Known Gaps & Competitor Parity Checklist

- [ ] Cover protocol/config parsing and timeout/malformed-packet failure paths with offline unit tests.
- [ ] Verify `--json` status output and deterministic exit codes.
- [ ] Document swappable network/firewall backend contracts.

## 5. Mandatory Verification Gate

Run these checks before committing or marking any change done (never report a check as passing unless run on the final tree):

```sh
cargo fmt --all -- --check
cargo clippy --all-targets --all-features -- -D warnings
cargo build
cargo test
```

When `[contract]` (`provides` or `depends_on`) changes, also run `make verify` in `SigmaOS`.
