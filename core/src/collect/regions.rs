//! Turning memory-region and page data into shared-split figures. Pure functions, tested everywhere.
use crate::model::SplitFigures;
use std::collections::{BTreeMap, HashMap};

/// macOS `SM_*` share modes from `<mach/vm_region.h>`.
pub mod share_mode {
    pub const COW: u32 = 1;
    pub const PRIVATE: u32 = 2;
    pub const EMPTY: u32 = 3;
    pub const SHARED: u32 = 4;
    pub const TRUESHARED: u32 = 5;
    pub const PRIVATE_ALIASED: u32 = 6;
    pub const SHARED_ALIASED: u32 = 7;
    pub const LARGE_PAGE: u32 = 8;
}

/// One process's private memory and its shared memory per VM object (macOS).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RegionTally {
    pub private_resident: i64,
    pub private_compressed: i64,
    /// object id to (resident, compressed)
    pub shared: BTreeMap<u64, (i64, i64)>,
}

impl RegionTally {
    #[allow(clippy::too_many_arguments)]
    pub fn add(
        &mut self,
        share_mode: u32,
        ref_count: u32,
        object_id: u64,
        resident_pages: u32,
        now_private_pages: u32,
        compressed_pages: u32,
        page_size: i64,
    ) {
        use share_mode::*;
        let resident = resident_pages as i64 * page_size;
        let compressed = compressed_pages as i64 * page_size;
        match share_mode {
            EMPTY if object_id != 0 => {}
            PRIVATE | PRIVATE_ALIASED | LARGE_PAGE => {
                self.private_resident += resident;
                self.private_compressed += compressed;
            }
            _ if object_id == 0 || (share_mode == COW && ref_count == 1) => {
                self.private_resident += resident;
                self.private_compressed += compressed;
            }
            COW => {
                let now_private = now_private_pages as i64 * page_size;
                self.private_resident += now_private;
                let bucket = self.shared.entry(object_id).or_default();
                bucket.0 += resident - now_private;
                bucket.1 += compressed;
            }
            SHARED | TRUESHARED | SHARED_ALIASED => {
                let bucket = self.shared.entry(object_id).or_default();
                bucket.0 += resident;
                bucket.1 += compressed;
            }
            _ => {}
        }
    }
}

/// Splits each shared object evenly between the inspected processes that map it (macOS).
pub fn split_figures(tallies: &HashMap<i32, RegionTally>) -> HashMap<i32, SplitFigures> {
    let mut mappers: HashMap<u64, i64> = HashMap::new();
    for tally in tallies.values() {
        for object in tally.shared.keys() {
            *mappers.entry(*object).or_default() += 1;
        }
    }
    tallies
        .iter()
        .map(|(&pid, tally)| {
            let mut resident = 0i64;
            let mut resident_split = 0.0;
            let mut compressed_split = 0.0;
            let mut largest: Option<(u64, i64)> = None;
            for (&object, &(r, c)) in &tally.shared {
                let count = mappers[&object] as f64;
                resident += r;
                resident_split += r as f64 / count;
                compressed_split += c as f64 / count;
                if largest.is_none_or(|(_, lr)| r > lr) {
                    largest = Some((object, r));
                }
            }
            let figures = SplitFigures {
                private_resident: tally.private_resident,
                private_compressed: tally.private_compressed,
                shared_resident: resident,
                shared_split: resident_split as i64,
                shared_compressed_split: compressed_split as i64,
                largest_shared_also_in: Some(largest.map(|(o, _)| mappers[&o] - 1).unwrap_or(0)),
            };
            (pid, figures)
        })
        .collect()
}

/// Windows working-set pages: each resident page says whether it is shared and, up to 7, by how
/// many processes. A shared page counts 1/ShareCount towards each of them. Windows caps the count
/// at 7, so pages shared more widely are over-counted.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WorkingSetTally {
    pub private_pages: u64,
    pub shared_pages: u64,
    pub shared_split_pages: f64,
}

impl WorkingSetTally {
    pub fn add_page(&mut self, shared: bool, share_count: u32) {
        if shared && share_count > 1 {
            self.shared_pages += 1;
            self.shared_split_pages += 1.0 / share_count as f64;
        } else if shared {
            // Shared memory only this process maps right now.
            self.shared_pages += 1;
            self.shared_split_pages += 1.0;
        } else {
            self.private_pages += 1;
        }
    }

    pub fn figures(&self, page_size: i64) -> SplitFigures {
        SplitFigures {
            private_resident: self.private_pages as i64 * page_size,
            private_compressed: 0,
            shared_resident: self.shared_pages as i64 * page_size,
            shared_split: (self.shared_split_pages * page_size as f64) as i64,
            shared_compressed_split: 0,
            largest_shared_also_in: None,
        }
    }
}
