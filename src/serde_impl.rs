//! Optional `serde` support for [`Qi`].
//!
//! Serialization emits the logical position — shape, board, hands, styles, and
//! turn — with each hand encoded as a sequence of `(piece, count)` pairs rather
//! than a map, so the output is portable across formats that restrict map keys
//! to strings (JSON among them). The cached piece totals are not emitted; they
//! are re-derived on decode.
//!
//! Deserialization rebuilds the position through the validating constructor and
//! transformations, so a decoded [`Qi`] satisfies exactly the same invariants
//! (shape bounds, board/shape agreement, piece cardinality) as one built by
//! hand. A malformed or inconsistent payload is rejected with a serde error.
//!
//! # Bounded while decoding, not after
//!
//! The decoder is written by hand rather than derived onto an intermediate
//! struct, because a derived decode buffers each field in full and only then
//! checks it: a payload claiming a million dimensions costs a million elements
//! of memory before the cap of three rejects it. Here every bound is enforced
//! *as the sequence streams*, and the element that first breaks a bound is
//! refused by its seed — so it is never even decoded, and nothing after it is
//! read. The crate's promise that a `Qi` is safe to build from untrusted input
//! therefore holds for the decoder too, which matters most on the small targets
//! this crate supports.
//!
//! # Hands are decoded canonically
//!
//! A serialized hand is a `piece → count` map with every count at least one and
//! every piece listed once. The decoder requires exactly that: a count of zero
//! and a piece repeated within one hand are both rejected. This keeps decoding
//! the inverse of encoding — a payload has one reading, not a silently
//! accumulated one — and it is what makes the streaming bound on a hand sound,
//! since a total that must grow by at least one per entry bounds the number of
//! entries as well.
//!
//! Unknown fields are ignored, as they were before, so a payload carrying extra
//! keys still decodes.

use alloc::collections::BTreeMap;
use alloc::vec::Vec;
use core::convert::Infallible;
use core::fmt;
use core::marker::PhantomData;

use serde::de::{self, DeserializeSeed, Error as _, IgnoredAny, MapAccess, SeqAccess, Visitor};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::{Error, Player, Qi, MAX_DIMENSIONS, MAX_DIMENSION_SIZE, MAX_SQUARE_COUNT};

// The wire field names. They also appear in `duplicate field` and `missing
// field` diagnostics, so each is declared once and used everywhere.
const SHAPE: &str = "shape";
const BOARD: &str = "board";
const FIRST_HAND: &str = "first_hand";
const SECOND_HAND: &str = "second_hand";
const FIRST_STYLE: &str = "first_style";
const SECOND_STYLE: &str = "second_style";
const TURN: &str = "turn";

/// The wire fields, in the order the serialized form emits them.
const FIELDS: &[&str] = &[
    SHAPE,
    BOARD,
    FIRST_HAND,
    SECOND_HAND,
    FIRST_STYLE,
    SECOND_STYLE,
    TURN,
];

/// The struct name announced to the deserializer.
///
/// Self-describing formats such as JSON ignore it, but `serde_test` and any
/// format that keys on the name do not. It is the name of the intermediate
/// struct this hand-written decoder replaced, so the accepted encoding is
/// unchanged; renaming it would be a wire-format break.
const STRUCT_NAME: &str = "QiIn";

/// What a sequence-form payload must contain, worded as the derived decoder
/// worded it so `invalid length` errors read the same.
const EXPECTING_SEQ: &str = "struct QiIn with 7 elements";

/// Reported when the board length and the shape cannot describe one board.
const BOARD_SHAPE_MISMATCH: &str = "serialized board length does not match the shape";

/// Reported for a hand count too large to be a positive `i32` delta (and that
/// would, in any case, exceed the board's capacity).
const HAND_COUNT_TOO_LARGE: &str = "hand count is too large";

