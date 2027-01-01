//! Light in the place of what rays would find, while nothing is built for them (`docs/PC_RENDER.md`, "Without rays").
//!
//! The engine asks rays for the light that comes from walls and floors, for what is reflected where the screen does not show it, and for the light in
//! the air of a room. Without structures they find nothing, and its programs leave the sky's light everywhere or none. Right after such a program a
//! pass of ours puts an estimate there: the light the surfaces on the screen sent out in the frame before, in 64x36 cells, gathered at 160x90 points
//! by how much of what is around each they cover.
//!
//! All of this, and where the programs have what is needed, is from Darner's `ambient.rs`, `mirror.rs` and `light_records.rs` (GPL-3.0-or-later;
//! that a stand-in can be put there is a find of one of its contributors).
use std::sync::OnceLock;
use std::sync::atomic::AtomicU32;

use suspect_game::settings::Light;

use super::*;
use crate::render::desc::Pipeline;
use crate::render::decode::pc_format;
use crate::render::ares::{self, Ares, Tier};
use crate::render::governor;
use crate::render::rays::own_buffer;
use crate::render::rr;

/// What a program of the engine's does that something of ours follows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Role {
    /// Has the light of surfaces that comes from others ready.
    Resolves,
    /// Keeps the light the visible surfaces send out.
    Keeps,
    /// Adds the lamps' light to what the air scatters.
    Air,
    /// The same for what one sees through, and particles.
    Transparent,
    /// Gives rays of reflections that found nothing the sky's light.
    Misses,
    /// Lights what rays of reflections hit.
    Hits,
    /// Measures light at places of the engine's choosing.
    Measures,
    /// Makes the mask of a mirror's view from its colours.
    MirrorColours,
    /// Draws the sky into a mirror's view, when all else in it is lit.
    MirrorSky,
}

/// By the sums of their programs ([`crate::render::created::hash`]).
pub(super) const ROLES: [(u64, Role); 15] = [
    (0x2fc5_d11e_ce80_c884, Role::Resolves),
    (0x34fb_51b8_a031_2e82, Role::Resolves),
    (0x5053_352a_c437_0ca1, Role::Resolves),
    (0x2bed_88a0_3a2f_5558, Role::Resolves),
    (0xcf76_6305_7382_2d04, Role::Resolves),
    (0x3b4f_6eb5_edb7_9848, Role::Resolves),
    (0xe6d8_226a_6870_f577, Role::Keeps),
    (0xb7de_1a80_5fbb_ac3c, Role::Air),
    (0x0b92_2bb7_5dab_88ed, Role::Transparent),
    (0x06bb_6e72_8c7c_99bf, Role::Misses),
    (0x130d_3d04_172e_5456, Role::Hits),
    (0xb957_ea3d_2463_8c72, Role::Measures),
    (0x12ac_f5ee_639f_2bd7, Role::MirrorColours),
    (0x61e9_8125_98bd_0254, Role::MirrorColours),
    (0xb40b_64d9_7932_f31d, Role::MirrorSky),
];

pub(crate) fn role_of(of: &Pipeline) -> Option<Role> {
    let hash = of.compute.or(of.pixel)?;
    ROLES.iter().find(|r| r.0 == hash).map(|r| r.1)
}

/// The engine's root parameter and the entry of its table where a program has a view.
type Place = (u8, u32);
/// What the program writes that a pass of ours goes over.
fn written(role: Role) -> Place {
    (1, match role {
        Role::Resolves => 22,
        Role::Keeps => 2,
        Role::Air => 4,
        Role::Transparent | Role::Measures => 3,
        Role::Hits => 16,
        _ => 13,
    })
}
/// The two other lights the program of [`Role::Resolves`] writes, packed as its first: what rough surfaces mirror, and the same for hair, skin and the
/// like. The engine draws what smooth surfaces mirror over them afterwards. Its rays found nothing for these either: indoors they are black, and out of doors
/// they are the whole sky, as if nothing stood in its way. Likely why who stepped through a hotel's door turned white
/// at once (read in the programs and in captures, not yet seen gone in the game).
const ROUGH: [Place; 2] = [(1, 19), (1, 20)];
/// The picture's depth, for the program of [`Role::Misses`].
const DEPTH_OF_MISSES: Place = (0, 125);
/// What the first root constant of that program and of [`Role::Hits`] says its rays are from; from 2 on it is water, which keeps its sky.
const OPAQUE: u32 = 0;
const SEEN_THROUGH: u32 = 1;
/// The bytes of one place's light, and by how much more than the light around it is lit: with less a phone's screen is dark.
const MEASURED: u64 = 56;
const MEASURED_TIMES: f32 = 3.0;

/// By how much more than the texels around it, or than the room, a lone reflected hit is lit at most.
const HIT_MOST: f32 = 4.0;
/// On unless `SUSPECT_NATIVE_REFLECTION_CALM=0`: lone hits are held down (white dots beside bright windows, `docs/PC_RENDER.md`).
fn calm() -> bool {
    static ASKED: OnceLock<bool> = OnceLock::new();
    *ASKED.get_or_init(|| !std::env::var("SUSPECT_NATIVE_REFLECTION_CALM").is_ok_and(|v| matches!(v.trim(), "0" | "off")))
}

