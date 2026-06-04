//! Construction, shape validation, and position identity.

use sashite_qi::{Error, Player, Qi};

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