/// Reported for a hand entry that holds no copies of its piece.
const HAND_COUNT_ZERO: &str = "hand count must be at least 1";

/// Reported for a piece listed more than once in the same hand.
const HAND_DUPLICATE_PIECE: &str = "hand lists the same piece twice";

/// Borrowed wire form, used for serialization (no clones of `P` or `S`).
#[derive(Serialize)]
struct QiOut<'a, P, S> {
    shape: &'a [usize],
    board: &'a [Option<P>],
    first_hand: Vec<(&'a P, usize)>,
    second_hand: Vec<(&'a P, usize)>,
    first_style: &'a S,
    second_style: &'a S,
    turn: Player,
}

impl<P: Serialize, S: Serialize> Serialize for Qi<P, S> {
    fn serialize<Sr>(&self, serializer: Sr) -> Result<Sr::Ok, Sr::Error>
    where
        Sr: Serializer,
    {
        QiOut {
            shape: self.shape(),
            board: self.board(),
            first_hand: self.first_hand().collect(),
            second_hand: self.second_hand().collect(),
            first_style: self.first_style(),
            second_style: self.second_style(),
            turn: self.turn(),
        }
        .serialize(serializer)
    }
}

impl<'de, P, S> Deserialize<'de> for Qi<P, S>
where
    P: Ord + Deserialize<'de>,
    S: Deserialize<'de>,
{
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        deserializer.deserialize_struct(STRUCT_NAME, FIELDS, QiVisitor(PhantomData))
    }
}

/// Streams the wire form of a position into a validated [`Qi`].
struct QiVisitor<P, S>(PhantomData<fn() -> Qi<P, S>>);