/// The player's choices, as the bits of floats.
struct Choices {
    share: AtomicU32,
    neutral: AtomicU32,
    reflections: AtomicU32,
    air: AtomicU32,
    mirror: AtomicU32,
    ares: AtomicU32,
    bounce: AtomicU32,
    contact: AtomicU32,
    directed: AtomicU32,
    /// [`governor`]: the frames a second wanted; 0: none.
    auto: AtomicU32,
}
static CHOICES: Choices = Choices {
    share: AtomicU32::new(0.8f32.to_bits()),
    neutral: AtomicU32::new(0),
    reflections: AtomicU32::new(1.0f32.to_bits()),
    air: AtomicU32::new(1f32.to_bits()),
    mirror: AtomicU32::new(1f32.to_bits()),
    ares: AtomicU32::new(ARES.to_bits()),
    bounce: AtomicU32::new(1f32.to_bits()),
    contact: AtomicU32::new(1.5f32.to_bits()),
    directed: AtomicU32::new(0),
    auto: AtomicU32::new(0),
};
/// The tier of [`ares`] nobody chose: balanced.
const ARES: f32 = 2.0;

/// The player chooses (nothing: as it usually is). They count from the next frame on, and only without rays.
pub(crate) fn set(of: Light, value: Option<f64>) {
    let (to, usual, most) = match of {
        Light::Estimate => (&CHOICES.share, 0.8, 4.0),
        Light::Neutral => (&CHOICES.neutral, 0.0, 2.0),
        Light::Reflections => (&CHOICES.reflections, 1.0, 1.0),
        Light::Air => (&CHOICES.air, 1.0, 16.0),
        Light::Mirror => (&CHOICES.mirror, 1.0, 16.0),
        Light::Ares => (&CHOICES.ares, ARES, 4.0),
        Light::Bounce => (&CHOICES.bounce, 1.0, 2.0),
        Light::Contact => (&CHOICES.contact, 1.5, 1.5),
        Light::Directed => (&CHOICES.directed, 0.0, 1.0),
        Light::Auto => (&CHOICES.auto, 0.0, 240.0),
        _ => return,
    };
    let value = value.filter(|v| v.is_finite()).map_or(usual, |v| v as f32).clamp(0.0, most);
    to.store(value.to_bits(), Relaxed);
}

/// The frames a second auto quality wants; 0: none.
pub(crate) fn auto_target() -> f32 {
    f32::from_bits(CHOICES.auto.load(Relaxed))
}

/// Of one moment.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Wanted {
    pub(super) share: f32,
    pub(super) neutral: f32,
    pub(super) reflections: f32,
    pub(super) air: f32,
    pub(super) mirror: f32,
    /// [`ares`]: the tier, what near things send, and the shade they make.
    pub(super) ares: f32,
    pub(super) bounce: f32,
    pub(super) contact: f32,
    /// Above 0: the light around comes from the side a place is open to.
    pub(super) directed: f32,
}

impl Wanted {
    fn ares(&self) -> ares::Wanted {
        ares::Wanted { tier: Tier::of(self.ares.into()), share: self.share, bounce: self.bounce, contact: self.contact, directed: self.directed > 0.0 }
    }

    pub(super) fn now() -> Wanted {
        let of = |v: &AtomicU32| f32::from_bits(v.load(Relaxed));
        let c = &CHOICES;
        Wanted { share: of(&c.share), neutral: of(&c.neutral), reflections: of(&c.reflections), air: of(&c.air), mirror: of(&c.mirror), ares: of(&c.ares), bounce: of(&c.bounce), contact: of(&c.contact), directed: of(&c.directed) }
    }

    /// Whether anything of ours follows the engine's program.
    fn follows(&self, role: Role) -> bool {
        match role {
            Role::Resolves | Role::Transparent | Role::Measures => self.share > 0.0,
            Role::Keeps => self.share > 0.0 || self.reflections > 0.0,
            Role::Air => self.share > 0.0 && self.air > 0.0,
            Role::Misses => self.reflections > 0.0,
            // (Whatever is chosen for reflections: the engine lights its hits either way. The room's light has to be known.)
            Role::Hits => calm() && (self.share > 0.0 || self.reflections > 0.0),
            Role::MirrorColours | Role::MirrorSky => self.share > 0.0 && self.mirror > 0.0,
        }
    }
}

