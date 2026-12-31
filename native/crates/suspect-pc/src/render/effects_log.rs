//! Which programs make the reflections and the fog, and what they read and write: for switches that need to know (`docs/PC_RENDER.md`, "Light the
//! player leaves out"). Written into the log with `SUSPECT_NATIVE_PC_RENDER_EFFECTS_LOG=1`, once for each program in each phase; else nothing is done.
use std::collections::HashSet;
use std::sync::{OnceLock, PoisonError};

use super::*;
use crate::engine::order;

/// Programs whose work is known by name, but not where all of it goes.
const NAMED: [(u64, &str); 24] = [
    (0x6547_aeee_f562_cc81, "reflections, resolved over time"),
    (0x0ffd_3b91_1e35_e7d0, "reflections, resolved over time"),
    (0x3c9d_23fa_83d6_3d43, "reflections, resolved over time"),
    (0x7188_3e40_620a_567a, "reflections, resolved over time"),
    (0x0687_86c4_b7e0_4851, "reflections of glass, resolved over time"),
    (0x3499_2f2b_65a7_89a5, "reflections of glass, resolved over time"),
    (0xcdaa_46da_629c_a631, "reflections of water, resolved over time"),
    (0x7805_46be_ec57_8f2c, "reflections of water, resolved over time"),
    (0x9a33_a94e_2820_9a2f, "reflections of water, resolved over time"),
    (0x81c5_35cf_85fd_9fd5, "reflections, plain, without statistics"),
    (0x4031_c6c0_5fa7_ec48, "reflections, plain"),
    (0x1069_ceb5_74bc_92ca, "reflections of glass, plain"),
    (0x441c_0b39_40dd_fa2d, "reflections of water, plain"),
    (0x5bd8_c98d_531f_1ffb, "reflections, made larger"),
    (0xb1ef_93ea_4cf2_4e66, "reflections, made larger"),
    (0xc2e7_9432_ea3a_a5fe, "reflections, made larger"),
    (0xc6e2_5bcb_f786_246b, "reflections, made larger"),
    (0x70b2_05a9_bd63_b9f0, "reflections of glass, made larger"),
    (0xefa0_8e9c_39dd_660b, "reflections of water, made larger"),
    (0xa1e3_9804_6e06_4c21, "reflections of water, made larger"),
    (0xc7fd_991b_910d_c7fe, "volumetrics, over time"),
    (0x89ed_0b98_1f99_573c, "volumetrics, resolved"),
    (0x022e_b453_1da1_421b, "fog, its tiles"),
    (0x0b92_2bb7_5dab_88ed, "volumetrics, scattered light"),
];

/// Whether it is asked for.
#[inline]
pub(super) fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var("SUSPECT_NATIVE_PC_RENDER_EFFECTS_LOG").is_ok_and(|v| v.trim() == "1"))
}

fn named(programs: [Option<u64>; 3]) -> Option<&'static str> {
    NAMED.iter().find(|(hash, _)| programs.contains(&Some(*hash))).map(|(_, name)| *name)
}

impl Recorder {
    /// The texture an entry shows, for people, and whether it is a volume. Nothing: it shows no texture.
    unsafe fn picture_at(&mut self, n: usize, roots: &Roots, slot: u8, entry: u32) -> Option<(String, bool)> {
        let i = roots.table_at(slot)?;
        // SAFETY: the caller's: the record is the engine's, bound now.
        let (record, says) = unsafe {
            let record = self.cell(n, i, entry).record;
            if record == 0 {
                return None;
            }
            (record, self.r.views.read(record)?)
        };
        let how = match says {
            Says::Unordered { .. } | Says::Placed { unordered: true, .. } => "written",
            _ => "read",
        };
        let tex = match says {
            Says::Constant { .. } => return None,
            Says::Shader { resource, .. } | Says::Unordered { resource, .. } => self.r.textures.get(resource.object),
            Says::Placed { resource, desc, .. } => {
                let address = u64::from(desc[10]) | u64::from(desc[11]) << 32;
                let ours = self.r.textures.target_at(address).or_else(|| self.r.textures.copied_at(address));
                match ours.and_then(|object| self.r.textures.get(object)) {
                    Some(tex) => Some(tex),
                    // (A buffer is none.)
                    None if resource[0] < 2 => return None,
                    None => {
                        let volume = resource[0] == D3D12_RESOURCE_DIMENSION_TEXTURE3D.0 as u32;
                        // SAFETY: as above.
                        return Some((format!("{} {how}", unsafe { self.r.of_record(record) }), volume));
                    }
                }
            }
        }?;
        let t = &tex.title;
        Some((format!("tex{} {}x{}x{} format {} {how}", tex.id, t.width, t.height, t.depth, tex.format), t.volume()))
    }