impl<'de, P, S> Visitor<'de> for QiVisitor<P, S>
where
    P: Ord + Deserialize<'de>,
    S: Deserialize<'de>,
{
    type Value = Qi<P, S>;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "struct {STRUCT_NAME}")
    }

    fn visit_seq<A>(self, mut seq: A) -> Result<Self::Value, A::Error>
    where
        A: SeqAccess<'de>,
    {
        // The sequence form lists the fields in declaration order, so the shape
        // is always known by the time the board arrives and can bound it.
        let shape = seq
            .next_element_seed(ShapeSeed)?
            .ok_or_else(|| A::Error::invalid_length(0, &EXPECTING_SEQ))?;
        let board = seq
            .next_element_seed(BoardSeed::bounded_by(Some(shape.as_slice())))?
            .ok_or_else(|| A::Error::invalid_length(1, &EXPECTING_SEQ))?;
        let first_hand = seq
            .next_element_seed(HandSeed::bounded_by(Some(shape.as_slice())))?
            .ok_or_else(|| A::Error::invalid_length(2, &EXPECTING_SEQ))?;
        let second_hand = seq
            .next_element_seed(HandSeed::bounded_by(Some(shape.as_slice())))?
            .ok_or_else(|| A::Error::invalid_length(3, &EXPECTING_SEQ))?;
        let first_style = seq
            .next_element()?
            .ok_or_else(|| A::Error::invalid_length(4, &EXPECTING_SEQ))?;
        let second_style = seq
            .next_element()?
            .ok_or_else(|| A::Error::invalid_length(5, &EXPECTING_SEQ))?;
        let turn = seq
            .next_element()?
            .ok_or_else(|| A::Error::invalid_length(6, &EXPECTING_SEQ))?;

        assemble(
            &shape,
            board,
            first_hand,
            second_hand,
            first_style,
            second_style,
            turn,
        )
    }

    fn visit_map<A>(self, mut map: A) -> Result<Self::Value, A::Error>
    where
        A: MapAccess<'de>,
    {
        let mut shape: Option<Vec<usize>> = None;
        let mut board: Option<Vec<Option<P>>> = None;
        let mut first_hand: Option<BTreeMap<P, i32>> = None;
        let mut second_hand: Option<BTreeMap<P, i32>> = None;
        let mut first_style: Option<S> = None;
        let mut second_style: Option<S> = None;
        let mut turn: Option<Player> = None;

        while let Some(field) = map.next_key()? {
            match field {
                Field::Shape => {
                    if shape.is_some() {
                        return Err(A::Error::duplicate_field(SHAPE));
                    }
                    shape = Some(map.next_value_seed(ShapeSeed)?);
                }
                Field::Board => {
                    if board.is_some() {
                        return Err(A::Error::duplicate_field(BOARD));
                    }
                    // A payload may order its keys freely, so the shape is used
                    // as the board's bound only when it has already arrived.
                    board = Some(map.next_value_seed(BoardSeed::bounded_by(shape.as_deref()))?);
                }
                Field::FirstHand => {
                    if first_hand.is_some() {
                        return Err(A::Error::duplicate_field(FIRST_HAND));
                    }
                    first_hand = Some(map.next_value_seed(HandSeed::bounded_by(shape.as_deref()))?);
                }
                Field::SecondHand => {
                    if second_hand.is_some() {
                        return Err(A::Error::duplicate_field(SECOND_HAND));
                    }
                    second_hand =
                        Some(map.next_value_seed(HandSeed::bounded_by(shape.as_deref()))?);
                }
                Field::FirstStyle => {
                    if first_style.is_some() {
                        return Err(A::Error::duplicate_field(FIRST_STYLE));
                    }
                    first_style = Some(map.next_value()?);
                }
                Field::SecondStyle => {
                    if second_style.is_some() {
                        return Err(A::Error::duplicate_field(SECOND_STYLE));
                    }
                    second_style = Some(map.next_value()?);
                }
                Field::Turn => {
                    if turn.is_some() {
                        return Err(A::Error::duplicate_field(TURN));
                    }
                    turn = Some(map.next_value()?);
                }
                // Skipped rather than buffered, so an unknown key carrying a
                // huge value costs nothing to ignore.
                Field::Ignored => {
                    map.next_value::<IgnoredAny>()?;
                }
            }
        }

        assemble(
            &shape.ok_or_else(|| A::Error::missing_field(SHAPE))?,
            board.ok_or_else(|| A::Error::missing_field(BOARD))?,
            first_hand.ok_or_else(|| A::Error::missing_field(FIRST_HAND))?,
            second_hand.ok_or_else(|| A::Error::missing_field(SECOND_HAND))?,
            first_style.ok_or_else(|| A::Error::missing_field(FIRST_STYLE))?,
            second_style.ok_or_else(|| A::Error::missing_field(SECOND_STYLE))?,
            turn.ok_or_else(|| A::Error::missing_field(TURN))?,
        )
    }
}

/// Rebuilds the position from its decoded parts.
///
/// The streaming bounds above only reject what provably cannot be a position;
/// the constructor and the transformations remain the authority on every
/// invariant, so a decoded position is validated exactly like a hand-built one.
fn assemble<P, S, E>(
    shape: &[usize],
    board: Vec<Option<P>>,
    first_hand: BTreeMap<P, i32>,
    second_hand: BTreeMap<P, i32>,
    first_style: S,
    second_style: S,
    turn: Player,
) -> Result<Qi<P, S>, E>
where
    P: Ord,
    E: de::Error,
{
    let qi = Qi::new(shape, first_style, second_style).map_err(E::custom)?;

    if board.len() != qi.square_count() {
        return Err(E::custom(BOARD_SHAPE_MISMATCH));
    }

    let placements = board
        .into_iter()
        .enumerate()
        .filter(|(_, square)| square.is_some());
    let qi = qi.board_diff(placements).map_err(E::custom)?;
    let qi = qi.first_hand_diff(first_hand).map_err(E::custom)?;
    let qi = qi.second_hand_diff(second_hand).map_err(E::custom)?;

    Ok(qi.with_turn(turn))
}