/// Ours, in the order of [`CODE`].
#[derive(Clone, Copy, Debug)]
enum Part {
    Keep,
    Mean,
    Place,
    Gather,
    GatherMore,
    Raise,
    Air,
    Reflect,
    Bound,
    Neutral,
    Nothing,
    Measured,
    LoneHits,
}
const CODE: [&[u8]; 13] = [
    include_bytes!("../../shaders/estimate_keep.dxil"),
    include_bytes!("../../shaders/estimate_mean.dxil"),
    include_bytes!("../../shaders/estimate_place.dxil"),
    include_bytes!("../../shaders/estimate_gather.dxil"),
    include_bytes!("../../shaders/estimate_gather_more.dxil"),
    include_bytes!("../../shaders/estimate_raise.dxil"),
    include_bytes!("../../shaders/estimate_clear_air.dxil"),
    include_bytes!("../../shaders/estimate_reflect_light.dxil"),
    include_bytes!("../../shaders/estimate_bound_light.dxil"),
    include_bytes!("../../shaders/estimate_neutral.dxil"),
    include_bytes!("../../shaders/estimate_nothing.dxil"),
    include_bytes!("../../shaders/estimate_measured.dxil"),
    include_bytes!("../../shaders/estimate_lone_hits.dxil"),
];
const CORNER: &[u8] = include_bytes!("../../shaders/estimate_corner.dxil");
const MIRROR: &[u8] = include_bytes!("../../shaders/estimate_mirror.dxil");

/// The bytes of what is kept from frame to frame, as `shaders/estimate.hlsl` has it: the cells and the points.
const CELLS: u64 = 64 * 36;
const CELL_BYTES: u64 = (79 * CELLS + 2) * 16;
const POINT_BYTES: u64 = (160 * 90 * 16 + 2) * 16;

struct Passes {
    signature: ID3D12RootSignature,
    parts: Vec<ID3D12PipelineState>,
    /// For a mirror's view, by the format of what is drawn into.
    mirror: Mutex<Vec<(u32, Option<ID3D12PipelineState>)>>,
    cells: ID3D12Resource,
    points: ID3D12Resource,
}

/// The colours of a mirror's view as its mask was made from them: the texture's object, its description, its number, the view, and the frame.
#[derive(Clone, Copy)]
struct Colours {
    object: usize,
    shape: [u32; 14],
    id: u32,
    words: Option<[u32; 10]>,
    frame: u64,
}

/// What the renderer keeps for it.
pub(super) struct Estimate {
    /// Nothing is built for rays in this run.
    pub(super) without_rays: AtomicBool,
    passes: OnceLock<Option<Passes>>,
    colours: Mutex<Option<Colours>>,
    /// The roles somebody followed already (for the log).
    said: AtomicU32,
    /// What is near ([`ares`]).
    pub(super) ares: Ares,
}

impl Default for Estimate {
    fn default() -> Estimate {
        Estimate { without_rays: AtomicBool::new(!crate::render::light::rays()), passes: OnceLock::new(), colours: Mutex::default(), said: AtomicU32::new(0), ares: Ares::default() }
    }
}

// SAFETY: D3D12 objects are free-threaded; the rest is behind locks.
unsafe impl Send for Estimate {}
// SAFETY: as above.
unsafe impl Sync for Estimate {}

fn code(bytes: &[u8]) -> D3D12_SHADER_BYTECODE {
    D3D12_SHADER_BYTECODE { pShaderBytecode: bytes.as_ptr().cast(), BytecodeLength: bytes.len() }
}

impl Passes {
    fn new(device: &ID3D12Device) -> Result<Passes, String> {
        // SAFETY: plain creations; programs of ours, whose root signature stands in each of them.
        let (signature, parts) = unsafe {
            let signature: ID3D12RootSignature = device.CreateRootSignature(0, CODE[0]).map_err(err("the light estimate's root signature"))?;
            let make = |bytes: &&[u8]| {
                let mut desc =
                    D3D12_COMPUTE_PIPELINE_STATE_DESC { pRootSignature: std::mem::ManuallyDrop::new(Some(signature.clone())), CS: code(bytes), ..Default::default() };
                let made = device.CreateComputePipelineState::<ID3D12PipelineState>(&desc);
                std::mem::ManuallyDrop::drop(&mut desc.pRootSignature);
                made.map_err(err("a program of the light estimate"))
            };
            (signature.clone(), CODE.iter().map(make).collect::<Result<Vec<_>, _>>()?)
        };
        // (New memory of the card's is nought: nothing is kept yet, which the programs ask first.)
        Ok(Passes { signature, parts, mirror: Mutex::default(), cells: own_buffer(device, CELL_BYTES)?, points: own_buffer(device, POINT_BYTES)? })
    }

