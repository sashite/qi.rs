//! `serde` round-trip and validation tests (only built with the `serde` feature).
#![cfg(feature = "serde")]

use std::fmt::Write as _;
use std::io::{self, Read};

use sashite_qi::{Player, Qi, MAX_SQUARE_COUNT};

#[test]
fn player_canonical_tokens() {
    use serde_test::{assert_tokens, Token};
    assert_tokens(
        &Player::First,
        &[Token::UnitVariant {
            name: "Player",
            variant: "First",
        }],
    );
    assert_tokens(
        &Player::Second,
        &[Token::UnitVariant {
            name: "Player",
            variant: "Second",
        }],
    );
}

#[test]
fn qi_json_round_trip() {
    let pos = Qi::new(&[3, 3], "C".to_string(), "c".to_string())
        .unwrap()
        .board_diff([(4, Some("K".to_string())), (0, Some("r".to_string()))])
        .unwrap()
        .first_hand_diff([("P".to_string(), 2)])
        .unwrap()
        .second_hand_diff([("p".to_string(), 1)])
        .unwrap()
        .toggle();

    let json = serde_json::to_string(&pos).unwrap();
    let back: Qi<String, String> = serde_json::from_str(&json).unwrap();

    assert_eq!(pos, back);
    assert_eq!(back.turn(), Player::Second);
    assert_eq!(back.square(4), Some(&"K".to_string()));
    assert_eq!(back.first_hand_count(&"P".to_string()), 2);
}

#[test]
fn hands_serialize_as_pair_sequences() {
    // A piece type that does NOT serialize as a string would break a map-keyed
    // encoding; here we assert the hand is a JSON array of [piece, count] pairs.
    let pos = Qi::new(&[2, 2], "C".to_string(), "c".to_string())
        .unwrap()
        .first_hand_diff([("P".to_string(), 3)])
        .unwrap();
    let value: serde_json::Value = serde_json::to_value(&pos).unwrap();
    assert_eq!(value["first_hand"], serde_json::json!([["P", 3]]));
}

#[test]
fn rejects_board_shape_mismatch() {
    // Shape implies 4 squares; the board lists 3.
    let json = r#"{"shape":[2,2],"board":[null,null,null],"first_hand":[],"second_hand":[],"first_style":"C","second_style":"c","turn":"First"}"#;
    let res: Result<Qi<String, String>, _> = serde_json::from_str(json);
    assert!(res.is_err());
}

#[test]
fn rejects_too_many_pieces() {
    // One square, but a hand holds two pieces.
    let json = r#"{"shape":[1],"board":[null],"first_hand":[["P",2]],"second_hand":[],"first_style":"C","second_style":"c","turn":"First"}"#;
    let res: Result<Qi<String, String>, _> = serde_json::from_str(json);
    assert!(res.is_err());
}

#[test]
fn rejects_invalid_shape() {
    // Zero-sized dimension.
    let json = r#"{"shape":[0],"board":[],"first_hand":[],"second_hand":[],"first_style":"C","second_style":"c","turn":"First"}"#;
    let res: Result<Qi<String, String>, _> = serde_json::from_str(json);
    assert!(res.is_err());
}

// ---------------------------------------------------------------------------
// The wire format is published, so it is pinned rather than merely exercised.
// ---------------------------------------------------------------------------

/// The position the format tests encode and decode.
fn sample() -> Qi<String, String> {
    Qi::new(&[2, 2], "C".to_string(), "c".to_string())
        .unwrap()
        .board_diff([(1, Some("K".to_string()))])
        .unwrap()
        .first_hand_diff([("P".to_string(), 2)])
        .unwrap()
}