/// Decodes the `shape` field, checking every shape bound per element.
///
/// A dimension is validated as it arrives and the running square count as it
/// grows, so a shape that cannot describe a board is refused at the first
/// element that proves it: the element after [`MAX_DIMENSIONS`], the first size
/// outside `1..=`[`MAX_DIMENSION_SIZE`], or the element whose product passes
/// [`MAX_SQUARE_COUNT`]. Because a shape that decodes is therefore one
/// [`Qi::new`] accepts, its square count is a trustworthy bound for the board.
struct ShapeSeed;

impl<'de> DeserializeSeed<'de> for ShapeSeed {
    type Value = Vec<usize>;

    fn deserialize<D>(self, deserializer: D) -> Result<Self::Value, D::Error>
    where
        D: Deserializer<'de>,
    {
        deserializer.deserialize_seq(self)
    }
}

impl<'de> Visitor<'de> for ShapeSeed {
    type Value = Vec<usize>;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("a sequence")
    }

    fn visit_seq<A>(self, mut seq: A) -> Result<Self::Value, A::Error>
    where
        A: SeqAccess<'de>,
    {
        let mut shape =
            Vec::with_capacity(cautious_capacity::<usize>(seq.size_hint(), MAX_DIMENSIONS));
        let mut squares: usize = 1;

        while shape.len() < MAX_DIMENSIONS {
            let Some(size) = seq.next_element::<usize>()? else {
                return Ok(shape);
            };
            if size == 0 {
                return Err(A::Error::custom(Error::DimensionTooSmall));
            }
            if size > MAX_DIMENSION_SIZE {
                return Err(A::Error::custom(Error::DimensionTooLarge));
            }
            // Saturating rather than wrapping: a shape whose product cannot be
            // represented is over the cap either way.
            squares = squares.saturating_mul(size);
            if squares > MAX_SQUARE_COUNT {
                return Err(A::Error::custom(Error::TooManySquares));
            }
            shape.push(size);
        }

        // An empty shape is left to `Qi::new` to report, so the only thing that
        // can still be wrong here is a fourth dimension.
        refuse_more(&mut seq, Error::TooManyDimensions)?;
        Ok(shape)
    }
}

/// Decodes the `board` field, refusing more squares than a position can hold.
///
/// The bound is the exact square count of the shape whenever the shape has
/// already been decoded — always, in the sequence form and in the field order
/// the serializer emits — and [`MAX_SQUARE_COUNT`] otherwise, since no shape
/// this crate accepts describes more squares than that. A board longer than its
/// bound cannot agree with any shape, which is the same rejection the length
/// check in [`assemble`] makes, only reached before the excess is allocated.
struct BoardSeed<P> {
    /// The largest number of squares this board may list.
    limit: usize,
    marker: PhantomData<fn() -> P>,
}

impl<P> BoardSeed<P> {
    /// Bounds a board by an already-decoded shape, or by the global square cap
    /// when the shape is not yet known.
    fn bounded_by(shape: Option<&[usize]>) -> Self {
        Self {
            limit: square_bound(shape),
            marker: PhantomData,
        }
    }
}

impl<'de, P: Deserialize<'de>> DeserializeSeed<'de> for BoardSeed<P> {
    type Value = Vec<Option<P>>;

    fn deserialize<D>(self, deserializer: D) -> Result<Self::Value, D::Error>
    where
        D: Deserializer<'de>,
    {
        deserializer.deserialize_seq(self)
    }
}

impl<'de, P: Deserialize<'de>> Visitor<'de> for BoardSeed<P> {
    type Value = Vec<Option<P>>;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("a sequence")
    }

    fn visit_seq<A>(self, mut seq: A) -> Result<Self::Value, A::Error>
    where
        A: SeqAccess<'de>,
    {
        let mut board =
            Vec::with_capacity(cautious_capacity::<Option<P>>(seq.size_hint(), self.limit));

        while board.len() < self.limit {
            let Some(square) = seq.next_element()? else {
                return Ok(board);
            };
            board.push(square);
        }

        refuse_more(&mut seq, BOARD_SHAPE_MISMATCH)?;
        Ok(board)
    }
}

