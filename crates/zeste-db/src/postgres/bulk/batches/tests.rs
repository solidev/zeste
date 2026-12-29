//! Batches cut by rows and by bytes; rows grouped by their columns.

use super::{cut, groups};

#[test]
fn cut_by_rows() {
    assert_eq!(cut(&[1; 5], 2, 100), vec![0..2, 2..4, 4..5]);
    assert_eq!(cut(&[1; 4], 2, 100), vec![0..2, 2..4]);
    assert!(cut(&[], 2, 100).is_empty());
}

#[test]
fn cut_by_bytes() {
    assert_eq!(cut(&[40, 40, 40, 10], 100, 100), vec![0..2, 2..4]);
    // A row larger than a batch alone is a batch of its own.
    assert_eq!(cut(&[10, 500, 10], 100, 100), vec![0..1, 1..2, 2..3]);
}

#[test]
fn grouped_by_columns_in_order() {
    let a = vec!["name"];
    let b = vec!["name", "html"];
    assert_eq!(
        groups(&[a.clone(), b.clone(), a.clone(), b]),
        vec![vec![0, 2], vec![1, 3]]
    );
}