    /// The pipeline that adds light into a target of `format`.
    fn mirror(&self, device: &ID3D12Device, format: u32) -> Option<ID3D12PipelineState> {
        let mut made = self.mirror.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((_, p)) = made.iter().find(|m| m.0 == format) {
            return p.clone();
        }
        let mut blend = D3D12_BLEND_DESC::default();
        blend.RenderTarget[0] = D3D12_RENDER_TARGET_BLEND_DESC {
            BlendEnable: true.into(),
            SrcBlend: D3D12_BLEND_ONE,
            DestBlend: D3D12_BLEND_ONE,
            BlendOp: D3D12_BLEND_OP_ADD,
            SrcBlendAlpha: D3D12_BLEND_ZERO,
            DestBlendAlpha: D3D12_BLEND_ONE,
            BlendOpAlpha: D3D12_BLEND_OP_ADD,
            RenderTargetWriteMask: 0xf,
            ..Default::default()
        };
        let mut formats = [DXGI_FORMAT_UNKNOWN; 8];
        formats[0] = DXGI_FORMAT(format as i32);
        let mut desc = D3D12_GRAPHICS_PIPELINE_STATE_DESC {
            pRootSignature: std::mem::ManuallyDrop::new(Some(self.signature.clone())),
            VS: code(CORNER),
            PS: code(MIRROR),
            BlendState: blend,
            SampleMask: u32::MAX,
            RasterizerState: D3D12_RASTERIZER_DESC { FillMode: D3D12_FILL_MODE_SOLID, CullMode: D3D12_CULL_MODE_NONE, DepthClipEnable: true.into(), ..Default::default() },
            PrimitiveTopologyType: D3D12_PRIMITIVE_TOPOLOGY_TYPE_TRIANGLE,
            NumRenderTargets: 1,
            RTVFormats: formats,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            ..Default::default()
        };
        // SAFETY: the description names programs and a signature that live for the call.
        let p = unsafe { device.CreateGraphicsPipelineState::<ID3D12PipelineState>(&desc) };
        // SAFETY: made above, and not used again.
        unsafe { std::mem::ManuallyDrop::drop(&mut desc.pRootSignature) };
        let p = p.inspect_err(|e| tracing::warn!("mirror light: none into format {format}: {e}")).ok();
        made.push((format, p.clone()));
        p
    }
}

/// What our programs wrote is there for the next; with `all` what anybody did before is over (a mirror's pixels read our cells).
pub(super) fn barrier(list: &ID3D12GraphicsCommandList7, all: bool) {
    let (sync, access) = if all {
        (D3D12_BARRIER_SYNC_ALL, D3D12_BARRIER_ACCESS_COMMON)
    } else {
        (D3D12_BARRIER_SYNC_COMPUTE_SHADING, D3D12_BARRIER_ACCESS_UNORDERED_ACCESS)
    };
    let all = D3D12_GLOBAL_BARRIER { SyncBefore: sync, SyncAfter: sync, AccessBefore: access, AccessAfter: access };
    let group = D3D12_BARRIER_GROUP { Type: D3D12_BARRIER_TYPE_GLOBAL, NumBarriers: 1, Anonymous: D3D12_BARRIER_GROUP_0 { pGlobalBarriers: &all } };
    // SAFETY: a list of the caller's; the barrier lives for the call.
    unsafe { list.Barrier(&[group]) };
}

/// The formats of a depth texture; 32 bits of depth alone if `whole`.
fn is_depth(format: u32, whole: bool) -> bool {
    matches!(pc_format(format), 19 | 20 | 39 | 40) || !whole && matches!(pc_format(format), 44 | 45)
}

/// A texture at an entry.
struct Seen {
    slot: u32,
    object: usize,
    tex: Arc<Tex>,
    words: Option<[u32; 10]>,
}

impl Seen {
    fn size(&self) -> [u32; 2] {
        [self.tex.title.width as u32, self.tex.title.height]
    }
    /// It is the depth of a depth texture, not its stencil.
    fn shows_depth(&self, whole: bool) -> bool {
        let t = &self.tex.title;
        is_depth(t.format, whole) && !t.volume() && t.samples == 1 && self.tex.view(self.words.as_ref(), false).is_some_and(|(w, part)| part.plane == 0 && w[1] == 4)
    }
}

#[cfg(test)]
impl Estimate {
    /// The buffer of the cells, once there is one.
    pub(super) fn cells(&self) -> Option<ID3D12Resource> {
        Some(self.passes.get()?.as_ref()?.cells.clone())
    }
}

impl super::Renderer {
    /// Whether Ares lights the pictures now, and its milliseconds on the card a frame ([`crate::render::figures`]).
    pub(in crate::render) fn ares_now(&self) -> (bool, Option<f32>) {
        (self.estimate.ares.lights(self.space.frames()), self.estimate.ares.cost())
    }
}

/// Whether the picture's depth is also looked for among the textures a program takes by their numbers: on AMD's and Intel's cards, whose packs have
/// the program that resolves the light in its form without registers (`suspect_pack`'s `Ours::has_registers`: NVIDIA's alone have the other). Without
/// the depth the light of surfaces stays the engine's there and its probes' rays get no answer. `SUSPECT_NATIVE_AMD_DEPTH=0`: it is not.
fn by_number() -> bool {
    static SAID: OnceLock<Option<String>> = OnceLock::new();
    let said = SAID.get_or_init(|| std::env::var("SUSPECT_NATIVE_AMD_DEPTH").ok());
    looks_by_number(crate::render::card::radeon().is_some(), crate::render::card::is_intel(), said.as_deref())
}

pub(super) fn looks_by_number(amd: bool, intel: bool, said: Option<&str>) -> bool {
    (amd || intel) && said.is_none_or(|v| v.trim() != "0")
}

impl Recorder {
    /// What the program of the last draw or dispatch does that something of ours follows, while nothing is built for rays.
    #[inline]
    pub(super) fn role(&self) -> Option<Role> {
        let role = self.program.as_ref()?.1.role?;
        self.r.estimate.without_rays.load(Relaxed).then_some(role)
    }

