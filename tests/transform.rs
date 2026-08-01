//! Board and hand transformations, turn handling, and generic piece types.

use sashite_qi::{Error, Player, Qi};

/// Recomputes both cached totals from what a position actually holds and checks
/// them against what it reports.
///
/// `board_pieces` and `hand_pieces` are caches: nothing in the type's shape
/// forces them to agree with the board and the hands they summarise, so every
/// test that produces a position runs it past this. A cache that has drifted is
/// not a cosmetic problem — the cardinality bound the crate promises is enforced
/// against these numbers, so an undercount lets a position hold more pieces than
/// it has squares.
fn assert_counters_are_exact<S>(pos: &Qi<&str, S>) {
    let on_board = pos.board().iter().filter(|square| square.is_some()).count();
    let in_hands = pos.first_hand().map(|(_, count)| count).sum::<usize>()
        + pos.second_hand().map(|(_, count)| count).sum::<usize>();

    assert_eq!(pos.board_piece_count(), on_board, "board count drifted");
    assert_eq!(pos.hand_piece_count(), in_hands, "hand count drifted");
    assert_eq!(pos.piece_count(), on_board + in_hands, "total drifted");
    assert!(
        pos.piece_count() <= pos.square_count(),
        "{} pieces on {} squares",
        pos.piece_count(),
        pos.square_count()
    );
    // A hand entry that holds nothing would make two positions with identical
    // contents compare unequal, so the maps must stay free of empty slots.
    assert!(pos.first_hand().all(|(_, count)| count > 0));
    assert!(pos.second_hand().all(|(_, count)| count > 0));
}

#[test]
fn place_and_clear_pieces() {
    let pos = Qi::new(&[8, 8], "C", "c")
        .unwrap()
        .board_diff([
            (4, Some("K")),
            (60, Some("k")),
            (0, Some("R")),
            (63, Some("r")),
        ])
        .unwrap();
    assert_eq!(pos.piece_count(), 4);
    assert_eq!(pos.board_piece_count(), 4);
    assert_eq!(pos.square(4), Some(&"K"));
    assert_eq!(pos.square(60), Some(&"k"));
    assert_eq!(pos.square(1), None);

    // Clearing and overwriting update the count correctly.
    let pos2 = pos.board_diff([(4, None), (0, Some("Q"))]).unwrap();
    assert_eq!(pos2.piece_count(), 3);
    assert_eq!(pos2.square(4), None);
    assert_eq!(pos2.square(0), Some(&"Q"));
}

#[test]
fn duplicate_index_in_one_diff() {
    let pos = Qi::new(&[2], "C", "c")
        .unwrap()
        .board_diff([(0, Some("a")), (0, None)]) // add then clear the same square
        .unwrap();
    assert_eq!(pos.piece_count(), 0);
    assert_eq!(pos.square(0), None);
}

#[test]
fn board_index_out_of_range() {
    let res = Qi::new(&[2, 2], "C", "c")
        .unwrap()
        .board_diff([(4, Some("x"))]);
    assert_eq!(res, Err(Error::IndexOutOfRange));
}

#[test]
fn board_too_many_pieces() {
    let res = Qi::new(&[2], "C", "c")
        .unwrap()
        .board_diff([(0, Some("a")), (1, Some("b"))]) // 2 pieces on 2 squares — OK
        .and_then(|p| p.first_hand_diff([("c", 1)])); // a 3rd piece on 2 squares
    assert_eq!(res, Err(Error::TooManyPieces));
}

#[test]
fn hand_add_remove_and_counts() {
    let pos = Qi::new(&[8, 8], "C", "c")
        .unwrap()
        .first_hand_diff([("P", 2), ("B", 1)])
        .unwrap()
        .first_hand_diff([("B", -1), ("P", 1)]) // remove the B, add a P
        .unwrap();
    assert_eq!(pos.first_hand_count(&"P"), 3);
    assert_eq!(pos.first_hand_count(&"B"), 0); // removed entirely
    assert_eq!(pos.hand_piece_count(), 3);
    assert_eq!(pos.piece_count(), 3);

    let items: Vec<(&str, usize)> = pos.first_hand().map(|(p, c)| (*p, c)).collect();
    assert_eq!(items, vec![("P", 3)]); // B is gone
}

#[test]
fn hand_underflow() {
    let res = Qi::new(&[8, 8], "C", "c")
        .unwrap()
        .first_hand_diff([("P", -1)]);
    assert_eq!(res, Err(Error::HandUnderflow));

    let res2 = Qi::new(&[8, 8], "C", "c")
        .unwrap()
        .first_hand_diff([("P", 2)])
        .and_then(|p| p.first_hand_diff([("P", -3)]));
    assert_eq!(res2, Err(Error::HandUnderflow));
}