/// Decodes one hand into the `(piece, delta)` form the hand transformations
/// take, keeping it canonical and bounded.
///
/// Every entry must hold at least one copy and no piece may appear twice, which
/// is exactly what the serializer emits. Requiring it makes decoding the
/// inverse of encoding, and it is what makes the bound here sound: since the
/// running total grows by at least one per entry, a cap on the total is also a
/// cap on the number of entries.
///
/// A position may not hold more pieces than it has squares, so one hand alone
/// may not either. The bound is the shape's square count once the shape has
/// been decoded, and [`MAX_SQUARE_COUNT`] otherwise, since no board has more
/// squares than that. Either way it is the rejection
/// [`Qi::first_hand_diff`] already makes, reached before the excess is stored.
/// The two hands are still summed at the end, which is what catches a pair of
/// hands that are individually small enough but together are not.
///
/// There is no capacity to pre-allocate here: a `BTreeMap` grows node by node,
/// so a hostile size hint has nothing to inflate.
struct HandSeed<P> {
    /// The largest number of pieces this hand may hold.
    limit: usize,
    marker: PhantomData<fn() -> P>,
}

impl<P> HandSeed<P> {
    /// Bounds a hand by an already-decoded shape, or by the global square cap
    /// when the shape is not yet known.
    fn bounded_by(shape: Option<&[usize]>) -> Self {
        Self {
            limit: square_bound(shape),
            marker: PhantomData,
        }
    }
}

impl<'de, P: Ord + Deserialize<'de>> DeserializeSeed<'de> for HandSeed<P> {
    type Value = BTreeMap<P, i32>;

    fn deserialize<D>(self, deserializer: D) -> Result<Self::Value, D::Error>
    where
        D: Deserializer<'de>,
    {
        deserializer.deserialize_seq(self)
    }
}

impl<'de, P: Ord + Deserialize<'de>> Visitor<'de> for HandSeed<P> {
    type Value = BTreeMap<P, i32>;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("a sequence")
    }

    fn visit_seq<A>(self, mut seq: A) -> Result<Self::Value, A::Error>
    where
        A: SeqAccess<'de>,
    {
        let mut hand = BTreeMap::new();
        let mut total: usize = 0;

        while let Some((piece, count)) = seq.next_element::<(P, usize)>()? {
            // Checked before the total, so an absurd count keeps reporting the
            // count as the problem rather than the position's cardinality.
            let delta = i32::try_from(count).map_err(|_| A::Error::custom(HAND_COUNT_TOO_LARGE))?;
            if delta == 0 {
                return Err(A::Error::custom(HAND_COUNT_ZERO));
            }
            total = total.saturating_add(count);
            if total > self.limit {
                return Err(A::Error::custom(Error::TooManyPieces));
            }
            if hand.insert(piece, delta).is_some() {
                return Err(A::Error::custom(HAND_DUPLICATE_PIECE));
            }
        }

        Ok(hand)
    }
}

/// The number of squares a decoded shape describes, or [`MAX_SQUARE_COUNT`]
/// when there is no usable shape yet.
///
/// A shape only reaches this point through [`ShapeSeed`], which has already
/// rejected every dimension outside `1..=`[`MAX_DIMENSION_SIZE`] and every
/// product above the cap, so the product here cannot overflow. An *empty* shape
/// does reach here, and must not be read as "no dimensions, therefore one
/// square": it is invalid, and `Qi::new` reports it far more clearly than a
/// length mismatch would, so it falls back to the global cap.
fn square_bound(shape: Option<&[usize]>) -> usize {
    shape
        .filter(|dims| !dims.is_empty())
        .map_or(MAX_SQUARE_COUNT, |dims| dims.iter().product())
}

