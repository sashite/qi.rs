# Changelog

All notable changes to this crate are documented in this file. The format is
based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and this
crate adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [0.2.1] — 2026-08-01

Documentation only: no code changed between 0.2.0 and this release, and the
library is byte-for-byte identical. It exists so that the corrected install
line actually reaches crates.io, since the README travels inside the published
tarball and 0.2.0's copy is what a reader still sees there.

### Fixed

- **Both install snippets still pinned `sashite-qi = "0.1"`** after the 0.2.0
  release — the plain one and the `features = ["serde"]` variant. Those lines
  are precisely what a reader copies off the crates.io page, and they would have
  resolved them to the version *without* the bounded-decode fix, where a hostile
  `serde` payload cost hundreds of megabytes before being rejected. Both now
  read `"0.2"`, which covers every 0.2.x. The second one was found by unpacking
  the built `.crate` and reading the README back out of it, which is the only
  check that sees what crates.io will actually serve.

- **The CI's MSRV job never checked the MSRV.** It installed 1.81 through
  `dtolnay/rust-toolchain@1.81.0`, which sets the toolchain with `rustup
  default` — the *lowest* precedence rustup has. `rust-toolchain.toml`, which
  pins `stable`, outranks it, so `cargo build` compiled with stable and the job
  went green whatever the crate did at 1.81. It now removes the toolchain file
  first, the way the sibling crates' MSRV jobs already did. The crate does build
  cleanly at 1.81 — verified directly — so the job was blind rather than
  covering anything up.

## [0.2.0] — 2026-07-31

A reliability review of the whole crate. Two real defects, each pinned by a
regression test proven to fail on the code as it stood, and the crate's own
documented promises brought back in line with what it actually guarantees.

### Fixed

- **Deserialization enforced the crate's bounds only *after* materialising the
  attacker's data.** `MAX_DIMENSIONS` (3), `MAX_DIMENSION_SIZE` (255) and
  `MAX_SQUARE_COUNT` (65 025) exist so that, in this crate's own words, the caps
  "keep memory bounded even on untrusted input". The `serde` decoder read the
  payload into a derived intermediate struct first and validated afterwards, so
  every bound was checked against data already in memory. Measured with
  `serde_json`, each payload rejected:

  | payload | cost before rejection |
  |---|---|
  | `shape` with 8 000 000 dimensions — the cap is **3** | 16 MB in, +69 MB RSS, 167 ms |
  | `board` with 8 000 000 squares — the cap is **65 025** | 40 MB in, +183 MB RSS, 890 ms |
  | `first_hand` with 1 000 000 pieces | 13.9 MB in, +116 MB RSS, 424 ms |

  The decoder is now a hand-written `Deserialize` that rejects at the first
  element which cannot satisfy a bound, before decoding it. The same payloads
  now cost under 0.1 MB and under a millisecond, and the regression tests assert
  it *structurally* — bytes actually pulled from the reader, not wall-clock or
  RSS — through a budgeted reader: the 200 000-dimension case went from
  consuming 100 % of its 400 KB payload to **17 bytes**.

  **The wire format is unchanged**, which matters because the crate is
  published. It is now pinned token by token in both directions, and that
  pinning test passes against the *previous* implementation as well — which is
  the proof, rather than an assertion of intent.

- **The cached hand counter could desynchronise, and then underflow, on 32-bit
  targets.** `Qi` caches `hand_pieces` beside the two hands, and
  `apply_hand_diff` maintained it with a `saturating_add` independent of the
  per-piece slot's own. `hand_pieces` sums *both* hands, so it reaches
  `usize::MAX` first; once saturated it no longer described the hands, and
  because `check_cardinality` runs only at the end of a call, every later change
  in that same call read the drifted value back. A delta is an `i32`, so where
  `usize` is 32 bits — the width of `thumbv7em-none-eabi`, which this crate
  supports and CI builds for — **three deltas** reach the ceiling.

  Observed on `i686-unknown-linux-gnu`, debug: `panicked at src/qi.rs:311:
  attempt to subtract with overflow` — a panic inside a `no_std` crate whose
  point is to be embeddable. In release it wrapped silently instead, and six
  changes in one call produced a position reporting 2 pieces on a 2-square board
  while really holding 3, defeating the crate's headline invariant. On x86_64
  the same input is harmless (~2^33 deltas would be needed), which is why the
  suite never saw it.

  The running total, the per-piece slot and the removal now all use checked
  arithmetic, returning `Error::TooManyPieces` rather than saturating, so
  `hand_pieces` equals the sum of both hands after *every* step and no
  arithmetic in the function can panic at any pointer width.

### Added

- **A 32-bit CI job** (`i686-unknown-linux-gnu`). The counter bug was invisible
  to every existing job: `thumbv7em-none-eabi` has the right pointer width but
  cannot execute tests, and everything else is 64-bit. This is the job that
  would have caught it.
- **The README is now compiled.** A `#[cfg(doctest)]` `include_str!` runs its
  seven examples as doctests (2 doctests → 9). The first one, under
  "Construction", never compiled: it failed with `E0282: type annotations
  needed`, falling into precisely the trap the README documents two hundred
  lines further down. Fixed.
- A property test over randomised operation sequences (a deterministic
  xorshift64 driver — no new dependency): 300 sequences × 50 steps, recomputing
  both cached counters from scratch after every step, covering 5 514 successes
  and 9 486 rejections across all three error variants. It catches the counter
  bug independently on 32-bit.
- Tests pinning `Hash`/`Eq` consistency, that the route taken to a position does
  not change its identity, and that the shape is part of that identity.

### Changed

- **Hand decoding is now canonical, which rejects two payload shapes that used
  to be accepted.** A hand count of `0` is refused, and a piece listed twice in
  one hand is refused rather than silently summed. `Qi` drops a hand entry the
  moment it reaches zero and a hand *is* a map, so the serializer can never
  produce either form: decoding is now the exact inverse of encoding. This
  changes the accepted input set for hand-written payloads, hence the minor
  version bump.

### Documentation

The crate's promises were stronger than the code delivered; they now match.

- "safe to construct from untrusted input" and "no extra sanitization" are
  narrowed to what is actually guaranteed — the *shape and piece count* — and a
  new **"What the bounds do not cover"** section states plainly that `P` and `S`
  are unbounded: a caller choosing `String` can still be handed a 40 MB style
  string. The caps govern the collections, never the element types.
- `MAX_SQUARE_COUNT`'s claim that the cap holds board allocation "well below a
  megabyte for any fixed-size piece type" was false. Measured: `Option<String>`
  reaches 1.49 MiB and `Option<[u8; 32]>` 2.05 MiB. Replaced with the actual
  rule, `MAX_SQUARE_COUNT × size_of::<Option<P>>()`, and two measured anchors.
- `examples/basic.rs` printed `piece_count()` — board *plus* hands — under the
  label "pieces on board"; it now prints `board_piece_count()`.

## [0.1.0] — 2026-06-04

### Added

- Initial release: `Qi<P, S>`, an immutable, format-agnostic position model —
  a board, two hands, a style per player, and the turn — generic over the piece
  and style types, `no_std` over `alloc`, with no required dependencies and
  optional `serde` support.

[0.2.1]: https://github.com/sashite/qi.rs/compare/v0.2.0...v0.2.1
[0.2.0]: https://github.com/sashite/qi.rs/compare/v0.1.0...v0.2.0
[0.1.0]: https://github.com/sashite/qi.rs/releases/tag/v0.1.0