    /// What a program of the engine's has at an entry, if it is a texture of the card's.
    ///
    /// # Safety
    /// Behind [`Recorder::arguments`] for it.
    unsafe fn seen(&mut self, n: usize, roots: &Roots, (param, entry): Place) -> Option<Seen> {
        let i = roots.table_at(param)?;
        // SAFETY: the caller's: the records are bound now.
        let (slot, says) = unsafe {
            let record = self.cell(n, i, entry).record;
            if record == 0 {
                return None;
            }
            (self.slot_of(n, i, entry), self.r.views.read(record)?)
        };
        let (object, words) = match says {
            Says::Shader { resource, desc } | Says::Unordered { resource, desc } => (resource.object, desc),
            Says::Placed { resource, desc, .. } if resource[0] != D3D12_RESOURCE_DIMENSION_BUFFER.0 as u32 => {
                let address = self.r.space.title_address(u64::from(desc[10]) | u64::from(desc[11]) << 32);
                let object = self.r.textures.target_at(address).or_else(|| self.r.textures.copied_at(address))?;
                (object, desc[..10].try_into().ok())
            }
            _ => return None,
        };
        Some(Seen { slot, object, tex: self.r.textures.get(object)?, words })
    }

    /// The first texture a program reads (two dimensions, no whole numbers) that `fits`; else the first that does of what it takes from the heap by
    /// its number alone. Programs of ours without a form with registers take all their textures so, and only `fits` tells what those are.
    ///
    /// # Safety
    /// As [`Self::seen`].
    unsafe fn read_by(&mut self, n: usize, roots: &Roots, plan: &Plan, fits: impl Fn(&Seen) -> bool) -> Option<Seen> {
        const FLAT: u8 = 2;
        let views = plan.stages.iter().flat_map(|s| &s.srvs).flat_map(|run| &run.views).filter(|(_, v)| v.shape == FLAT).map(|(_, v)| (v.slot, v.entry));
        // (Not on NVIDIA's cards: the programs there have their textures at registers.)
        let numbers = if by_number() { &plan.slot_entries[..] } else { &[] };
        for place in views.chain(numbers.iter().copied()) {
            // SAFETY: the caller's.
            if let Some(seen) = unsafe { self.seen(n, roots, place) }.filter(&fits) {
                return Some(seen);
            }
        }
        None
    }

    fn passes<'a>(&self) -> Option<&'a Passes> {
        let r = self.shared();
        let make = || Passes::new(&r.device).inspect_err(|e| tracing::warn!("light estimate: none: {e}")).ok();
        r.estimate.passes.get_or_init(make).as_ref()
    }

    /// The program of [`Role::Misses`] is left out: nearly every ray comes to it, and floors seen at a slant would be white with the sky. With the
    /// estimate for reflections it runs for what one sees through. The estimate goes over both.
    pub(super) fn misses_nothing(&self, pipe: Pipe) -> bool {
        match ctx!(self, pipe.values().1, u32) {
            OPAQUE => true,
            SEEN_THROUGH => !Wanted::now().follows(Role::Misses),
            _ => false,
        }
    }

    /// In place of that program: what its rays reflect is nothing.
    ///
    /// # Safety
    /// As [`Self::follow`].
    pub(super) unsafe fn reflect_nothing(&mut self, list: &ID3D12GraphicsCommandList7, pipe: Pipe) {
        // SAFETY: the caller's.
        unsafe {
            let Some(roots) = pipe.roots(self.ctx) else { return };
            let image = self.seen(1, &roots, written(Role::Misses));
            match image.filter(|i| pc_format(i.tex.title.format) == 26 && !i.tex.title.volume()) {
                Some(image) => self.run_passes(list, &image, image.slot, [0.0; 2], [0; 2], &[(Part::Nothing, image.size().map(|s| s.div_ceil(8)), 1)]),
                None => self.r.why("reflections without rays: no picture to clear"),
            }
        }
    }

    /// Passes of ours over `image`, with `depth` (a slot) and its size. The list's state for dispatches is ours then.
    unsafe fn run_passes(&mut self, list: &ID3D12GraphicsCommandList7, image: &Seen, depth: u32, [level, other]: [f32; 2], size: [u32; 2], parts: &[(Part, [u32; 2], u32)]) {
        let Some(p) = self.passes() else { return };
        let views = self.r.views.clone();
        let words = [level.to_bits(), other.to_bits(), size[0], size[1], 0, 0];
        // SAFETY: a list with the views' heap; the engine's program has just used what the two slots show, in the layouts they need; buffers and
        // programs that live as long as the renderer.
        unsafe {
            barrier(list, true);
            list.SetComputeRootSignature(&p.signature);
            list.SetComputeRoot32BitConstants(0, words.len() as u32, words.as_ptr().cast(), 0);
            list.SetComputeRootDescriptorTable(1, views.card(depth));
            list.SetComputeRootDescriptorTable(2, views.card(image.slot));
            list.SetComputeRootUnorderedAccessView(3, p.cells.GetGPUVirtualAddress());
            list.SetComputeRootUnorderedAccessView(4, p.points.GetGPUVirtualAddress());
            for &(part, [x, y], z) in parts {
                list.SetPipelineState(&p.parts[part as usize]);
                list.Dispatch(x, y, z);
                barrier(list, false);
            }
        }
        self.forget_state(1);
    }

