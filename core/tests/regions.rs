use memmap_core::collect::regions::*;
use std::collections::HashMap;

#[test]
fn classifies_regions() {
    let mut t = RegionTally::default();
    t.add(2, 1, 7, 10, 0, 2, 1);
    t.add(1, 1, 8, 4, 0, 0, 1);
    t.add(1, 3, 9, 6, 2, 1, 1);
    t.add(4, 2, 0, 5, 0, 0, 1);
    t.add(5, 2, 10, 8, 0, 3, 1);
    t.add(3, 0, 11, 99, 0, 0, 1);
    assert!(t.private_resident == 10 + 4 + 2 + 5 && t.private_compressed == 2);
    assert_eq!(t.shared[&9], (4, 1));
    assert_eq!(t.shared[&10], (8, 3));
    assert!(!t.shared.contains_key(&11));
}

#[test]
fn scales_pages_by_page_size_without_overflow() {
    let mut t = RegionTally::default();
    t.add(2, 1, 1, u32::MAX, 0, u32::MAX, 16384);
    assert_eq!(t.private_resident, u32::MAX as i64 * 16384);
}

#[test]
fn splits_shared_objects_evenly() {
    let (mut a, mut b) = (RegionTally::default(), RegionTally::default());
    a.add(4, 2, 1, 100, 0, 10, 1);
    a.add(4, 1, 2, 30, 0, 0, 1);
    b.add(4, 2, 1, 100, 0, 10, 1);
    let f = split_figures(&HashMap::from([(1, a), (2, b)]));
    assert!(
        f[&1].shared_split == 50 + 30
            && f[&1].shared_compressed_split == 5
            && f[&1].shared_resident == 130
    );
    assert!(f[&1].largest_shared_also_in == Some(1) && f[&2].shared_split == 50);
}

#[test]
fn largest_shared_tie_breaks_on_lowest_object_id() {
    let (mut a, mut b) = (RegionTally::default(), RegionTally::default());
    a.add(4, 2, 5, 10, 0, 0, 1);
    a.add(4, 2, 3, 10, 0, 0, 1);
    b.add(4, 2, 5, 10, 0, 0, 1);
    b.add(4, 2, 7, 10, 0, 0, 1);
    assert_eq!(
        split_figures(&HashMap::from([(1, a), (2, b)]))[&1].largest_shared_also_in,
        Some(0)
    );
}

#[test]
fn no_shared_objects_means_no_sharing() {
    let f = &split_figures(&HashMap::from([(1, RegionTally::default())]))[&1];
    assert!(f.shared_split == 0 && f.largest_shared_also_in == Some(0));
}

#[test]
fn working_set_pages_split_by_share_count() {
    let mut t = WorkingSetTally::default();
    t.add_page(false, 0);
    t.add_page(false, 0);
    t.add_page(true, 4);
    t.add_page(true, 2);
    t.add_page(true, 1);
    let f = t.figures(4096);
    assert_eq!(f.private_resident, 2 * 4096);
    assert_eq!(f.shared_resident, 3 * 4096);
    assert_eq!(f.shared_split, (4096.0 * (0.25 + 0.5 + 1.0)) as i64);
    assert_eq!(f.largest_shared_also_in, None);
}
