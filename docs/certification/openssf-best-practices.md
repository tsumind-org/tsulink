# OpenSSF Best Practices - tsulink

Hồ sơ tự chứng nhận mức _passing_ trên [bestpractices.dev](https://www.bestpractices.dev/) theo bộ quy ước `docs/CERTIFICATION.md` (ADR-0012).
Nguồn sự thật: [`openssf-best-practices.json`](openssf-best-practices.json) (công cụ `bp-wsl.cjs` điền từ tệp này); tệp này là bản cho người đọc.
Mỗi `Met` có bằng chứng kiểm được trên `main`; chỗ chưa đạt ghi `Unmet`/`N/A` trung thực.

_English: self-certification answers for the OpenSSF Best Practices passing level; every `Met` links to evidence on `main`._

- Hồ sơ: [17460](https://www.bestpractices.dev/projects/17460), tạo 04/12/2026; `fill` chạy thử 70 ô, 100% (chủ hồ sơ: user 61041 = GitHub `tsumind-tsudev`)
- Đối chiếu: 04/12/2026, tsulink v0.11.0, bộ quy ước 13.24.1
- Làm cho đạt trước khi khai (Phase HH1): thêm `CONTRIBUTING.md` (có phần English + chính sách test), mẫu Issue báo lỗi/đề xuất,
  phần English README/SECURITY (cách dựng/test, thời hạn phản hồi), fuzz bật debug assertions (`cargo fuzz ... -O -a`).
- **Kết quả**: chưa nộp - nộp sau khi PR HH1 gộp vào `main` và chủ dự án ủy quyền (ADR-0012 mục 2.5).

Trường hồ sơ: tên `TsuLink`, trang chủ https://github.com/tsumind-org/tsulink.

| Tiêu chí | Trạng thái | Bằng chứng / justification |
| --- | --- | --- |
| `description_good` | Met | README.md has an English summary: tsulink lets two apps sync user data directly between devices on the same local network (QR / 6-digit comparison pairing, mutual TLS 1.3 with pinned fingerprints), never over the internet: https://github.com/tsumind-org/tsulink/blob/main/README.md#english-summary |
| `interact` | Met | README.md explains how to build, test and use the crate and its bindings (C ABI, .NET, Flutter); CONTRIBUTING.md and the issue forms explain how to report bugs, propose features and contribute: https://github.com/tsumind-org/tsulink/blob/main/CONTRIBUTING.md#english |
| `contribution` | Met | CONTRIBUTING.md describes the pull request process (branch from main, required CI checks, maintainer review, squash merge, CHANGELOG): https://github.com/tsumind-org/tsulink/blob/main/CONTRIBUTING.md#english |
| `contribution_requirements` | Met | CONTRIBUTING.md (section English) lists the acceptance requirements: rustfmt, clippy with zero warnings, cargo test, the SAS conformance vector, tests for every behaviour change, fuzz targets for parsers of untrusted input, append-only conformance vectors: https://github.com/tsumind-org/tsulink/blob/main/CONTRIBUTING.md#english |
| `floss_license` | Met | Apache License 2.0: https://github.com/tsumind-org/tsulink/blob/main/LICENSE |
| `floss_license_osi` | Met | Apache-2.0 is OSI approved; GitHub detects the license as Apache-2.0. |
| `license_location` | Met | The license is in the standard location LICENSE at the repository root, third-party notices in NOTICE: https://github.com/tsumind-org/tsulink/blob/main/LICENSE |
| `documentation_basics` | Met | README.md (build, test, usage from apps), docs/ARCHITECTURE.md (design, platforms), docs/THREAT_MODEL.md and the ADRs in docs/adr: https://github.com/tsumind-org/tsulink/blob/main/docs/ARCHITECTURE.md |
| `documentation_interface` | Met | The external interface is documented: Rust API with rustdoc comments on the public node facade, the C ABI in include/tsulink.h, the .NET wrapper (bindings/dotnet) and the Dart API (bindings/dart); the wire protocol is specified in tsumind-standards docs/LOCAL_SYNC.md: https://github.com/tsumind-org/tsulink/blob/main/crates/tsulink-capi/include/tsulink.h |
| `sites_https` | Met | The project home is the GitHub repository (https://github.com/tsumind-org/tsulink), served only over HTTPS. |
| `discussion` | Met | GitHub Issues and pull requests are public, searchable, URL-addressable and open to anyone with a GitHub account: https://github.com/tsumind-org/tsulink/issues |
| `english` | Met | README.md, CONTRIBUTING.md and SECURITY.md have English sections and the issue forms accept reports in English or Vietnamese: https://github.com/tsumind-org/tsulink/blob/main/SECURITY.md#english-summary |
| `maintained` | Met | Actively maintained: 37 merged pull requests since 25/11/2026 and frequent releases (latest v0.11.0, 04/12/2026): https://github.com/tsumind-org/tsulink/pulls?q=is%3Apr+is%3Amerged |
| `repo_public` | Met | Public git repository on GitHub: https://github.com/tsumind-org/tsulink |
| `repo_track` | Met | git records who changed what and when; every change goes through a pull request: https://github.com/tsumind-org/tsulink/commits/main |
| `repo_interim` | Met | Every change, including work in progress, is pushed to branches and merged into main through pull requests in the public repository: https://github.com/tsumind-org/tsulink/pulls?q=is%3Apr |
| `repo_distributed` | Met | git (a distributed version control system) on GitHub. |
| `version_unique` | Met | Each release has a unique version in Cargo.toml and a git tag, e.g. v0.9.0, v0.10.0, v0.11.0: https://github.com/tsumind-org/tsulink/releases |
| `version_semver` | Met | Semantic Versioning MAJOR.MINOR.PATCH (0.x while the API stabilises; breaking changes bump the minor version and are listed in CHANGELOG.md). |
| `version_tags` | Met | Every release is an annotated git tag vX.Y.Z: https://github.com/tsumind-org/tsulink/tags |
| `release_notes` | Met | CHANGELOG.md has human-readable notes for every version (added/changed/fixed, migration notes) and each GitHub release repeats them: https://github.com/tsumind-org/tsulink/blob/main/CHANGELOG.md |
| `release_notes_vulns` | N/A | No vulnerability with a CVE or similar public identifier has been fixed in this project. Such fixes would be named in CHANGELOG.md and published as a GitHub Security Advisory (SECURITY.md). |
| `report_process` | Met | Bug reports go to GitHub Issues using the bug report form: https://github.com/tsumind-org/tsulink/issues/new/choose |
| `report_tracker` | Met | GitHub Issues with bug report and feature request forms: https://github.com/tsumind-org/tsulink/issues |
| `report_responses` | Met | No external bug report has been filed so far; the maintainer reads every issue and acknowledges reports within days (CONTRIBUTING.md). |
| `enhancement_responses` | Met | No external enhancement request has been filed so far; the feature request form routes them to the maintainer, who answers each one (CONTRIBUTING.md). |
| `report_archive` | Met | GitHub Issues are public and searchable: https://github.com/tsumind-org/tsulink/issues?q=is%3Aissue |
| `vulnerability_report_process` | Met | SECURITY.md describes how to report vulnerabilities (English summary included): https://github.com/tsumind-org/tsulink/blob/main/SECURITY.md |
| `vulnerability_report_private` | Met | GitHub private vulnerability reporting is enabled: https://github.com/tsumind-org/tsulink/security/advisories/new |
| `vulnerability_report_response` | Met | No vulnerability report was received in the last 6 months. SECURITY.md commits to an acknowledgement within 7 days and a fix for critical or high-severity issues within 30 days. |
| `build` | Met | Standard cargo build (cargo build / cargo test) with the toolchain pinned in rust-toolchain.toml and all dependencies pinned in Cargo.lock; bindings are built with dotnet and flutter as shown in README.md: https://github.com/tsumind-org/tsulink/blob/main/README.md |
| `build_common_tools` | Met | Standard tools only: cargo/rustc, dotnet (.NET 8), Flutter/Dart and flutter_rust_bridge for the bindings. |
| `build_floss_tools` | Met | Rust/cargo, .NET, Flutter/Dart and flutter_rust_bridge are FLOSS. |
| `test` | Met | Automated test suites: 118 Rust unit and integration tests (cargo test, including end-to-end pairing and sync over the local network), cross-language conformance vectors (conformance/), .NET end-to-end smoke test over the C ABI and Dart tests through the real Rust library: https://github.com/tsumind-org/tsulink/blob/main/.github/workflows/ci.yml |
| `test_invocation` | Met | Standard invocation: cargo test, python3 conformance/check_sas_vector.py, dotnet run (bindings/dotnet/TsuMind.Link.Smoke) and flutter test (bindings/dart), all listed in README.md and run by CI. |
| `test_most` | Met | Every module (addr, pairing, sas, identity, tls, transport, discovery, session, devices, sync, node, store, tsubak, C ABI) has positive and negative tests; parsers of untrusted input are additionally covered by six fuzz targets. |
| `test_continuous_integration` | Met | GitHub Actions runs fmt, clippy, the test suites, conformance vectors, fuzzing, cargo audit and the bindings on every pull request and push to main; key checks are required before merge: https://github.com/tsumind-org/tsulink/actions/workflows/ci.yml |
| `test_policy` | Met | CONTRIBUTING.md: every new feature or behaviour change MUST come with automated tests in the same pull request and every bug fix with a regression test: https://github.com/tsumind-org/tsulink/blob/main/CONTRIBUTING.md#english |
| `tests_are_added` | Met | Recent changes added tests with the code, e.g. #37 (tsubak crate split, tests and a CI check that the crate pulls no network dependency) and #31 (Node::open_with_store with new store tests): https://github.com/tsumind-org/tsulink/pull/37 |
| `tests_documented_added` | Met | The test requirement is written in CONTRIBUTING.md: https://github.com/tsumind-org/tsulink/blob/main/CONTRIBUTING.md#english |
| `warnings` | Met | rustc and clippy run in CI with -D warnings (all targets), the Dart analyzer runs on the plugin, and CodeQL analyses Rust, Python and GitHub Actions: https://github.com/tsumind-org/tsulink/blob/main/.github/workflows/ci.yml |
| `warnings_fixed` | Met | The code has zero clippy/rustc warnings; CI fails on any new warning, so warnings are fixed before merge. |
| `warnings_strict` | Met | clippy runs with -D warnings on all targets (every warning is an error). |
| `know_secure_design` | Met | The maintainer documents the threat model (STRIDE per component) and the secure design principles applied: local network only, mandatory pairing, mutual TLS 1.3 with pinned fingerprints, least privilege, fail closed, forbid(unsafe_code), pinned dependencies: https://github.com/tsumind-org/tsulink/blob/main/docs/THREAT_MODEL.md |
| `know_common_errors` | Met | docs/THREAT_MODEL.md covers the common errors relevant to this project and their mitigations: path traversal (Zip Slip), decompression bombs, unbounded frames and nesting (DoS), panics on malformed input, man-in-the-middle during pairing, brute force of pairing codes, unsafe FFI boundaries: https://github.com/tsumind-org/tsulink/blob/main/docs/THREAT_MODEL.md |
| `crypto_published` | Met | Only published, reviewed algorithms: TLS 1.3 (RFC 8446) with ECDHE and ECDSA P-256/SHA-256, SHA-256, BLAKE3, Argon2id (RFC 9106) and XChaCha20-Poly1305 (libsodium secretstream). |
| `crypto_call` | Met | No cryptography is implemented here: TLS via rustls with the ring provider, certificates via rcgen, Argon2id and secretstream via dryoc (libsodium-compatible), hashes via the sha2 and blake3 crates, randomness via getrandom. |
| `crypto_floss` | Met | rustls, ring, rcgen, dryoc, sha2, blake3 and getrandom are FLOSS (Apache-2.0/MIT/ISC). |
| `crypto_keylength` | Met | Default key lengths meet NIST 2030 minimums: ECDSA P-256 device keys and ECDHE (X25519/P-256) in TLS 1.3 (128-bit security), 256-bit XChaCha20-Poly1305 keys derived with Argon2id (at least 64 MiB, 3 passes), SHA-256 and BLAKE3-256. |
| `crypto_working` | Met | No broken algorithm is used; TLS is restricted to TLS 1.3 only. |
| `crypto_weaknesses` | Met | No algorithm with known serious weaknesses (SHA-1, MD5, RC4, CBC-mode TLS) is used. CRC-32 appears only as the ZIP container checksum, never for security; integrity relies on SHA-256 and AEAD. |
| `crypto_pfs` | Met | The only network protocol is TLS 1.3 (rustls configured with TLS13 only), whose key exchange is always ephemeral (EC)DHE, so every session has perfect forward secrecy: https://github.com/tsumind-org/tsulink/blob/main/crates/tsulink/src/tls.rs |
| `crypto_password_storage` | N/A | The library does not keep any user password for authentication. Backup passphrases are only used to derive an encryption key with Argon2id and a random salt and are never written to disk. |
| `crypto_random` | Met | Keys, pairing tokens, nonces and salts come from the operating system CSPRNG (getrandom, ring SystemRandom, libsodium randombytes); the library fails closed with Error::Rng if it is unavailable. |
| `delivery_mitm` | Met | The project is delivered as source over HTTPS only (GitHub git tags and releases); consumers pin a tag and Cargo.lock records a checksum of every dependency: https://github.com/tsumind-org/tsulink/releases |
| `delivery_unsigned` | Met | Hashes are never retrieved over plain HTTP: tags and Cargo.lock checksums come over HTTPS from GitHub and crates.io. |
| `vulnerabilities_fixed_60_days` | Met | No unpatched vulnerability of medium or higher severity: 0 open Dependabot alerts, 0 open secret scanning alerts and 0 CodeQL code alerts; cargo audit --deny warnings passes in CI (checked 04/12/2026). |
| `vulnerabilities_critical_fixed` | Met | No critical vulnerability has been reported; SECURITY.md commits to a fix for critical/high issues within 30 days. |
| `no_leaked_credentials` | Met | No valid credentials in the repository: gitleaks scans the full history on every push and pull request, GitHub secret scanning with push protection is enabled: https://github.com/tsumind-org/tsulink/blob/main/.github/workflows/ci.yml |
| `static_analysis` | Met | CodeQL (Rust, Python, GitHub Actions) on every push and pull request, clippy with -D warnings, cargo audit (RustSec) and OpenSSF Scorecard: https://github.com/tsumind-org/tsulink/security/code-scanning |
| `static_analysis_common_vulnerabilities` | Met | CodeQL security queries look for injection, path traversal, hard-coded credentials, insecure workflow patterns and similar vulnerabilities; cargo audit checks dependencies against the RustSec advisory database. |
| `static_analysis_fixed` | Met | 0 open CodeQL code alerts; findings are fixed or dismissed with a written reason (docs/THREAT_MODEL.md section 6, accepted residual risks): https://github.com/tsumind-org/tsulink/blob/main/docs/THREAT_MODEL.md |
| `static_analysis_often` | Met | CodeQL, clippy and cargo audit run on every push and pull request. |
| `dynamic_analysis` | Met | cargo-fuzz (libFuzzer) runs six fuzz targets covering every parser of untrusted input (.tsubak container, inner zip and payload, sync session, discovery announcement, pairing URI) for 45 seconds each on every pull request, and longer before releases (fuzz/run.sh): https://github.com/tsumind-org/tsulink/blob/main/fuzz/run.sh |
| `dynamic_analysis_unsafe` | N/A | No C/C++ code: everything is Rust. The core crates use #![forbid(unsafe_code)]; unsafe Rust is limited to the C ABI boundary (null/length/UTF-8 checks, each block documented with a SAFETY comment) and generated binding code. |
| `dynamic_analysis_enable_assertions` | Met | Fuzz targets are built with debug assertions and overflow checks enabled (cargo fuzz default), and the code validates every input with explicit bounds checks that return errors instead of panicking. |
| `dynamic_analysis_fixed` | Met | No exploitable medium or higher vulnerability has been found by fuzzing or testing; any crash input is stored as a CI artifact, fixed and turned into a regression test. |