    /// The pipeline and the arguments of one kind are set anew for the engine's next work.
    fn forget_state(&mut self, n: usize) {
        self.state = 0;
        self.sets[n].anew(0);
    }

    fn say_once(&self, role: Role, size: [u32; 2], with: f32) {
        let bit = 1 << role as u32;
        if self.r.estimate.said.fetch_or(bit, Relaxed) & bit == 0 {
            tracing::info!("light estimate: follows the engine's program that {role:?}, {}x{}, at {with}", size[0], size[1]);
        }
    }

    /// Behind a dispatch of the engine's program of `role`, with nothing built for rays.
    ///
    /// # Safety
    /// The dispatch was recorded just now, with [`Recorder::arguments`]; the context's thread.
    pub(super) unsafe fn follow(&mut self, list: &ID3D12GraphicsCommandList7, pipe: Pipe, plan: &Plan, role: Role) {
        const GATHERED: [(Part, [u32; 2], u32); 3] = [(Part::Place, [8, 9], 1), (Part::Gather, [5, 90], 1), (Part::GatherMore, [450, 1], 1)];
        let wanted = Wanted::now();
        let most = match role {
            Role::Misses => SEEN_THROUGH,
            Role::Hits => OPAQUE,
            _ => u32::MAX,
        };
        if !wanted.follows(role) || most != u32::MAX && ctx!(self, pipe.values().1, u32) > most {
            return;
        }
        // SAFETY: the caller's.
        unsafe {
            let Some(roots) = pipe.roots(self.ctx) else { return };
            if role == Role::Measures {
                return self.light_measured(list, pipe, &roots, wanted.share);
            }
            let volume = matches!(role, Role::Air | Role::Transparent);
            let format = if role == Role::Resolves { 42 } else { 26 };
            let image = self.seen(1, &roots, written(role));
            let Some(image) = image.filter(|i| pc_format(i.tex.title.format) == format && i.tex.title.volume() == volume) else {
                return self.r.why(&format!("light estimate: not where the engine {role:?}: another picture"));
            };
            let size = image.size();
            let groups = size.map(|s| s.div_ceil(8));
            match role {
                Role::Resolves if wanted.neutral > 0.0 => {
                    self.run_passes(list, &image, image.slot, [wanted.neutral, 0.0], size, &[(Part::Neutral, groups, 1)]);
                }
                Role::Resolves => {
                    let Some(depth) = self.read_by(1, &roots, plan, |s| s.shows_depth(false) && s.size() == size) else {
                        return self.r.why("light estimate: no depth of the picture's size where the engine resolves its light");
                    };
                    // (Looked up before our passes: they take the tables' state.)
                    let rough = ROUGH.map(|place| {
                        let there = if wanted.reflections > 0.0 { self.seen(1, &roots, place) } else { None };
                        there.filter(|i| pc_format(i.tex.title.format) == format && !i.tex.title.volume() && i.size() == size && i.object != image.object)
                    });
                    self.run_passes(list, &image, depth.slot, [wanted.share, 0.0], size, &GATHERED);
                    if !self.light_near(list, pipe, plan, (&depth, &image), size, &wanted) {
                        self.run_passes(list, &image, depth.slot, [wanted.share, 0.0], size, &[(Part::Raise, groups, 1)]);
                    }
                    self.light_rough(list, &rough, depth.slot, size, &wanted);
                }
                Role::Keeps => {
                    self.run_passes(list, &image, image.slot, [wanted.share, 0.0], size, &[(Part::Keep, [64, 36], 1), (Part::Mean, [1, 1], 1)]);
                    let r = self.shared();
                    let ares = wanted.ares();
                    if ares.tier != Tier::Off && ares.bounce > 0.0 {
                        self.mark(crate::render::clock::ARES, || "Ares lighting".into());
                    }
                    if r.estimate.ares.keep(list, r.views.card(image.slot), &ares) {
                        self.forget_state(1);
                    }
                }
                Role::Air | Role::Transparent => {
                    let most = if role == Role::Air { wanted.air } else { 1.0 };
                    let deep = image.tex.title.depth.div_ceil(2);
                    self.run_passes(list, &image, image.slot, [wanted.share, most], size, &[(Part::Air, groups, deep)]);
                }
                Role::Hits => self.run_passes(list, &image, image.slot, [HIT_MOST, 0.0], size, &[(Part::LoneHits, groups, 1)]),
                _ => {
                    // (Its picture is half the scene's.)
                    let twice = |s: &Seen| s.shows_depth(true) && (0..2).all(|i| s.size()[i].abs_diff(2 * size[i]) <= 1);
                    let depth = match self.seen(1, &roots, DEPTH_OF_MISSES).filter(&twice) {
                        None => self.read_by(1, &roots, plan, twice),
                        there => there,
                    };
                    match depth {
                        Some(depth) => {
                            let parts = [GATHERED[0], GATHERED[1], GATHERED[2], (Part::Reflect, groups, 1)];
                            self.run_passes(list, &image, depth.slot, [wanted.reflections, 0.0], depth.size(), &parts);
                        }
                        None => self.run_passes(list, &image, image.slot, [wanted.reflections, 0.0], size, &[(Part::Bound, groups, 1)]),
                    }
                }
            }
            self.say_once(role, size, wanted.share);
        }
    }

