//! Reflections, and fog and light in the air, left out while the game runs (`docs/PC_RENDER.md`, "Light the player leaves out").
//!
//! The programs of both chains go on: some of them write how many groups later ones run. What they made is cleared right behind the last program that
//! writes it, in the same list, to what stands for nothing: mirrored light to black, which is also what the engine's programs write where there is none,
//! and the air to light of 0 and all of what is behind it getting through (the engine lays it over the picture as `behind * through + light`).
//!
//! The program that lays the fog over what one does not see through is not recorded at all ([`light`](super::super::light)): where there is no fog it
//! leaves the picture as it was itself. What one sees through (water, glass, smoke) asks the air's volumes on its own, so these are cleared.
//!
//! Which entries that are was read in the engine's calls of a run (`SUSPECT_NATIVE_PC_RENDER_EFFECTS_LOG=1`). If one is another texture than expected
//! nothing is cleared, and the log's line of reasons says so.
use super::super::light::{AIR, REFLECTIONS};
use super::*;

/// What a program leaves behind, and how it is cleared.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Leaves {
    program: u64,
    /// Of which switch.
    part: u8,
    /// In the program's own table; two of them show the same texture where the engine writes light packed as whole numbers.
    entries: [u32; 2],
    kind: Kind,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    /// A picture of light, three numbers with one exponent in 32 bits: black.
    Mirrored,
    /// A volume: the light the air sends here.
    Light,
    /// A volume: how much of what is behind gets through, 1 at most.
    Through,
}

impl Kind {
    /// The card's format of such a texture, and whether it is a volume.
    fn texture(self) -> (u32, bool) {
        match self {
            Kind::Mirrored => (42, false),
            Kind::Light => (26, true),
            Kind::Through => (24, true),
        }
    }
}

const fn mirrored(program: u64, entries: [u32; 2]) -> Leaves {
    Leaves { program, part: REFLECTIONS, entries, kind: Kind::Mirrored }
}

const ALL: [Leaves; 9] = [
    // Of what one does not see through, over time; and what a filter behind it puts back into the same picture.
    mirrored(0x7188_3e40_620a_567a, [16, 18]),
    mirrored(0x6fad_2980_c277_4c90, [5, 6]),
    // Glass, water.
    mirrored(0x3499_2f2b_65a7_89a5, [17, 19]),
    mirrored(0x9a33_a94e_2820_9a2f, [16, 18]),
    // The three in their place with Ray Reconstruction ([`rr`]).
    mirrored(0x4031_c6c0_5fa7_ec48, [15, 17]),
    mirrored(0x1069_ceb5_74bc_92ca, [10, 11]),
    mirrored(0x441c_0b39_40dd_fa2d, [10, 11]),
    Leaves { program: 0xe10b_afd8_8a74_67ad, part: AIR, entries: [5, 5], kind: Kind::Light },
    Leaves { program: 0x914e_8614_1fa3_b37f, part: AIR, entries: [5, 5], kind: Kind::Through },
];

fn left_by(program: Option<u64>) -> Option<Leaves> {
    ALL.into_iter().find(|l| Some(l.program) == program)
}

impl Recorder {
    /// The texture of ours that shaders write at an entry of the last dispatch's.
    unsafe fn written_at(&mut self, pipe: Pipe, slot: u8, entry: u32) -> Option<Arc<Tex>> {
        // SAFETY: the caller's.
        let object = match unsafe { self.says(pipe, slot, entry) }? {
            Says::Unordered { resource, .. } => resource.object,
            Says::Placed { unordered: true, desc, .. } => {
                let address = self.r.space.title_address(u64::from(desc[10]) | u64::from(desc[11]) << 32);
                self.r.textures.target_at(address).or_else(|| self.r.textures.copied_at(address))?
            }
            _ => return None,
        };
        self.r.textures.get(object)
    }

    /// Behind a dispatch, while the player wants no reflections or no fog: clears what it left, if that is of these. Whether it was.
    ///
    /// # Safety
    /// As [`Self::dispatch`], right behind it in `list`.
    pub(super) unsafe fn clear_behind(&mut self, list: &ID3D12GraphicsCommandList7, pipe: Pipe) -> bool {
        let Some(leaves) = left_by(self.hashes()[0]).filter(|l| super::super::light::left_out(l.part)) else { return false };
        // SAFETY: the caller's.
        let [a, b] = leaves.entries.map(|entry| unsafe { self.written_at(pipe, 1, entry) });
        let (format, volume) = leaves.kind.texture();
        // (One level: all of it is cleared by a view of the first.)
        let fits = |t: &Tex| t.format == format && t.title.volume() == volume && t.title.mips <= 1 && t.title.slices() == 1 && t.title.samples == 1 && t.written();
        let Some(tex) = a.zip(b).filter(|(a, b)| a.id == b.id && fits(a)).map(|(a, _)| a) else {
            self.r.why("reflections or fog left out: not the picture that was expected behind its program");
            return false;
        };
        let slot = self.ring_slots(1);
        // SAFETY: a list that has the views' heap; the engine's program has just written the texture, so it is in the layout for that; the view was
        // made just now, in a slot of the ring nobody else has in this frame.
        unsafe {
            let (card, here) = self.r.views.written_whole(slot, &tex.resource);
            estimate::barrier(list, true);
            match leaves.kind {
                Kind::Mirrored => list.ClearUnorderedAccessViewUint(card, here, &tex.resource, &[0; 4], &[]),
                Kind::Light => list.ClearUnorderedAccessViewFloat(card, here, &tex.resource, &[0.0; 4], &[]),
                Kind::Through => list.ClearUnorderedAccessViewFloat(card, here, &tex.resource, &[1.0; 4], &[]),
            }
            estimate::barrier(list, true);
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_program_is_there_once_and_belongs_to_one_switch() {
        assert!(ALL.iter().enumerate().all(|(i, a)| ALL[i + 1..].iter().all(|b| a.program != b.program)));
        assert!(ALL.iter().all(|l| (l.part == AIR) == l.kind.texture().1));
        assert_eq!(left_by(Some(ALL[7].program)), Some(ALL[7]));
        assert_eq!((left_by(Some(1)), left_by(None)), (None, None));
    }
}
