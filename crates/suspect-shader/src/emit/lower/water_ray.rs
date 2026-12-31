//! The water reflections' resolve over time (`CS_TemporalResolve2_Water`, [`WATER_RESOLVE`]) has two fallback searches of five taps that take a
//! tap's colour without looking whether its ray counts, as the depth-guided taps beside them do. Then bright fringes show near water at night.
//! With [`super::super::set_water_ray_fix`] a tap whose ray is marked invalid gives black there.
//!
//! Adapted from VODKA (`emit/by_hash.rs`, `emit/lower.rs`), after TibixDev, iceboerg00/larp-amd #720 (d13781ef). GPL-3.0-or-later.
//!
//! The program is translated with its tables behind their lists for this (`suspect-pack`), as the ray's mark is read from the heap by its place.

use super::*;
use crate::emit::{WATER_RESOLVE, water_ray_fix};

/// Byte offsets in this program's code of the fallback searches' colour loads.
const FALLBACK_LOADS: [usize; 10] = [0x12244, 0x12294, 0x122d0, 0x12314, 0x1236c, 0x1246c, 0x124bc, 0x124f8, 0x1253c, 0x12594];
/// Where its table has the colours of the rays, and the marks that say which count (table's slot, dword).
const RADIANCE: (u8, u32) = (1, 13 * 8);
const RAY_ID: (u8, u32) = (1, 6 * 8);
/// The bit of a mark that says the ray does not count.
const REJECT_BIT: u32 = 1 << 29;

/// Whether an image load at `place` in program `hash` reads the marks: they are numbers.
fn reads_marks(hash: u64, place: Option<(u8, u32)>) -> bool {
    hash == WATER_RESOLVE && place == Some(RAY_ID)
}

fn is_fallback_load(hash: u64, offset: usize) -> bool {
    hash == WATER_RESOLVE && FALLBACK_LOADS.contains(&offset)
}

/// The marks' place, if `radiance` is the colours' and the program itself reads the marks there, for the user data word the colours' table is at.
fn marks_of(radiance: Option<(u8, u32)>, user_data: u8, used: &[UsedResource]) -> Option<(u8, u32)> {
    let there = used.iter().any(|u| {
        u.root == RootType::Table && u.kind == ResourceType::Srv && u.user_data == user_data && (u.slot, u.table_offset_dwords) == RAY_ID && u.dwords == 8
    });
    (radiance == Some(RADIANCE) && there).then_some(RAY_ID)
}

impl Lower<'_> {
    /// Whether the image load from `src` is one of the marks and the fix is on.
    pub(super) fn water_marks_load(&self, src: &Source) -> bool {
        water_ray_fix() && reads_marks(crate::emit::by_hash::current_hash(), self.table_place(src))
    }

    /// For a colour load of the fallback searches: whether the tap's ray counts. `args`: the load's own, the handle first.
    pub(super) fn water_ray_valid(&mut self, offset: usize, radiance: &Source, mut args: [V; 8]) -> Option<V> {
        if !water_ray_fix() || !is_fallback_load(crate::emit::by_hash::current_hash(), offset) {
            return None;
        }
        let Source::Loaded { load, .. } = radiance else {
            return None;
        };
        let param = self.scalar.get(load)?.param;
        let user_data = self.x.native.layout.get(param)?.user_data;
        let (slot, dword) = marks_of(self.table_place(radiance), user_data, &self.x.native.used)?;
        let Val::I32(base) = self.user(param, 0) else {
            return None;
        };
        self.slot_entries.insert((slot, dword / 8));
        let offset = self.s.m.i32(dword * 4);
        let address = self.s.m.bin(self.cur, Bin::Add, base, offset);
        let index = self.heap_slot(RootType::Table, address, false);
        let index = self.listed_slot(index);
        args[0] = self.s.heap_handle(self.cur, index, false, false, (2, 0x405));
        let ret = self.s.m.named_struct("dx.types.ResRet.i32", vec![self.s.t.i32; 5]);
        let result = self.s.op(self.cur, "textureLoad.i32", Attr::ReadOnly, ret, 66, &args);
        let mark = self.s.m.extract(self.cur, result, 0);
        let mask = self.s.m.i32(REJECT_BIT);
        let rejected = self.s.m.bin(self.cur, Bin::And, mark, mask);
        let zero = self.s.m.i32(0);
        Some(self.s.m.cmp(self.cur, pred::EQ, rejected, zero))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_fallback_searches_of_this_program_are_changed() {
        assert!(FALLBACK_LOADS.iter().all(|&o| is_fallback_load(WATER_RESOLVE, o)));
        assert!(!is_fallback_load(WATER_RESOLVE, 0x112bc) && !is_fallback_load(WATER_RESOLVE, 0x127b8));
        assert!(!is_fallback_load(WATER_RESOLVE ^ 1, FALLBACK_LOADS[0]));
        assert!(reads_marks(WATER_RESOLVE, Some(RAY_ID)) && !reads_marks(WATER_RESOLVE, Some(RADIANCE)) && !reads_marks(0, Some(RAY_ID)));
    }

    #[test]
    fn the_marks_are_looked_up_only_where_the_program_reads_them_itself() {
        let marks = UsedResource {
            kind: ResourceType::Srv,
            root: RootType::Table,
            table_offset_dwords: RAY_ID.1,
            lower_bound: 0,
            stride: 0,
            dwords: 8,
            user_data: 4,
            slot: RAY_ID.0,
        };
        assert_eq!(marks_of(Some(RADIANCE), 4, &[marks]), Some(RAY_ID));
        assert_eq!(marks_of(Some(RADIANCE), 6, &[marks]), None, "another table");
        assert_eq!(marks_of(Some(RAY_ID), 4, &[marks]), None, "not the colours");
        assert_eq!(marks_of(Some(RADIANCE), 4, &[UsedResource { dwords: 4, ..marks }]), None);
    }
}