    /// The estimate in what rough surfaces mirror ([`ROUGH`]), while the player wants it in reflections.
    unsafe fn light_rough(&mut self, list: &ID3D12GraphicsCommandList7, rough: &[Option<Seen>; 2], depth: u32, size: [u32; 2], wanted: &Wanted) {
        if wanted.reflections <= 0.0 {
            return;
        }
        for image in rough {
            let Some(image) = image else {
                self.r.why("light estimate: no picture of what rough surfaces mirror where the engine resolves its light");
                continue;
            };
            let parts = [(Part::Raise, size.map(|s| s.div_ceil(8)), 1)];
            // SAFETY: the caller's.
            unsafe { self.run_passes(list, image, depth, [wanted.share * wanted.reflections, 0.0], size, &parts) };
        }
        static SAID: AtomicBool = AtomicBool::new(false);
        if rough.iter().all(Option::is_some) && !SAID.swap(true, Relaxed) {
            tracing::info!("light estimate: rough surfaces mirror the light around, not the open sky (reflection_estimate off: as the engine has it)");
        }
    }

    /// [`ares`] writes the light of the picture in the place of [`Part::Raise`]. Whether it did: it wants the camera the engine's program has.
    unsafe fn light_near(&mut self, list: &ID3D12GraphicsCommandList7, pipe: Pipe, plan: &Plan, (depth, image): (&Seen, &Seen), size: [u32; 2], wanted: &Wanted) -> bool {
        let mut wanted = wanted.ares();
        wanted.tier = governor::tier(wanted.tier, auto_target());
        if wanted.tier == Tier::Off {
            return false;
        }
        // SAFETY: the caller's.
        let Some(eye) = (unsafe { self.eye(pipe, plan) }) else {
            self.r.why("Ares: no camera where the engine resolves its light");
            return false;
        };
        let r = self.shared();
        let Some(p) = self.passes() else { return false };
        // SAFETY: plain questions.
        let [cells, points] = [&p.cells, &p.points].map(|b| unsafe { b.GetGPUVirtualAddress() });
        let bound = ares::Bound { depth: r.views.card(depth.slot), light: r.views.card(image.slot), cells, points };
        self.mark(crate::render::clock::ARES, || "Ares lighting".into());
        match r.estimate.ares.light(&r.device, list, &bound, size, eye, r.space.frames(), &wanted) {
            Ok(()) => {
                self.forget_state(1);
                static SAID: AtomicU32 = AtomicU32::new(0);
                let now = 1 + wanted.tier as u32 + if wanted.directed { 16 } else { 0 };
                if SAID.swap(now, Relaxed) != now {
                    tracing::info!("Ares: {:?}{}, {}x{}, {} MiB", wanted.tier, if wanted.directed { ", directional shade" } else { "" }, size[0], size[1], ares::bytes_for(size, wanted.directed) >> 20);
                }
                true
            }
            Err(why) => {
                self.r.why(&format!("Ares: {why}"));
                false
            }
        }
    }

    /// The camera among the constants the last dispatch has in its tables: all six programs that resolve light have it there.
    unsafe fn eye(&mut self, pipe: Pipe, plan: &Plan) -> Option<ares::Eye> {
        for (slot, entry) in plan.stages.iter().flat_map(|s| &s.cbvs).map(|c| (c.slot, c.entry)).chain(plan.constant_entries.iter().copied()) {
            // SAFETY: the caller's.
            let Some(Says::Constant { address, size }) = (unsafe { self.says(pipe, slot, entry) }) else { continue };
            let mut constants = [0u8; rr::VIEW];
            if size as usize == rr::VIEW
                // SAFETY: so many bytes of ours.
                && unsafe { self.r.space.read(self.r.space.title_address(address), constants.as_mut_ptr(), rr::VIEW as u64) }
                && let Some(eye) = rr::View::eye_of(&constants)
            {
                return Some(eye);
            }
        }
        None
    }

