//! Construction, shape validation, and position identity.

use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};

use sashite_qi::{Error, Player, Qi};

/// The hash a position produces, for checking `Hash` against `Eq`.
fn hash_of(pos: &Qi<&str, &str>) -> u64 {
    let mut hasher = DefaultHasher::new();
    pos.hash(&mut hasher);
    hasher.finish()
}

#[test]
fn empty_board_defaults() {
    let pos: Qi<&str, &str> = Qi::new(&[8, 8], "C", "c").unwrap();
    assert_eq!(pos.shape(), &[8, 8]);
    assert_eq!(pos.dimension_count(), 2);
    assert_eq!(pos.square_count(), 64);
    assert_eq!(pos.piece_count(), 0);
    assert_eq!(pos.turn(), Player::First);
    assert_eq!(pos.first_style(), &"C");
    assert_eq!(pos.second_style(), &"c");
    assert!(pos.board().iter().all(Option::is_none));
}

#[test]
fn dimensionality() {
    assert_eq!(
        Qi::<&str, &str>::new(&[8], "G", "g")
            .unwrap()
            .square_count(),
        8
    ); // 1D
    assert_eq!(
        Qi::<&str, &str>::new(&[5, 5, 5], "R", "r")
            .unwrap()
            .square_count(),
        125
    ); // 3D
}

#[test]
fn shape_errors() {
    assert_eq!(Qi::<&str, &str>::new(&[], "C", "c"), Err(Error::EmptyShape));
    assert_eq!(
        Qi::<&str, &str>::new(&[8, 8, 8, 8], "C", "c"),
        Err(Error::TooManyDimensions)
    );
    assert_eq!(
        Qi::<&str, &str>::new(&[8, 0], "C", "c"),
        Err(Error::DimensionTooSmall)
    );
    assert_eq!(
        Qi::<&str, &str>::new(&[256], "C", "c"),
        Err(Error::DimensionTooLarge)
    );
    // Total cap is 65_025 = 255 × 255; 255 × 255 × 2 exceeds it.
    assert_eq!(
        Qi::<&str, &str>::new(&[255, 255, 2], "C", "c"),
        Err(Error::TooManySquares)
    );
    // But the 2D maximum and a balanced 3D board are fine.
    assert!(Qi::<&str, &str>::new(&[255, 255], "C", "c").is_ok());
    assert!(Qi::<&str, &str>::new(&[40, 40, 40], "C", "c").is_ok());
}

#[test]
fn equality_and_clone() {
    let a = Qi::new(&[3, 3], "C", "c")
        .unwrap()
        .board_diff([(4, Some("K"))])
        .unwrap();
    let b = a.clone();
    assert_eq!(a, b);

    let c = a.clone().toggle();
    assert_ne!(a, c); // same board, different turn
}

/// Two positions that hold the same thing must be the same position, however
/// they were reached.
///
/// Equality is derived over every field, including two that are not part of what
/// a position *is*: the fixed-size dimension array, whose entries past the used
/// prefix belong to no dimension, and the two cached piece totals, which only
/// summarise the board and the hands. A stale entry in either would split one
/// logical position into two unequal values — and, because `Hash` is derived over
/// the same fields, into two different hashes as well.
#[test]
fn the_route_taken_does_not_change_the_position() {
    let direct = Qi::new(&[3, 3], "C", "c")
        .unwrap()
        .board_diff([(0, Some("R")), (4, Some("K"))])
        .unwrap()
        .first_hand_diff([("P", 2)])
        .unwrap()
        .with_turn(Player::Second);

    // The same end state, reached the long way round: a square written twice, a
    // piece placed and later cleared, and a hand piece added and taken back.
    let roundabout = Qi::new(&[3, 3], "C", "c")
        .unwrap()
        .board_diff([(4, Some("Q"))])
        .unwrap()
        .board_diff([(4, Some("K")), (8, Some("N"))])
        .unwrap()
        .first_hand_diff([("P", 5), ("B", 1)])
        .unwrap()
        .first_hand_diff([("P", -3), ("B", -1)])
        .unwrap()
        .board_diff([(8, None), (0, Some("R"))])
        .unwrap()
        .toggle();

    assert_eq!(direct, roundabout);
    assert_eq!(hash_of(&direct), hash_of(&roundabout));
    assert_eq!(direct.piece_count(), 4);
}

/// The shape is part of a position's identity, not just of its square count.
///
/// These three boards all hold four squares, so nothing but the recorded
/// dimensions tells them apart. The array behind `shape()` is a fixed three
/// entries wide and is zeroed before the used prefix is written, so a shape of
/// one dimension and a shape of two leave different arrays *and* different
/// dimension counts — which is what makes these compare unequal.
#[test]
fn shape_is_part_of_position_identity() {
    let flat: Qi<&str, &str> = Qi::new(&[4], "C", "c").unwrap();
    let row: Qi<&str, &str> = Qi::new(&[4, 1], "C", "c").unwrap();
    let square: Qi<&str, &str> = Qi::new(&[2, 2], "C", "c").unwrap();

    assert_eq!(flat.square_count(), 4);
    assert_eq!(row.square_count(), 4);
    assert_eq!(square.square_count(), 4);

    assert_ne!(flat, row);
    assert_ne!(flat, square);
    assert_ne!(row, square);

    // And the same shape, built again, is the same position down to its hash.
    for shape in [&[4usize][..], &[4, 1][..], &[2, 2][..]] {
        let once: Qi<&str, &str> = Qi::new(shape, "C", "c").unwrap();
        let twice: Qi<&str, &str> = Qi::new(shape, "C", "c").unwrap();
        assert_eq!(once.shape(), shape);
        assert_eq!(once, twice);
        assert_eq!(hash_of(&once), hash_of(&twice));
    }
}

/// `Hash` and `Eq` must agree: equal positions hash alike, and positions that
/// differ in any one component are not equal.
///
/// Both are derived over the whole struct, so this is really a check that the
/// struct holds nothing an equal pair could differ in — the concern the two
/// tests above address one field at a time, checked here across every pairing a
/// small corpus can make.
#[test]
fn hash_agrees_with_equality() {
    let base: Qi<&str, &str> = Qi::new(&[2, 2], "C", "c").unwrap();
    let corpus = [
        base.clone().board_diff([(0, Some("K"))]).unwrap(),
        // The same board, reached by writing one square twice.
        base.clone()
            .board_diff([(0, Some("Q")), (0, Some("K"))])
            .unwrap(),
        base.clone().board_diff([(1, Some("K"))]).unwrap(), // different square
        base.clone().board_diff([(0, Some("Q"))]).unwrap(), // different piece
        base.clone().first_hand_diff([("K", 1)]).unwrap(),  // in hand, not on board
        base.clone().second_hand_diff([("K", 1)]).unwrap(), // the other hand
        base.clone().toggle(),                              // different turn
        Qi::new(&[2, 2], "c", "C").unwrap(),                // styles swapped
        base.clone(),
    ];

    let mut equal_pairs = 0;
    for left in &corpus {
        for right in &corpus {
            if left == right {
                equal_pairs += 1;
                assert_eq!(
                    hash_of(left),
                    hash_of(right),
                    "equal positions must hash alike"
                );
            }
        }
    }

    // Entries 0 and 1 are one position by two routes; everything else in the
    // corpus is distinct. So the equal pairings are the nine self-pairs plus
    // that one pair counted in both directions.
    assert_eq!(equal_pairs, corpus.len() + 2);
}
