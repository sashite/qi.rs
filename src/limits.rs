//! Resource bounds enforced on every position.
//!
//! These caps bound a position's own storage even on untrusted input: the
//! dimension count and per-dimension size bound the shape, and the total-square
//! cap bounds the board allocation — and, through the rule that a position never
//! holds more pieces than squares, the hands as well. They are validated when a
//! position is built, so a shape read from external data needs no pre-checking.
//!
//! What they do not bound is the piece and style types themselves. A position
//! caps how many `P` and `S` values it stores, never how large any one of them
//! is; see the [crate documentation](crate) for what that means for input you
//! do not control.

/// Maximum number of board dimensions (1D, 2D, or 3D).
pub const MAX_DIMENSIONS: usize = 3;

/// Maximum size of any single dimension.
pub const MAX_DIMENSION_SIZE: usize = 255;

/// Maximum total number of squares on a board.
///
/// Set to `255 * 255 = 65_025`: every square index fits in a `u16`, and the
/// bound is far above any real board (chess 64, shōgi 81, xiangqi 90, 3D
/// Raumschach 125). It is also what caps the board allocation, which is
/// `MAX_SQUARE_COUNT * size_of::<Option<P>>()` — about 127 KiB where an
/// `Option<P>` is two bytes wide, and just under a megabyte where it is sixteen.
/// That covers the board's own storage only: anything a `P` owns behind it is
/// not counted. A board whose dimensions multiply beyond this is rejected.
pub const MAX_SQUARE_COUNT: usize = 65_025;