#[test]
fn hand_zero_delta_is_noop() {
    let pos = Qi::new(&[8, 8], "C", "c")
        .unwrap()
        .first_hand_diff([("P", 0)])
        .unwrap();
    assert_eq!(pos.first_hand_count(&"P"), 0);
    assert_eq!(pos.hand_piece_count(), 0);
}

#[test]
fn second_hand_is_independent() {
    let pos = Qi::new(&[8, 8], "C", "c")
        .unwrap()
        .first_hand_diff([("P", 1)])
        .unwrap()
        .second_hand_diff([("p", 2)])
        .unwrap();
    assert_eq!(pos.first_hand_count(&"P"), 1);
    assert_eq!(pos.second_hand_count(&"p"), 2);
    assert_eq!(pos.first_hand_count(&"p"), 0);
    assert_eq!(pos.hand_piece_count(), 3);
}

#[test]
fn toggle_and_with_turn() {
    let pos: Qi<&str, &str> = Qi::new(&[8, 8], "C", "c").unwrap();
    assert_eq!(pos.clone().toggle().turn(), Player::Second);
    assert_eq!(pos.clone().toggle().toggle().turn(), Player::First);
    assert_eq!(pos.with_turn(Player::Second).turn(), Player::Second);
}

#[test]
fn works_with_integer_pieces() {
    let pos = Qi::new(&[4], 1u8, 2u8)
        .unwrap()
        .board_diff([(0, Some(42u32)), (3, Some(7u32))])
        .unwrap();
    assert_eq!(pos.piece_count(), 2);
    assert_eq!(pos.square(0), Some(&42));
    assert_eq!(pos.first_style(), &1u8);
}

/// A hand diff whose running total cannot be counted must be refused, not
/// silently capped.
///
/// The cached hand total covers both hands and every later change in the same
/// call reads it back, so a total that stops matching the hands does not merely
/// report a wrong number: the next removal subtracts the drifted total past
/// zero, which panics in a debug build and wraps in a release one.
///
/// Three `i32` deltas already reach `usize::MAX` where `usize` is 32 bits wide —
/// the width of `thumbv7em-none-eabi`, which this crate builds for. On a 64-bit
/// host the same sequence stays far below the ceiling and simply nets out. The
/// assertion that has to hold on both is therefore not a particular outcome but
/// the invariant: whatever comes back, the counters still describe the hands.
#[test]
fn hand_diff_refuses_a_total_it_cannot_count() {
    let outcome = Qi::new(&[8, 8], "C", "c").unwrap().first_hand_diff([
        ("A", i32::MAX),
        ("B", i32::MAX),
        ("C", 2),
        ("A", -i32::MAX),
        ("B", -i32::MAX),
        ("C", -2),
    ]);

    match outcome {
        Ok(pos) => assert_counters_are_exact(&pos),
        Err(err) => assert_eq!(err, Error::TooManyPieces),
    }
}

/// The same overflow, aimed at the guarantee it breaks.
///
/// A board of two squares may never hold more than two pieces. Left unchecked,
/// a hand total that saturates and is then wound back down lands *below* the
/// hands it counts, and the cardinality check — which reads that total — waves
/// the next piece through. The position must either refuse the diff or come back
/// with a total that still fits.
#[test]
fn an_overflowing_hand_diff_cannot_smuggle_a_piece_past_the_cap() {
    let outcome = Qi::new(&[2], "C", "c").unwrap().first_hand_diff([
        ("A", i32::MAX),
        ("B", i32::MAX),
        ("C", 2),
        ("A", -i32::MAX),
        ("B", -i32::MAX),
    ]);

    if let Ok(pos) = outcome {
        assert_counters_are_exact(&pos);
        // Two squares are already full, so one more piece must not fit.
        if let Ok(more) = pos.first_hand_diff([("D", 1)]) {
            assert_counters_are_exact(&more);
        }
    }
}

/// A diff that overshoots the board part-way through and comes back under it is
/// accepted, because the cardinality check runs where the diff lands rather than
/// at every step. This pins that down as intended behaviour, so that tightening
/// the arithmetic above is not mistaken for a licence to tighten this too.
#[test]
fn a_hand_diff_may_overshoot_and_return() {
    let pos = Qi::new(&[2], "C", "c")
        .unwrap()
        .first_hand_diff([("P", 1_000), ("P", -1_000), ("P", 1)])
        .unwrap();
    assert_eq!(pos.hand_piece_count(), 1);
    assert_counters_are_exact(&pos);
}

/// A failed transformation consumes the position it was given, so the partially
/// applied change goes out of scope with it. A snapshot taken beforehand is a
/// separate value and is untouched.
#[test]
fn a_failed_diff_cannot_damage_a_snapshot() {
    let pos = Qi::new(&[2, 2], "C", "c")
        .unwrap()
        .board_diff([(0, Some("R"))])
        .unwrap();
    let snapshot = pos.clone();

    // The first change lands, the second is out of range: the diff fails with
    // square 1 already written on the value it was handed.
    assert_eq!(
        pos.board_diff([(1, Some("N")), (99, Some("x"))]),
        Err(Error::IndexOutOfRange)
    );

    assert_counters_are_exact(&snapshot);
    assert_eq!(snapshot.square(1), None);
    assert_eq!(snapshot.board_piece_count(), 1);
}

