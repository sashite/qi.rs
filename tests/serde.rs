//! `serde` round-trip and validation tests (only built with the `serde` feature).
#![cfg(feature = "serde")]

use sashite_qi::{Player, Qi};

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
