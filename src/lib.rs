//! # Qi — a position model for two-player board games
//!
//! `Qi` is an immutable, format-agnostic model of a board-game **position** as
//! defined by the [Sashité Game Protocol](https://sashite.dev/game-protocol/).
//! A position encodes exactly four things: a **board** of squares, two **hands**
//! of off-board pieces, a **style** per player, and the **turn**.
//!
//! ## Generic over pieces and styles
//!
//! Pieces and styles are type parameters, so `Qi` is independent of any
//! notation: the caller chooses how a piece and a style are represented (a typed
//! identifier, an interned id, a string, …). The Sashité notation crates plug in
//! their own token types; nothing here depends on them.
//!
//! ## Immutable, move-based transformations
//!
//! Transformations consume the position and return a new one, so they chain like
//! the protocol's value semantics while *moving* — not cloning — the underlying
//! storage. Clone a position explicitly to keep a snapshot.
//!
//! ## Bounded by construction
//!
//! Every board is bounded — at most [`MAX_DIMENSIONS`] dimensions, each at most
//! [`MAX_DIMENSION_SIZE`], at most [`MAX_SQUARE_COUNT`] squares — and the piece
//! count can never exceed the square count. Since a hand entry always holds at
//! least one piece, that second rule bounds the hands too: the two together keep
//! at most one entry per square. All of it is checked whenever a position is
//! built or transformed, so a shape and a piece count taken from untrusted input
//! need no sanitization of their own.
//!
//! ### What the bounds do not cover
//!
//! They bound how *many* pieces and styles a position stores, never how *large*
//! any one of them is. `P` and `S` are the caller's types, and a
//! `Qi<String, String>` will hold a forty-megabyte style string as readily as a
//! one-character one: the position's own storage stays capped while the values
//! behind it do not. A position built — or deserialized — from an untrusted
//! source is therefore bounded exactly as far as its `P` and `S` are. Where that
//! matters, choose a piece and style type that is bounded in itself (an enum, a
//! fixed-width identifier, an interning handle), or check the values before they
//! reach a `Qi`.
//!
//! ## Guarantees
//!
//! - **`no_std`.** The crate links only `core` and `alloc`.
//! - **No `unsafe`.** Built under a forbid-`unsafe` lint policy.
//! - **No required dependencies.** `serde` is an optional, off-by-default add-on.

#![no_std]

extern crate alloc;

mod error;
mod limits;
mod player;
mod qi;

#[cfg(feature = "serde")]
mod serde_impl;

pub use crate::error::Error;
pub use crate::limits::{MAX_DIMENSIONS, MAX_DIMENSION_SIZE, MAX_SQUARE_COUNT};
pub use crate::player::Player;
pub use crate::qi::Qi;

/// Compiles the README's examples as doctests.
///
/// The README is the first thing a reader runs, so its snippets are held to the
/// same standard as the ones in these docs: `cargo test --doc` builds and runs
/// them. The item exists only under `cfg(doctest)`, so it costs nothing in a
/// normal build and never appears in the rendered documentation.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
struct ReadmeDoctests;