/// A deterministic pseudo-random driver, so the sweep below runs the same
/// sequence on every machine: there is no `proptest` dependency here, and a
/// property test that varies between runs reports failures nobody can reproduce.
struct Rng(u64);

impl Rng {
    /// Seeds the generator, avoiding the zero state that would make it constant.
    fn new(seed: u64) -> Self {
        Self(seed | 1)
    }

    /// xorshift64: short, dependency-free, and more than even enough for
    /// choosing which operation to try next.
    fn next_u64(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    /// A value in `0..n`.
    fn below(&mut self, n: u64) -> u64 {
        self.next_u64() % n
    }

    /// A value in `0..n`, as a `usize`. `n` is small in every call site, so the
    /// conversion cannot fail on any target width.
    fn index(&mut self, n: usize) -> usize {
        usize::try_from(self.below(u64::try_from(n).unwrap())).unwrap()
    }
}

type Position = Qi<&'static str, &'static str>;

/// One randomly chosen transformation, applied to the position it consumes.
fn random_step(rng: &mut Rng, pos: Position) -> Result<Position, Error> {
    const PIECES: [&str; 5] = ["A", "B", "C", "D", "E"];
    let squares = pos.square_count();

    match rng.below(6) {
        // A board diff, deliberately allowed to repeat an index within one call
        // and to reach one square past the end.
        0 | 1 => {
            let changes: Vec<(usize, Option<&str>)> = (0..=rng.index(4))
                .map(|_| {
                    let index = rng.index(squares + 1);
                    let square = if rng.below(3) == 0 {
                        None
                    } else {
                        Some(PIECES[rng.index(PIECES.len())])
                    };
                    (index, square)
                })
                .collect();
            pos.board_diff(changes)
        }
        // A hand diff, in one of two flavours. Ordinary diffs build up hands a
        // few pieces at a time, which is what exercises the everyday bookkeeping.
        // Extreme diffs stack several near-`i32::MAX` deltas and their negations
        // inside a single call, which is what drives the running total towards
        // the top of a `usize` and back down — the shape of input under which a
        // saturating total stops matching the hands it counts.
        2..=4 => {
            let extreme = rng.below(3) == 0;
            let count = if extreme { rng.index(9) } else { rng.index(6) };
            let changes: Vec<(&str, i32)> = (0..=count)
                .map(|_| {
                    let piece = PIECES[rng.index(PIECES.len())];
                    let delta = if extreme {
                        match rng.below(5) {
                            0 | 1 => i32::MAX,
                            2 => -i32::MAX,
                            3 => i32::MIN,
                            _ => i32::try_from(rng.below(5)).unwrap() - 2,
                        }
                    } else {
                        i32::try_from(rng.below(9)).unwrap() - 4
                    };
                    (piece, delta)
                })
                .collect();
            if rng.below(2) == 0 {
                pos.first_hand_diff(changes)
            } else {
                pos.second_hand_diff(changes)
            }
        }
        _ => Ok(if rng.below(2) == 0 {
            pos.toggle()
        } else {
            pos.with_turn(Player::First)
        }),
    }
}

/// Drives long random sequences of transformations and re-derives both counters
/// from scratch after every one of them.
///
/// The cached totals are the crate's weakest invariant — nothing structural ties
/// them to the board and the hands — so the strongest statement available is an
/// empirical one over sequences no hand-written test would think to write:
/// repeated indices, deltas that cancel, removals that fail half-way, extreme
/// magnitudes, and failures interleaved with successes.
#[test]
fn randomised_sequences_keep_the_counters_exact() {
    let mut rng = Rng::new(0x5153_1F00_D15E_A5E5);

    for _ in 0..300 {
        let shape: &[usize] = match rng.below(4) {
            0 => &[4],
            1 => &[3, 3],
            2 => &[2, 2, 2],
            _ => &[1],
        };
        let mut pos: Qi<&str, &str> = Qi::new(shape, "C", "c").unwrap();
        assert_counters_are_exact(&pos);

        for _ in 0..50 {
            let snapshot = pos.clone();
            if let Ok(next) = random_step(&mut rng, pos) {
                assert_eq!(next.shape(), shape, "the shape must survive a transform");
                assert_counters_are_exact(&next);
                pos = next;
            } else {
                // The failed step consumed its position; the snapshot is a
                // separate value and must be untouched by it.
                assert_counters_are_exact(&snapshot);
                pos = snapshot;
            }
        }
    }
}