/// Rejects the payload if the sequence still has an element.
///
/// The element is refused by the seed itself, so the decoder never asks for its
/// value: a payload that overruns a bound costs only the bytes up to the first
/// element that breaks it, however much follows.
fn refuse_more<'de, A, R>(seq: &mut A, reason: R) -> Result<(), A::Error>
where
    A: SeqAccess<'de>,
    R: fmt::Display,
{
    match seq.next_element_seed(Refuse(reason))? {
        // `Refuse` only ever fails, so this arm has no value to inspect.
        Some(never) => match never {},
        None => Ok(()),
    }
}

/// A seed that refuses the element it is handed, without decoding it.
struct Refuse<R>(R);

impl<'de, R: fmt::Display> DeserializeSeed<'de> for Refuse<R> {
    type Value = Infallible;

    fn deserialize<D>(self, _deserializer: D) -> Result<Self::Value, D::Error>
    where
        D: Deserializer<'de>,
    {
        Err(D::Error::custom(self.0))
    }
}

/// The capacity to pre-allocate for a sequence of at most `limit` elements.
///
/// The size hint comes from the payload, so it is never trusted on its own: it
/// is clamped by the crate's own bound on the sequence and by a fixed byte
/// budget, the discipline serde applies when it pre-allocates a `Vec`. An
/// honest payload still avoids re-allocating; a hostile one buys one bounded
/// allocation and nothing more.
fn cautious_capacity<T>(hint: Option<usize>, limit: usize) -> usize {
    /// The most a size hint alone may cause to be allocated, in bytes.
    const MAX_PREALLOC_BYTES: usize = 1024 * 1024;

    let element = size_of::<T>();
    if element == 0 {
        return 0;
    }
    hint.unwrap_or(0)
        .min(limit)
        .min(MAX_PREALLOC_BYTES / element)
}

/// One wire field, or a field this decoder does not know.
///
/// Unknown fields are ignored rather than rejected, as the derived decoder did,
/// so a payload carrying extra keys still decodes.
enum Field {
    Shape,
    Board,
    FirstHand,
    SecondHand,
    FirstStyle,
    SecondStyle,
    Turn,
    Ignored,
}

impl<'de> Deserialize<'de> for Field {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        deserializer.deserialize_identifier(FieldVisitor)
    }
}

/// Recognises a field by name, by byte string, or by position.
struct FieldVisitor;

impl Visitor<'_> for FieldVisitor {
    type Value = Field;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("field identifier")
    }

    fn visit_u64<E>(self, value: u64) -> Result<Self::Value, E>
    where
        E: de::Error,
    {
        Ok(match value {
            0 => Field::Shape,
            1 => Field::Board,
            2 => Field::FirstHand,
            3 => Field::SecondHand,
            4 => Field::FirstStyle,
            5 => Field::SecondStyle,
            6 => Field::Turn,
            _ => Field::Ignored,
        })
    }

    fn visit_str<E>(self, value: &str) -> Result<Self::Value, E>
    where
        E: de::Error,
    {
        Ok(match value {
            SHAPE => Field::Shape,
            BOARD => Field::Board,
            FIRST_HAND => Field::FirstHand,
            SECOND_HAND => Field::SecondHand,
            FIRST_STYLE => Field::FirstStyle,
            SECOND_STYLE => Field::SecondStyle,
            TURN => Field::Turn,
            _ => Field::Ignored,
        })
    }

    fn visit_bytes<E>(self, value: &[u8]) -> Result<Self::Value, E>
    where
        E: de::Error,
    {
        // Formats that hand field names over as bytes still spell them the same
        // way; anything that is not one of the names is simply not a field.
        match core::str::from_utf8(value) {
            Ok(name) => self.visit_str(name),
            Err(_) => Ok(Field::Ignored),
        }
    }
}