    /// Writes down what the draw or dispatch just recorded has, if it is one of [`NAMED`] or has a volume (fog lies in one) and was not met yet.
    ///
    /// # Safety
    /// As [`Self::draw`], behind [`Self::arguments`] for it.
    pub(super) unsafe fn tell_of_effect(&mut self, pipe: Pipe, made: &Made, call: &str) {
        static MET: Mutex<Option<HashSet<([Option<u64>; 3], u32)>>> = Mutex::new(None);
        let (programs, phase) = (self.hashes(), order::phase());
        let key = (programs, phase);
        let met = || MET.lock().unwrap_or_else(PoisonError::into_inner);
        if met().get_or_insert_default().contains(&key) {
            return;
        }
        // SAFETY: the caller's.
        let Some(roots) = (unsafe { pipe.roots(self.ctx) }) else { return };
        let n = usize::from(pipe != Pipe::Graphics);
        let plan = made.plan.clone();
        let views = |of: fn(&StagePlan) -> &Vec<Run>, letter: &'static str| {
            let runs = plan.stages.iter().flat_map(move |s| of(s));
            runs.flat_map(|run| &run.views).map(move |(_, v)| (letter, v.slot, v.entry))
        };
        let by_number = plan.slot_entries.iter().map(|&(slot, entry)| ("n", slot, entry));
        let (mut all, mut volumes) = (String::new(), false);
        for (letter, slot, entry) in views(|s| &s.srvs, "t").chain(views(|s| &s.uavs, "u")).chain(by_number) {
            // SAFETY: the caller's.
            if let Some((says, volume)) = unsafe { self.picture_at(n, &roots, slot, entry) } {
                all.push_str(&format!(" | {letter}{slot}.{entry} {says}"));
                volumes |= volume;
            }
        }
        let name = named(programs);
        if name.is_none() && !volumes {
            // (With another volume, or none yet, it may be one the next time: it is looked at again.)
            return;
        }
        if !met().get_or_insert_default().insert(key) {
            return;
        }
        let program = self.program.as_ref().map(|(_, p)| p);
        if pipe == Pipe::Graphics {
            let to: Vec<String> = self.bound.iter().map(|b| b.says()).collect();
            all.push_str(&format!(" | to [{}] {}", to.join(" "), program.map(|p| p.blends()).unwrap_or_default()));
        }
        tracing::info!(
            "PC renderer: effects: {} ({}) in phase {phase}, {pipe:?}, {call}{all}",
            program.map_or_else(|| "?".to_owned(), |p| p.names()),
            name.unwrap_or("has a volume"),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn programs_are_known_by_any_of_their_sums() {
        assert_eq!(named([Some(NAMED[20].0), None, None]), Some("volumetrics, over time"));
        assert_eq!(named([None, Some(1), Some(NAMED[22].0)]), Some("fog, its tiles"));
        assert_eq!(named([None, Some(1), None]), None);
        assert!(NAMED.iter().enumerate().all(|(i, a)| NAMED[i + 1..].iter().all(|b| a.0 != b.0)));
    }
}