/// The canonical encoding, token by token, in the field order the serializer
/// emits.
fn sample_tokens(name: &'static str, end: serde_test::Token) -> Vec<serde_test::Token> {
    use serde_test::Token;
    vec![
        Token::Struct { name, len: 7 },
        Token::Str("shape"),
        Token::Seq { len: Some(2) },
        Token::U64(2),
        Token::U64(2),
        Token::SeqEnd,
        Token::Str("board"),
        Token::Seq { len: Some(4) },
        Token::None,
        Token::Some,
        Token::Str("K"),
        Token::None,
        Token::None,
        Token::SeqEnd,
        Token::Str("first_hand"),
        Token::Seq { len: Some(1) },
        Token::Tuple { len: 2 },
        Token::Str("P"),
        Token::U64(2),
        Token::TupleEnd,
        Token::SeqEnd,
        Token::Str("second_hand"),
        Token::Seq { len: Some(0) },
        Token::SeqEnd,
        Token::Str("first_style"),
        Token::Str("C"),
        Token::Str("second_style"),
        Token::Str("c"),
        Token::Str("turn"),
        Token::UnitVariant {
            name: "Player",
            variant: "First",
        },
        end,
    ]
}

#[test]
fn wire_format_is_pinned_token_by_token() {
    // The crate is published, so the encoding is a compatibility surface: it is
    // asserted whole, including the struct names, which `serde_test` checks and
    // which some formats put on the wire. The names differ by direction because
    // serialization and deserialization go through differently named shapes;
    // that asymmetry predates these tests and is preserved on purpose.
    serde_test::assert_ser_tokens(
        &sample(),
        &sample_tokens("QiOut", serde_test::Token::StructEnd),
    );
    serde_test::assert_de_tokens(
        &sample(),
        &sample_tokens("QiIn", serde_test::Token::StructEnd),
    );
}

#[test]
fn map_and_sequence_forms_are_both_accepted() {
    use serde_test::Token;

    // A struct may reach the decoder as a plain map...
    let mut as_map = sample_tokens("QiIn", Token::MapEnd);
    as_map[0] = Token::Map { len: Some(7) };
    serde_test::assert_de_tokens(&sample(), &as_map);

    // ...or as a bare sequence of its fields in declaration order, which is how
    // the compact formats encode it.
    serde_test::assert_de_tokens(
        &sample(),
        &[
            Token::Seq { len: Some(7) },
            Token::Seq { len: Some(2) },
            Token::U64(2),
            Token::U64(2),
            Token::SeqEnd,
            Token::Seq { len: Some(4) },
            Token::None,
            Token::Some,
            Token::Str("K"),
            Token::None,
            Token::None,
            Token::SeqEnd,
            Token::Seq { len: Some(1) },
            Token::Tuple { len: 2 },
            Token::Str("P"),
            Token::U64(2),
            Token::TupleEnd,
            Token::SeqEnd,
            Token::Seq { len: Some(0) },
            Token::SeqEnd,
            Token::Str("C"),
            Token::Str("c"),
            Token::UnitVariant {
                name: "Player",
                variant: "First",
            },
            Token::SeqEnd,
        ],
    );
}

#[test]
fn field_order_is_free_and_unknown_fields_are_ignored() {
    // Both were true of the derived decoder and stay true: a payload may order
    // its keys as it likes, and one carrying keys this version does not know
    // still decodes. The unknown value is skipped, not collected, so it costs
    // no storage however large it is.
    let json = r#"{"turn":"Second","extra":[1,2,3],"second_style":"c","first_style":"C","second_hand":[],"first_hand":[["P",2]],"board":[null,"K",null,null],"shape":[2,2]}"#;
    let decoded: Qi<String, String> = serde_json::from_str(json).unwrap();

    assert_eq!(decoded, sample().toggle());
}

// ---------------------------------------------------------------------------
// Hands are decoded canonically: these two rejections are deliberate choices.
// ---------------------------------------------------------------------------

#[test]
fn a_hand_count_of_zero_is_rejected() {
    // Deliberate, and stricter than the decoder this replaced, which accepted a
    // zero count as a no-op. A serialized hand never carries one — `Qi` drops an
    // entry as soon as it reaches zero — so nothing this crate emits is
    // affected, and rejecting it is what makes the streaming bound on a hand
    // sound: every entry must now add at least one piece, so a cap on the total
    // is also a cap on the number of entries.
    let json = r#"{"shape":[2,2],"board":[null,null,null,null],"first_hand":[["P",0]],"second_hand":[],"first_style":"C","second_style":"c","turn":"First"}"#;
    let error = decode_error(json);

    assert!(
        error.starts_with("hand count must be at least 1"),
        "{error}"
    );
}