    /// The light the engine measured is no less than the light around.
    unsafe fn light_measured(&mut self, list: &ID3D12GraphicsCommandList7, pipe: Pipe, roots: &Roots, share: f32) {
        // SAFETY: the caller's: the engine's program wrote these bytes just now.
        unsafe {
            let (param, entry) = written(Role::Measures);
            let Some(i) = roots.table_at(param) else { return };
            let record = self.cell(1, i, entry).record;
            let Some((address, bytes)) = (record != 0).then(|| self.r.views.bytes_shown(record)).flatten() else {
                return self.r.why("light estimate: no bytes where the engine measures light");
            };
            let count = ctx!(self, pipe.values().1, u32).min(u32::try_from(bytes / MEASURED).unwrap_or(u32::MAX));
            let at = self.r.space.va(address);
            let Some(p) = self.passes().filter(|_| count != 0 && at != 0) else { return };
            let words = [(share * MEASURED_TIMES).to_bits(), 0, 0, 0, count, 0];
            barrier(list, true);
            list.SetComputeRootSignature(&p.signature);
            list.SetComputeRoot32BitConstants(0, words.len() as u32, words.as_ptr().cast(), 0);
            list.SetComputeRootUnorderedAccessView(3, p.cells.GetGPUVirtualAddress());
            list.SetComputeRootUnorderedAccessView(4, at);
            list.SetPipelineState(&p.parts[Part::Measured as usize]);
            list.Dispatch(count.div_ceil(32), 1, 1);
            barrier(list, false);
            self.forget_state(1);
            self.say_once(Role::Measures, [count, 1], share);
        }
    }

    /// Behind the draw that makes the mask of a mirror's view: which texture its colours are.
    ///
    /// # Safety
    /// As [`Self::follow`], for a draw.
    pub(super) unsafe fn note_mirror(&mut self, plan: &Plan) {
        // SAFETY: the caller's.
        unsafe {
            let Some(roots) = Pipe::Graphics.roots(self.ctx) else { return };
            let colours = self.read_by(0, &roots, plan, |s| matches!(pc_format(s.tex.title.format), 27..=29));
            let Some(c) = colours else { return self.r.why("mirror light: a mask without colours") };
            let Some(What::Texture { desc, .. }) = resources::what(c.object) else { return };
            let noted = Colours { object: c.object, shape: desc, id: c.tex.id, words: c.words, frame: self.r.space.frames() };
            *self.r.estimate.colours.lock().unwrap_or_else(|e| e.into_inner()) = Some(noted);
        }
    }

    /// Before the sky is drawn into a mirror's view, which is lit by then: the light around on its colours, within the sky's viewport and scissor.
    /// Whether something was recorded: the engine's targets, state and arguments have to be set again.
    ///
    /// # Safety
    /// Behind [`Recorder::bind_targets`] and [`Recorder::fixed_state`] for the sky's draw.
    pub(super) unsafe fn light_mirror(&mut self, list: &ID3D12GraphicsCommandList7) -> bool {
        let wanted = Wanted::now();
        if !wanted.follows(Role::MirrorSky) {
            return false;
        }
        let r = self.shared();
        let noted = *r.estimate.colours.lock().unwrap_or_else(|e| e.into_inner());
        let Some(c) = noted.filter(|c| c.frame == r.space.frames()) else {
            r.why("mirror light: no colours of the view in this frame");
            return false;
        };
        let Some(from) = r.textures.get(c.object).filter(|t| t.id == c.id) else { return false };
        let view = ctx!(self, at::TARGETS, usize);
        if view == 0 {
            return false;
        }
        // SAFETY: the target the engine has bound.
        let Ok((to, target)) = (unsafe { self.targets.get(&r.textures, view, false) }) else { return false };
        let (handle, format) = (target.at, target.format());
        let decode = match from.view(c.words.as_ref(), false).map(|(w, _)| w[0]) {
            Some(28) => 1.0f32,
            Some(29) => 0.0,
            _ => return false,
        };
        let flat = |t: &Tex| t.title.samples == 1 && !t.title.volume();
        if to.id == from.id || (to.title.width, to.title.height) != (from.title.width, from.title.height) || !flat(&to) || !flat(&from) {
            r.why("mirror light: the lit picture and the colours do not match");
            return false;
        }
        let Some((p, pipeline)) = self.passes().and_then(|p| Some((p, p.mirror(&r.device, format)?))) else { return false };
        let slot = self.ring_slots(1);
        r.views.own(slot, c.object, &c.shape, c.words.as_ref(), false);
        self.tracker.visit(&from, Range::whole(&from));
        self.tracker.memory();
        self.tracker.emit(list);
        let words = [(wanted.share * wanted.mirror).to_bits(), 0, 0, 0, 0, decode.to_bits()];
        // SAFETY: an open list with the views' heap; the colours are at home, the target is one; buffers and programs that live as long as the renderer.
        unsafe {
            list.SetGraphicsRootSignature(&p.signature);
            list.SetPipelineState(&pipeline);
            list.SetGraphicsRoot32BitConstants(0, words.len() as u32, words.as_ptr().cast(), 0);
            list.SetGraphicsRootDescriptorTable(1, r.views.card(slot));
            list.SetGraphicsRootUnorderedAccessView(3, p.cells.GetGPUVirtualAddress());
            list.SetGraphicsRootUnorderedAccessView(4, p.points.GetGPUVirtualAddress());
            list.OMSetRenderTargets(1, Some(&handle), false, None);
            list.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            list.DrawInstanced(3, 1, 0, 0);
        }
        self.tracker.after_visit(&from, Range::whole(&from));
        self.targets_of = None;
        self.fixed.topology = None;
        self.forget_state(0);
        self.say_once(Role::MirrorSky, [to.title.width as u32, to.title.height], wanted.share * wanted.mirror);
        true
    }
}
