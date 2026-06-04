//! Micro-benchmarks for the hot paths of [`Qi`]: construction, board and hand
//! diffs, a composite "apply a move", and the cost of cloning a position.
//!
//! Transformations consume `self`, so the benchmarks that need a fresh value
//! each iteration use `iter_batched`: the clone/setup happens outside the timed
//! region, so only the transformation itself is measured. Cloning is timed on
//! its own.

// `criterion_group!` expands to a public `benches` function; a bench target has
// no public API to document, so the crate-wide `missing_docs` lint is waived.
#![allow(missing_docs)]

use criterion::{black_box, criterion_group, criterion_main, BatchSize, Criterion};
use sashite_qi::Qi;

// A piece code in 1..=12 derived from a square index (no lossy `as` cast).
fn piece(index: usize) -> u8 {
    u8::try_from(index % 12 + 1).unwrap()
}

// A representative 8×8 position with 32 pieces (two full ranks per side).
fn populated() -> Qi<u8, u8> {
    let placements: Vec<(usize, Option<u8>)> = (0..16usize)
        .chain(48..64)
        .map(|i| (i, Some(piece(i))))
        .collect();
    Qi::new(&[8usize, 8], 0u8, 1u8)
        .unwrap()
        .board_diff(placements)
        .unwrap()
}

fn bench_new(c: &mut Criterion) {
    c.bench_function("new_8x8", |b| {
        b.iter(|| {
            let qi: Qi<u8, u8> = Qi::new(&[8usize, 8], 0u8, 1u8).unwrap();
            black_box(qi)
        });
    });
}

fn bench_board_diff_populate(c: &mut Criterion) {
    let placements: Vec<(usize, Option<u8>)> = (0..16usize)
        .chain(48..64)
        .map(|i| (i, Some(piece(i))))
        .collect();
    c.bench_function("board_diff_populate_32", |b| {
        b.iter_batched(
            || (Qi::new(&[8usize, 8], 0u8, 1u8).unwrap(), placements.clone()),
            |(qi, p)| black_box(qi.board_diff(p).unwrap()),
            BatchSize::SmallInput,
        );
    });
}

fn bench_apply_move(c: &mut Criterion) {
    let base = populated();
    c.bench_function("apply_move", |b| {
        b.iter_batched(
            || base.clone(),
            // Vacate one occupied square, fill an empty one, then pass the turn.
            |qi| {
                black_box(
                    qi.board_diff([(0, None), (16, Some(7u8))])
                        .unwrap()
                        .toggle(),
                )
            },
            BatchSize::SmallInput,
        );
    });
}

fn bench_hand_diff(c: &mut Criterion) {
    let base = populated();
    c.bench_function("hand_add_remove", |b| {
        b.iter_batched(
            || base.clone(),
            |qi| {
                let next = qi
                    .first_hand_diff([(7u8, 1), (8u8, 2)])
                    .unwrap()
                    .first_hand_diff([(8u8, -1)])
                    .unwrap();
                black_box(next)
            },
            BatchSize::SmallInput,
        );
    });
}

fn bench_clone(c: &mut Criterion) {
    let base = populated();
    c.bench_function("clone_position", |b| b.iter(|| black_box(base.clone())));
}

criterion_group!(
    benches,
    bench_new,
    bench_board_diff_populate,
    bench_apply_move,
    bench_hand_diff,
    bench_clone
);
criterion_main!(benches);