#[test]
fn a_piece_listed_twice_in_one_hand_is_rejected() {
    // Deliberate, and also stricter: the decoder this replaced summed repeated
    // entries, so `[["P",1],["P",1]]` silently decoded as two pieces. A hand is
    // a map, so the serializer cannot produce a repeat; a payload that does is
    // ambiguous, and saying so keeps decoding the exact inverse of encoding.
    let json = r#"{"shape":[2,2],"board":[null,null,null,null],"first_hand":[["P",1],["P",1]],"second_hand":[],"first_style":"C","second_style":"c","turn":"First"}"#;
    let error = decode_error(json);

    assert!(
        error.starts_with("hand lists the same piece twice"),
        "{error}"
    );
}

#[test]
fn hand_entries_need_not_be_sorted() {
    // Only repeats are refused. A payload is free to list a hand in any order,
    // as it was before, and the decoded hand is the same either way.
    let json = r#"{"shape":[2,2],"board":[null,null,null,null],"first_hand":[["b",1],["a",1]],"second_hand":[],"first_style":"C","second_style":"c","turn":"First"}"#;
    let decoded: Qi<String, String> = serde_json::from_str(json).unwrap();

    assert_eq!(decoded.first_hand_count(&"a".to_string()), 1);
    assert_eq!(decoded.first_hand_count(&"b".to_string()), 1);
    assert_eq!(decoded.hand_piece_count(), 2);
}

// ---------------------------------------------------------------------------
// Bounds are enforced while the payload streams, not after it is buffered.
// ---------------------------------------------------------------------------

/// The most a bounded decode is allowed to pull from the reader below.
///
/// The payloads it guards are megabytes long, and the decoder needs tens of
/// bytes of them, so the margin absorbs any buffering `serde_json` may do
/// without weakening the claim.
const READER_BUDGET: usize = 64 * 1024;

/// A reader that serves a payload and then refuses to serve any more.
///
/// This turns "how much of the payload did the decoder actually need?" into a
/// structural fact rather than a timing or memory measurement: a decoder that
/// enforces its bounds while streaming stops far short of the budget and the
/// payload's own error surfaces, while one that buffers the payload first runs
/// into the budget and surfaces an I/O error instead.
struct Budgeted<'a> {
    rest: &'a [u8],
    served: usize,
    budget: usize,
}

impl Read for Budgeted<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.served >= self.budget {
            return Err(io::Error::other("reader budget exhausted"));
        }
        let take = buf
            .len()
            .min(self.rest.len())
            .min(self.budget - self.served);
        buf[..take].copy_from_slice(&self.rest[..take]);
        self.rest = &self.rest[take..];
        self.served += take;
        Ok(take)
    }
}

/// Decodes a payload that must be rejected, returning the error message.
fn decode_error(json: &str) -> String {
    serde_json::from_str::<Qi<String, String>>(json)
        .expect_err("payload must be rejected")
        .to_string()
}

/// Decodes a payload that must be rejected through a budgeted reader, returning
/// the error message and the number of bytes the decoder actually pulled.
fn decode_error_budgeted(json: &str) -> (String, usize) {
    let mut reader = Budgeted {
        rest: json.as_bytes(),
        served: 0,
        budget: READER_BUDGET,
    };
    let error = serde_json::from_reader::<_, Qi<String, String>>(&mut reader)
        .expect_err("payload must be rejected")
        .to_string();
    (error, reader.served)
}

/// A payload whose `shape` lists `dimensions` dimensions and is otherwise well
/// formed.
fn payload_with_dimensions(dimensions: usize) -> String {
    let dims = "1,".repeat(dimensions);
    format!(
        r#"{{"shape":[{}],"board":[null],"first_hand":[],"second_hand":[],"first_style":"C","second_style":"c","turn":"First"}}"#,
        dims.trim_end_matches(',')
    )
}

/// A payload whose `board` lists `squares` squares, after a shape describing
/// four of them.
fn payload_with_squares(squares: usize) -> String {
    let board = "null,".repeat(squares);
    format!(
        r#"{{"shape":[2,2],"board":[{}],"first_hand":[],"second_hand":[],"first_style":"C","second_style":"c","turn":"First"}}"#,
        board.trim_end_matches(',')
    )
}

/// A payload whose first hand lists `entries` distinct pieces, one copy each,
/// on a board of four squares.
fn payload_with_hand_entries(entries: usize) -> String {
    let mut hand = String::new();
    for piece in 0..entries {
        write!(hand, r#"["p{piece}",1],"#).unwrap();
    }
    format!(
        r#"{{"shape":[2,2],"board":[null,null,null,null],"first_hand":[{}],"second_hand":[],"first_style":"C","second_style":"c","turn":"First"}}"#,
        hand.trim_end_matches(',')
    )
}

#[test]
fn a_shape_far_over_the_cap_is_rejected_without_reading_the_payload() {
    // Measured against the decoder this replaced: a 200_000-dimension payload
    // was read to its last byte (400_107 of 400_107) and every element was
    // allocated before the cap of three rejected it; an 8_000_000-dimension one
    // cost 16 MB of payload and about 2 seconds. The cap is three, so nothing
    // past the fourth dimension can matter.
    let json = payload_with_dimensions(600_000);
    assert!(json.len() > 1_000_000, "payload is {} bytes", json.len());

    let (error, served) = decode_error_budgeted(&json);

    assert!(
        error.starts_with("shape exceeds the maximum number of dimensions"),
        "{error}"
    );
    assert!(
        served < READER_BUDGET,
        "read {served} bytes of a {}-byte payload",
        json.len()
    );
}

#[test]
fn a_board_far_over_the_shape_is_rejected_without_reading_the_payload() {
    // Same measurement on the board: 1_000_110 of 1_000_110 bytes read, and a
    // 40 MB payload peaked 61 MB above its own size before being rejected. The
    // shape here describes four squares, so the fifth ends it.
    let json = payload_with_squares(500_000);
    assert!(json.len() > 1_000_000, "payload is {} bytes", json.len());

    let (error, served) = decode_error_budgeted(&json);

    assert!(
        error.starts_with("serialized board length does not match the shape"),
        "{error}"
    );
    assert!(
        served < READER_BUDGET,
        "read {served} bytes of a {}-byte payload",
        json.len()
    );
}

#[test]
fn a_hand_far_over_the_board_is_rejected_without_reading_the_payload() {
    // And on a hand: 2_689_319 of 2_689_319 bytes read, 80 MB of transient
    // storage. A board of four squares cannot be joined by a fifth held piece.
    let json = payload_with_hand_entries(100_000);
    assert!(json.len() > 1_000_000, "payload is {} bytes", json.len());

    let (error, served) = decode_error_budgeted(&json);

    assert!(
        error.starts_with("the number of pieces exceeds the number of squares"),
        "{error}"
    );
    assert!(
        served < READER_BUDGET,
        "read {served} bytes of a {}-byte payload",
        json.len()
    );
}

#[test]
fn a_hand_of_zero_counts_is_rejected_without_reading_the_payload() {
    // This payload used to be *accepted*: every count was a no-op, so a hand of
    // a million entries decoded to an empty hand after being materialised in
    // full. Refusing a zero count ends it at the first entry instead.
    let json = payload_with_hand_entries(100_000).replace(",1]", ",0]");
    assert!(json.len() > 1_000_000, "payload is {} bytes", json.len());

    let (error, served) = decode_error_budgeted(&json);

    assert!(
        error.starts_with("hand count must be at least 1"),
        "{error}"
    );
    assert!(
        served < READER_BUDGET,
        "read {served} bytes of a {}-byte payload",
        json.len()
    );
}

#[test]
fn a_board_that_arrives_before_its_shape_is_still_bounded() {
    // A payload may put `board` first, leaving no shape to bound it. The global
    // square cap takes over, so the decode is still bounded — by the largest
    // board this crate allows rather than by the payload.
    let board = "null,".repeat(500_000);
    let json = format!(
        r#"{{"board":[{}],"shape":[2,2],"first_hand":[],"second_hand":[],"first_style":"C","second_style":"c","turn":"First"}}"#,
        board.trim_end_matches(',')
    );

    let mut reader = Budgeted {
        rest: json.as_bytes(),
        served: 0,
        // Room for the cap's worth of squares (five bytes each) and no more.
        budget: 8 * MAX_SQUARE_COUNT,
    };
    let error = serde_json::from_reader::<_, Qi<String, String>>(&mut reader)
        .expect_err("payload must be rejected")
        .to_string();

    assert!(
        error.starts_with("serialized board length does not match the shape"),
        "{error}"
    );
    assert!(
        reader.served < json.len() / 2,
        "read {} bytes of a {}-byte payload",
        reader.served,
        json.len()
    );
}

#[test]
fn the_element_that_breaks_a_bound_is_never_decoded() {
    // The fourth dimension is not a number at all. A decoder that collects the
    // sequence and checks afterwards reports the type error — the one this
    // replaced said `invalid type: string "boom", expected usize` — while one
    // that stops at the cap never asks for the element's value.
    let error = decode_error(
        r#"{"shape":[1,1,1,"boom"],"board":[null],"first_hand":[],"second_hand":[],"first_style":"C","second_style":"c","turn":"First"}"#,
    );
    assert!(
        error.starts_with("shape exceeds the maximum number of dimensions"),
        "{error}"
    );

    // Likewise for the square after the last one the shape describes: the
    // decoder never learns that it is a number where a piece belongs.
    let error = decode_error(
        r#"{"shape":[1],"board":[null,12345],"first_hand":[],"second_hand":[],"first_style":"C","second_style":"c","turn":"First"}"#,
    );
    assert!(
        error.starts_with("serialized board length does not match the shape"),
        "{error}"
    );
}

#[test]
fn the_bounds_reject_only_what_no_position_could_satisfy() {
    // The streaming bounds must not narrow what decodes. A board that fills its
    // shape exactly is still accepted...
    let exact = payload_with_squares(4);
    let decoded: Qi<String, String> = serde_json::from_str(&exact).unwrap();
    assert_eq!(decoded.square_count(), 4);

    // ...as is the largest board this crate allows...
    let board = "null,".repeat(MAX_SQUARE_COUNT);
    let json = format!(
        r#"{{"shape":[255,255],"board":[{}],"first_hand":[],"second_hand":[],"first_style":"C","second_style":"c","turn":"First"}}"#,
        board.trim_end_matches(',')
    );
    let decoded: Qi<String, String> = serde_json::from_str(&json).unwrap();
    assert_eq!(decoded.square_count(), MAX_SQUARE_COUNT);

    // ...one square more does not, as it did not before.
    let board = "null,".repeat(MAX_SQUARE_COUNT + 1);
    let json = format!(
        r#"{{"shape":[255,255],"board":[{}],"first_hand":[],"second_hand":[],"first_style":"C","second_style":"c","turn":"First"}}"#,
        board.trim_end_matches(',')
    );
    let error = decode_error(&json);
    assert!(
        error.starts_with("serialized board length does not match the shape"),
        "{error}"
    );

    // A hand may hold exactly as many pieces as the board has squares...
    let json = r#"{"shape":[2,2],"board":[null,null,null,null],"first_hand":[["P",4]],"second_hand":[],"first_style":"C","second_style":"c","turn":"First"}"#;
    let decoded: Qi<String, String> = serde_json::from_str(json).unwrap();
    assert_eq!(decoded.hand_piece_count(), 4);

    // ...and no more, whether the excess is in one hand or split across two.
    let json = r#"{"shape":[2,2],"board":[null,null,null,null],"first_hand":[["P",5]],"second_hand":[],"first_style":"C","second_style":"c","turn":"First"}"#;
    let error = decode_error(json);
    assert!(
        error.starts_with("the number of pieces exceeds the number of squares"),
        "{error}"
    );

    let json = r#"{"shape":[2,2],"board":[null,null,null,null],"first_hand":[["P",3]],"second_hand":[["p",3]],"first_style":"C","second_style":"c","turn":"First"}"#;
    let error = decode_error(json);
    assert!(
        error.starts_with("the number of pieces exceeds the number of squares"),
        "{error}"
    );
}

#[test]
fn every_previously_rejected_payload_is_still_rejected() {
    // One case per rejection the decoder makes, so a future change to the
    // streaming bounds cannot quietly drop one. The messages are asserted, not
    // just the failure, because they are what a caller sees.
    let cases: [(&str, &str); 11] = [
        (
            "shape must have at least one dimension",
            r#"{"shape":[],"board":[],"first_hand":[],"second_hand":[],"first_style":"C","second_style":"c","turn":"First"}"#,
        ),
        (
            "shape exceeds the maximum number of dimensions",
            r#"{"shape":[2,2,2,2],"board":[],"first_hand":[],"second_hand":[],"first_style":"C","second_style":"c","turn":"First"}"#,
        ),
        (
            "a dimension size must be at least 1",
            r#"{"shape":[0],"board":[],"first_hand":[],"second_hand":[],"first_style":"C","second_style":"c","turn":"First"}"#,
        ),
        (
            "a dimension size exceeds the maximum",
            r#"{"shape":[256],"board":[],"first_hand":[],"second_hand":[],"first_style":"C","second_style":"c","turn":"First"}"#,
        ),
        (
            "the board exceeds the maximum number of squares",
            r#"{"shape":[255,255,255],"board":[],"first_hand":[],"second_hand":[],"first_style":"C","second_style":"c","turn":"First"}"#,
        ),
        (
            "serialized board length does not match the shape",
            r#"{"shape":[2,2],"board":[null,null,null],"first_hand":[],"second_hand":[],"first_style":"C","second_style":"c","turn":"First"}"#,
        ),
        (
            "the number of pieces exceeds the number of squares",
            r#"{"shape":[1],"board":["a"],"first_hand":[["P",1]],"second_hand":[],"first_style":"C","second_style":"c","turn":"First"}"#,
        ),
        (
            "duplicate field `shape`",
            r#"{"shape":[1],"shape":[1],"board":[null],"first_hand":[],"second_hand":[],"first_style":"C","second_style":"c","turn":"First"}"#,
        ),
        (
            "missing field `turn`",
            r#"{"shape":[1],"board":[null],"first_hand":[],"second_hand":[],"first_style":"C","second_style":"c"}"#,
        ),
        ("invalid type: integer `42`, expected struct QiIn", "42"),
        (
            "invalid length 6, expected struct QiIn with 7 elements",
            r#"[[2,2],[null,null,null,null],[],[],"C","c"]"#,
        ),
    ];

    for (expected, json) in cases {
        let error = decode_error(json);
        assert!(error.starts_with(expected), "{json}\n  got: {error}");
    }
}

/// A hand count too large to be a `usize` must be refused — but *which* layer
/// refuses it is pointer-width dependent, so this case is asserted separately
/// from the fixed-message table above.
///
/// `99_999_999_999` fits a 64-bit `usize`, so the crate's own conversion to the
/// `i32` delta is what rejects it there; on a 32-bit target (the width of
/// `thumbv7em-none-eabi`, which CI builds for) it does not fit `usize` at all
/// and the data format rejects it first, with its own wording. Pinning either
/// message alone makes the suite pass on one width and fail on the other, which
/// is exactly what it did before this was split out.
#[test]
fn a_hand_count_too_large_for_the_platform_is_refused_whichever_layer_catches_it() {
    let error = decode_error(
        r#"{"shape":[2,2],"board":[null,null,null,null],"first_hand":[["P",99999999999]],"second_hand":[],"first_style":"C","second_style":"c","turn":"First"}"#,
    );
    assert!(
        error.starts_with("hand count is too large") || error.contains("expected usize"),
        "the count must be refused by one layer or the other, got: {error}"
    );
}
