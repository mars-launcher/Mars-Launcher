//! Ares: the light of what is near, for a picture without rays (`shaders/ares.hlsl`).
//!
//! The estimate ([`super::recorder::estimate`]) knows from afar, in cells, what light there is around a place. Ares looks at what stands close by: how much of
//! the light around it takes away, and what it sends out itself. It works at half the picture's size, keeps the light of the frames before where the
//! same surface was seen ([`Held::next`]), smooths it along surfaces and writes the light of each pixel in the estimate's place.
//!
//! What it needs of a frame is its depth and its camera. Where there is no camera, or its memory cannot be had, the estimate goes on as without Ares.
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock};

use windows::Win32::Graphics::Direct3D12::*;

use super::rays::own_buffer;
use crate::d3d::err;

/// How much it does, as the player chooses it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Tier {
    Off,
    Performance,
    Balanced,
    Quality,
    /// "Mock ray tracing": as far and as closely as Ares goes. Not rays: it sees what is on the screen only.
    Mock,
}

/// What a tier does.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Does {
    /// Lines through each point, and places on each side of it that are looked at.
    pub(super) slices: u32,
    pub(super) steps: u32,
    /// How far away the last one is, in metres.
    reach: f32,
    /// Frames that make up a point's light at the most.
    frames: u32,
    /// How often it is smoothed, each time with points twice as far apart.
    pub(super) smooths: u32,
    /// A pixel's light is from nine points around it, not from four.
    pub(super) wide: bool,
}

impl Tier {
    /// From the setting's number.
    pub(crate) fn of(choice: f64) -> Tier {
        match choice {
            c if c >= 3.5 => Tier::Mock,
            c if c >= 2.5 => Tier::Quality,
            c if c >= 1.5 => Tier::Balanced,
            c if c >= 0.5 => Tier::Performance,
            _ => Tier::Off,
        }
    }

    pub(super) const fn does(self) -> Option<Does> {
        match self {
            Tier::Off => None,
            Tier::Performance => Some(Does { slices: 1, steps: 4, reach: 4.0, frames: 24, smooths: 2, wide: false }),
            Tier::Balanced => Some(Does { slices: 2, steps: 6, reach: 6.0, frames: 20, smooths: 2, wide: false }),
            Tier::Quality => Some(Does { slices: 3, steps: 10, reach: 8.0, frames: 16, smooths: 3, wide: true }),
            Tier::Mock => Some(Does { slices: 4, steps: 16, reach: 14.0, frames: 16, smooths: 3, wide: true }),
        }
    }
}

/// The player's choices of one moment.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Wanted {
    pub(super) tier: Tier,
    /// Of all the light written; of what near things send; of the shade they make.
    pub(super) share: f32,
    pub(super) bounce: f32,
    pub(super) contact: f32,
    /// The light around comes from the side a place is open to, and lone glints are held down (`shaders/ares.hlsl`, `DIRECTED`).
    pub(super) directed: bool,
}

/// A camera.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Eye {
    /// To the right, up and back, in the world.
    pub(super) axes: [[f32; 3]; 3],
    pub(super) at: [f32; 3],
    /// The projection: across and up; the near plane's distance and what is added to the depth.
    pub(super) scale: [f32; 2],
    pub(super) near: f32,
    pub(super) bias: f32,
    /// By how much the picture is moved for this frame.
    pub(super) moved: [f32; 2],
}

/// The picture shows something else than the one of `before`: another shot, or another place. (Metres and turns no player and no car makes in a frame.)
fn cut(now: &Eye, before: &Eye) -> bool {
    let far: f32 = (0..3).map(|i| (now.at[i] - before.at[i]).powi(2)).sum();
    let same_way: f32 = (0..3).map(|i| now.axes[2][i] * before.axes[2][i]).sum();
    let zoom = now.scale[1] / before.scale[1];
    // (Asked so that what is no number is a cut.)
    !(far < 100.0 && same_way > 0.7 && (0.8..1.25).contains(&zoom))
}

/// From where a point is seen now (x to the right, y up, z away, and 1) to where it was seen then: three rows.
fn to_before(now: &Eye, before: &Eye) -> [[f32; 4]; 3] {
    // (The third axis points back, and z away.)
    let sign = [1.0, 1.0, -1.0];
    let along = |v: [f32; 3], axis: usize| (0..3).map(|i| v[i] * before.axes[axis][i]).sum::<f32>() * sign[axis];
    let step = [0, 1, 2].map(|i| now.at[i] - before.at[i]);
    [0, 1, 2].map(|to| {
        let [x, y, z] = [0, 1, 2].map(|of| along(now.axes[of], to) * sign[of]);
        [x, y, z, along(step, to)]
    })
}

/// The picture whose light is kept.
#[derive(Clone, Copy, Debug)]
struct Picture {
    size: [u32; 2],
    eye: Eye,
    frame: u64,
    turn: u32,
}

/// What a frame is recorded with.
#[derive(Clone, Copy, Debug)]
pub(super) struct Step {
    /// The light of the frame before is of use.
    pub(super) history: bool,
    pub(super) turn: u32,
    before: Eye,
}

/// Frames after which the light kept is old, and after which a smaller picture may take the memory of a larger one.
const OLD: u64 = 4;

/// Which picture the memory belongs to. The engine resolves the light of more than one in a frame at times (a mirror, a phone's camera): it is the largest's.
#[derive(Default)]
pub(super) struct Held(Option<Picture>);

impl Held {
    /// The next picture is to be recorded. None: it is a smaller one beside that whose light is kept, and goes without.
    pub(super) fn next(&mut self, size: [u32; 2], eye: Eye, frame: u64) -> Option<Step> {
        let recent = self.0.filter(|p| frame.abs_diff(p.frame) <= OLD);
        let points = |s: [u32; 2]| u64::from(s[0]) * u64::from(s[1]);
        if recent.is_some_and(|p| points(size) < points(p.size)) {
            return None;
        }
        let turn = self.0.map_or(0, |p| 1 - p.turn);
        let before = recent.filter(|p| p.size == size && !cut(&eye, &p.eye));
        self.0 = Some(Picture { size, eye, frame, turn });
        Some(Step { history: before.is_some(), turn, before: before.map_or(eye, |p| p.eye) })
    }
}

/// Where on the card what it reads and writes is: the picture's depth and light in the heap of views, and the estimate's two buffers.
#[derive(Clone, Copy)]
pub(super) struct Bound {
    pub(super) depth: D3D12_GPU_DESCRIPTOR_HANDLE,
    pub(super) light: D3D12_GPU_DESCRIPTOR_HANDLE,
    pub(super) cells: u64,
    pub(super) points: u64,
}

/// In the order of [`CODE`].
#[derive(Clone, Copy)]
enum Part {
    Look,
    Trace,
    Settle,
    Smooth,
    Raise,
    Keep,
}
const CODE: [&[u8]; 6] = [
    include_bytes!("../../shaders/ares_look.dxil"),
    include_bytes!("../../shaders/ares_trace.dxil"),
    include_bytes!("../../shaders/ares_settle.dxil"),
    include_bytes!("../../shaders/ares_smooth.dxil"),
    include_bytes!("../../shaders/ares_raise.dxil"),
    include_bytes!("../../shaders/ares_keep.dxil"),
];
/// The same programs, asked to run 32 lanes at a time ([`narrow`]).
const CODE_32: [&[u8]; 6] = [
    include_bytes!("../../shaders/ares_look_32.dxil"),
    include_bytes!("../../shaders/ares_trace_32.dxil"),
    include_bytes!("../../shaders/ares_settle_32.dxil"),
    include_bytes!("../../shaders/ares_smooth_32.dxil"),
    include_bytes!("../../shaders/ares_raise_32.dxil"),
    include_bytes!("../../shaders/ares_keep_32.dxil"),
];

/// [`CODE`] and [`CODE_32`] for [`Wanted::directed`]. What a point stands for and what surfaces send out are found as without it.
const CODE_DIRECTED: [&[u8]; 6] = [
    CODE[0],
    include_bytes!("../../shaders/ares_trace_directed.dxil"),
    include_bytes!("../../shaders/ares_settle_directed.dxil"),
    include_bytes!("../../shaders/ares_smooth_directed.dxil"),
    include_bytes!("../../shaders/ares_raise_directed.dxil"),
    CODE[5],
];
const CODE_DIRECTED_32: [&[u8]; 6] = [
    CODE_32[0],
    include_bytes!("../../shaders/ares_trace_directed_32.dxil"),
    include_bytes!("../../shaders/ares_settle_directed_32.dxil"),
    include_bytes!("../../shaders/ares_smooth_directed_32.dxil"),
    include_bytes!("../../shaders/ares_raise_directed_32.dxil"),
    CODE_32[5],
];

/// On unless `SUSPECT_NATIVE_ARES_WAVE32=0`: a driver chooses the size of the waves by itself; this takes the choice from it. Measured on an RX 6900 XT:
/// never slower, a little faster in one reading at Quality (0.314 ms against 0.337), and the same memory.
fn narrow() -> bool {
    static ASKED: OnceLock<bool> = OnceLock::new();
    *ASKED.get_or_init(|| !std::env::var("SUSPECT_NATIVE_ARES_WAVE32").is_ok_and(|v| matches!(v.trim(), "0" | "off")))
}

const WORDS: usize = 40;
/// Words of memory for each point of half the picture (`shaders/ares.hlsl`, `memory`).
const OF_A_POINT: u64 = 12;
/// Four more for [`Wanted::directed`]: which way it is open, for each of the four places of its light.
const OF_A_POINT_DIRECTED: u64 = 16;
const HISTORY: u32 = 1;
const SENT: u32 = 2;

struct Passes {
    signature: ID3D12RootSignature,
    parts: Vec<ID3D12PipelineState>,
    /// They are those of [`CODE_32`].
    narrow: bool,
}

/// Memory for pictures up to some size. A larger one gets new memory, and lists of before may still use the old: it stays until the end, which is a handful
/// of times in a game at the most.
#[derive(Default)]
struct Memory {
    all: Vec<(u64, ID3D12Resource)>,
    held: Held,
    /// The last picture was lit with [`Wanted::directed`].
    directed: bool,
    /// The constants of the last picture, for what follows it in the frame.
    last: Option<[u32; WORDS]>,
}
/// So often there is new memory; past it a larger picture goes without.
const MEMORIES: usize = 6;

/// What Ares takes of the card's time: a timestamp before and behind its passes, read some pictures later. Nothing waits for one.
struct Clock {
    marks: ID3D12QueryHeap,
    answers: ID3D12Resource,
    seen: *const u64,
    /// Ticks of a millisecond.
    rate: f64,
}

/// Pictures whose timestamps are there at once: by the time a place is used again, the card is long through with it.
const TIMED: u64 = 16;
/// Of a picture: its light, from and to, and what is kept for the next, from and to.
const MARKS: u64 = 4;

impl Clock {
    fn new(device: &ID3D12Device) -> Result<Clock, String> {
        let count = (TIMED * MARKS) as u32;
        let heap = D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_READBACK, ..Default::default() };
        let desc = super::space::buffer_desc(u64::from(count) * 8, D3D12_RESOURCE_FLAG_NONE);
        // SAFETY: plain creations; the descriptions live for the calls. The buffer stays mapped as long as it lives, and is all noughts at first.
        unsafe {
            let of = D3D12_COMMAND_QUEUE_DESC { Type: D3D12_COMMAND_LIST_TYPE_COMPUTE, ..Default::default() };
            let queue: ID3D12CommandQueue = device.CreateCommandQueue(&of).map_err(err("Ares: a queue to ask"))?;
            let rate = queue.GetTimestampFrequency().map_err(err("Ares: the card's clock"))? as f64 / 1000.0;
            let (mut marks, mut answers): (Option<ID3D12QueryHeap>, Option<ID3D12Resource>) = (None, None);
            let of = D3D12_QUERY_HEAP_DESC { Type: D3D12_QUERY_HEAP_TYPE_TIMESTAMP, Count: count, NodeMask: 0 };
            device.CreateQueryHeap(&of, &mut marks).map_err(err("Ares: timestamps"))?;
            let state = D3D12_RESOURCE_STATE_COPY_DEST;
            device.CreateCommittedResource(&heap, D3D12_HEAP_FLAG_NONE, &desc, state, None, &mut answers).map_err(err("Ares: room for timestamps"))?;
            let (marks, answers) = (marks.ok_or("no timestamps")?, answers.ok_or("no room for timestamps")?);
            let mut seen = std::ptr::null_mut();
            answers.Map(0, None, Some(&mut seen)).map_err(err("Ares: timestamps to read"))?;
            Ok(Clock { marks, answers, seen: seen.cast_const().cast(), rate })
        }
    }

    /// Timestamp `n` of picture `picture`.
    fn mark(&self, list: &ID3D12GraphicsCommandList7, picture: u64, n: u64) {
        // SAFETY: a list of the caller's; a place inside the heap.
        unsafe { list.EndQuery(&self.marks, D3D12_QUERY_TYPE_TIMESTAMP, (picture % TIMED * MARKS + n) as u32) };
    }

    /// The two from `n` on are asked for.
    fn ask(&self, list: &ID3D12GraphicsCommandList7, picture: u64, n: u64) {
        let first = picture % TIMED * MARKS + n;
        // SAFETY: as above; the answers have a place for each.
        unsafe { list.ResolveQueryData(&self.marks, D3D12_QUERY_TYPE_TIMESTAMP, first as u32, 2, &self.answers, first * 8) };
    }

    /// Milliseconds between the two from `n` on in the place `picture` is about to use: those of [`TIMED`] pictures ago.
    fn before(&self, picture: u64, n: u64) -> f64 {
        let at = |n| {
            // SAFETY: inside the buffer, which stays mapped; the card writes whole words.
            unsafe { self.seen.add((picture % TIMED * MARKS + n) as usize).read_volatile() }
        };
        at(n + 1).saturating_sub(at(n)) as f64 / self.rate
    }
}

#[derive(Default)]
pub(super) struct Ares {
    /// Without and with [`Wanted::directed`]; each is made when it is first asked for.
    passes: [OnceLock<Option<Passes>>; 2],
    memory: Mutex<Memory>,
    /// Somebody kept what surfaces send out since the memory is what it is.
    sent: AtomicBool,
    clock: OnceLock<Option<Clock>>,
    /// Pictures lit so far, and what one takes on the card: milliseconds as the bits of a number, a slow mean. 0: not known yet.
    lit: AtomicU64,
    takes: AtomicU32,
}

// SAFETY: D3D12 objects are free-threaded; the rest is behind a lock.
unsafe impl Send for Ares {}
// SAFETY: as above.
unsafe impl Sync for Ares {}

const fn half(size: [u32; 2]) -> [u32; 2] {
    [size[0].div_ceil(2), size[1].div_ceil(2)]
}

#[cfg(test)]
impl Ares {
    /// The frame it last lit, and whether it has what surfaces sent out.
    pub(super) fn lit(&self) -> (Option<u64>, bool) {
        (self.memory.lock().unwrap().held.0.map(|p| p.frame), self.sent.load(Relaxed))
    }
}

/// The bytes for a picture of `size`.
pub(super) fn bytes_for(size: [u32; 2], directed: bool) -> u64 {
    let [x, y] = half(size).map(|s| u64::from(s.div_ceil(8)));
    x * y * 64 * if directed { OF_A_POINT_DIRECTED } else { OF_A_POINT } * 4
}

impl Passes {
    fn new(device: &ID3D12Device, directed: bool) -> Result<Passes, String> {
        let (code, code_32) = if directed { (&CODE_DIRECTED, &CODE_DIRECTED_32) } else { (&CODE, &CODE_32) };
        if narrow() {
            if !super::card::waves_of_32(device) {
                tracing::warn!("Ares: this card has no waves of 32: the usual programs run");
            } else {
                match Passes::of(device, code_32, true) {
                    Ok(passes) => {
                        tracing::info!("Ares: its programs run in waves of 32");
                        return Ok(passes);
                    }
                    Err(why) => tracing::warn!("Ares: no programs in waves of 32, the usual ones run: {why}"),
                }
            }
        }
        Passes::of(device, code, false)
    }

    fn of(device: &ID3D12Device, code: &[&[u8]; 6], narrow: bool) -> Result<Passes, String> {
        // SAFETY: plain creations; programs of ours, whose root signature stands in each of them.
        unsafe {
            let signature: ID3D12RootSignature = device.CreateRootSignature(0, code[0]).map_err(err("Ares: the root signature"))?;
            let make = |bytes: &&[u8]| {
                let mut desc = D3D12_COMPUTE_PIPELINE_STATE_DESC {
                    pRootSignature: std::mem::ManuallyDrop::new(Some(signature.clone())),
                    CS: D3D12_SHADER_BYTECODE { pShaderBytecode: bytes.as_ptr().cast(), BytecodeLength: bytes.len() },
                    ..Default::default()
                };
                let made = device.CreateComputePipelineState::<ID3D12PipelineState>(&desc);
                std::mem::ManuallyDrop::drop(&mut desc.pRootSignature);
                made.map_err(err("Ares: a program"))
            };
            let parts = code.iter().map(make).collect::<Result<Vec<_>, _>>()?;
            Ok(Passes { signature, parts, narrow })
        }
    }
}

/// What was written is there for the next; with `all` what anybody did before is over.
fn barrier(list: &ID3D12GraphicsCommandList7, all: bool) {
    let (sync, access) = if all {
        (D3D12_BARRIER_SYNC_ALL, D3D12_BARRIER_ACCESS_COMMON)
    } else {
        (D3D12_BARRIER_SYNC_COMPUTE_SHADING, D3D12_BARRIER_ACCESS_UNORDERED_ACCESS)
    };
    let one = D3D12_GLOBAL_BARRIER { SyncBefore: sync, SyncAfter: sync, AccessBefore: access, AccessAfter: access };
    let group = D3D12_BARRIER_GROUP { Type: D3D12_BARRIER_TYPE_GLOBAL, NumBarriers: 1, Anonymous: D3D12_BARRIER_GROUP_0 { pGlobalBarriers: &one } };
    // SAFETY: a list of the caller's; the barrier lives for the call.
    unsafe { list.Barrier(&[group]) };
}

/// The constants as the programs have them.
fn words(size: [u32; 2], eye: &Eye, step: &Step, flags: u32, tick: u64, wanted: &Wanted, does: &Does) -> [u32; WORDS] {
    let small = half(size);
    let f = f32::to_bits;
    let rows = to_before(eye, &step.before);
    let mut w = [0; WORDS];
    w[..8].copy_from_slice(&[size[0], size[1], small[0], small[1], small[0].div_ceil(8), flags, tick as u32, step.turn]);
    w[8..16].copy_from_slice(&[eye.scale[0], eye.scale[1], eye.near, eye.bias, eye.moved[0], eye.moved[1], step.before.moved[0], step.before.moved[1]].map(f));
    w[16..20].copy_from_slice(&[step.before.scale[0], step.before.scale[1], wanted.share, wanted.bounce].map(f));
    w[20..32].iter_mut().zip(rows.iter().flatten()).for_each(|(to, v)| *to = f(*v));
    w[32..36].copy_from_slice(&[f(wanted.contact), f(does.reach), does.slices, does.steps]);
    w[36..40].copy_from_slice(&[does.frames, 1, does.wide.into(), 0]);
    w
}
const SPREAD: usize = 37;
const FROM: usize = 39;

impl Ares {
    fn passes(&self, device: &ID3D12Device, directed: bool) -> Option<&Passes> {
        self.passes[usize::from(directed)].get_or_init(|| Passes::new(device, directed).inspect_err(|e| tracing::warn!("Ares: none: {e}")).ok()).as_ref()
    }

    /// Milliseconds of the card for a picture, once there are answers of its clock.
    pub(super) fn cost(&self) -> Option<f32> {
        Some(f32::from_bits(self.takes.load(Relaxed))).filter(|ms| *ms > 0.0)
    }

    /// Whether it lit one of the pictures of late; `frame` is the number of this one.
    pub(super) fn lights(&self, frame: u64) -> bool {
        const LATE: u64 = 60;
        self.memory.lock().unwrap_or_else(|e| e.into_inner()).held.0.is_some_and(|p| frame.abs_diff(p.frame) <= LATE)
    }

    /// The answers for the picture whose place among the timestamps is used next.
    fn hears(&self, clock: &Clock, picture: u64) {
        let ms = (clock.before(picture, 0) + clock.before(picture, 2)) as f32;
        if picture < TIMED || !(ms > 0.0 && ms < 1000.0) {
            return;
        }
        let mean = self.cost().map_or(ms, |was| was + 0.1 * (ms - was));
        self.takes.store(mean.to_bits(), Relaxed);
    }

    /// Behind the engine's program that resolves a picture's light, and the estimate's that gather the light around: the light of each pixel is written.
    /// An error says why not; then nothing is recorded, and the estimate writes it.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn light(
        &self, device: &ID3D12Device, list: &ID3D12GraphicsCommandList7, bound: &Bound, size: [u32; 2], eye: Eye, frame: u64, wanted: &Wanted,
    ) -> Result<(), &'static str> {
        let does = wanted.tier.does().ok_or("it is off")?;
        let passes = self.passes(device, wanted.directed).ok_or("its programs could not be made")?;
        if !eye.axes.iter().flatten().chain(&eye.at).chain(&eye.scale).chain(&eye.moved).all(|v| v.is_finite()) || !(eye.near > 0.0) {
            return Err("the camera is none");
        }
        let mut memory = self.memory.lock().unwrap_or_else(|e| e.into_inner());
        if memory.directed != wanted.directed {
            // What is kept of the frames before does not say which way a place is open, or is old in that.
            memory.held = Held::default();
            memory.directed = wanted.directed;
        }
        let bytes = bytes_for(size, wanted.directed);
        if !memory.all.last().is_some_and(|m| m.0 >= bytes) {
            if memory.all.len() >= MEMORIES {
                return Err("the picture's size changed too often");
            }
            let new = own_buffer(device, bytes).inspect_err(|e| tracing::warn!("Ares: no memory: {e}")).map_err(|_| "there is no memory for it")?;
            memory.all.push((bytes, new));
            memory.held = Held::default();
            self.sent.store(false, Relaxed);
        }
        let step = memory.held.next(size, eye, frame).ok_or("a smaller picture beside the one it keeps")?;
        if !step.history {
            self.sent.store(false, Relaxed);
        }
        let flags = if step.history { HISTORY } else { 0 } | if self.sent.load(Relaxed) { SENT } else { 0 };
        let mut w = words(size, &eye, &step, flags, frame, wanted, &does);
        memory.last = Some(w);
        let (small, whole) = (half(size).map(|s| s.div_ceil(8)), size.map(|s| s.div_ceil(8)));
        let clock = self.clock.get_or_init(|| Clock::new(device).inspect_err(|why| tracing::warn!("{why}")).ok()).as_ref();
        let picture = self.lit.fetch_add(1, Relaxed);
        if let Some(clock) = clock {
            self.hears(clock, picture);
        }
        // (By then the mean has settled. Now and again, as it goes by the place and the tier.)
        if picture % 3600 == 600 && let Some(ms) = self.cost() {
            let waves = if passes.narrow { "waves of 32" } else { "waves as the driver picks" };
            tracing::info!("Ares: {waves}, {:?}, {}x{}: {ms:.3} ms a picture on the card", wanted.tier, size[0], size[1]);
        }
        // SAFETY: a list with the views' heap; the engine's program has just used what the two slots show, in the layouts they need; buffers and programs
        // that live as long as the renderer.
        unsafe {
            barrier(list, true);
            if let Some(clock) = clock {
                clock.mark(list, picture, 0);
            }
            list.SetComputeRootSignature(&passes.signature);
            list.SetComputeRootDescriptorTable(1, bound.depth);
            list.SetComputeRootDescriptorTable(2, bound.light);
            list.SetComputeRootUnorderedAccessView(3, bound.cells);
            list.SetComputeRootUnorderedAccessView(4, bound.points);
            list.SetComputeRootUnorderedAccessView(5, memory.all.last().map_or(0, |m| m.1.GetGPUVirtualAddress()));
            let smooths = (0..does.smooths).map(|n| (Part::Smooth, 1 << n, n));
            let all = [(Part::Look, 1, 0), (Part::Trace, 1, 0), (Part::Settle, 1, 0)].into_iter().chain(smooths).chain([(Part::Raise, 1, does.smooths)]);
            for (part, spread, from) in all {
                (w[SPREAD], w[FROM]) = (spread, from);
                list.SetComputeRoot32BitConstants(0, WORDS as u32, w.as_ptr().cast(), 0);
                list.SetPipelineState(&passes.parts[part as usize]);
                let [x, y] = if matches!(part, Part::Raise) { whole } else { small };
                list.Dispatch(x, y, 1);
                barrier(list, false);
            }
            if let Some(clock) = clock {
                clock.mark(list, picture, 1);
                clock.ask(list, picture, 0);
            }
        }
        Ok(())
    }

    /// Behind the engine's program that keeps what surfaces send out (`image`, in the heap of views): kept for the next frame. Whether it was.
    pub(super) fn keep(&self, list: &ID3D12GraphicsCommandList7, image: D3D12_GPU_DESCRIPTOR_HANDLE, wanted: &Wanted) -> bool {
        if wanted.tier == Tier::Off || wanted.bounce <= 0.0 {
            return false;
        }
        let memory = self.memory.lock().unwrap_or_else(|e| e.into_inner());
        let (Some(Some(passes)), Some(w), Some(m)) = (self.passes[usize::from(memory.directed)].get(), &memory.last, memory.all.last()) else { return false };
        // (Of the picture `light` counted last.)
        let (clock, picture) = (self.clock.get().and_then(Option::as_ref), self.lit.load(Relaxed).saturating_sub(1));
        // SAFETY: as in `light`.
        unsafe {
            barrier(list, true);
            if let Some(clock) = clock {
                clock.mark(list, picture, 2);
            }
            list.SetComputeRootSignature(&passes.signature);
            list.SetComputeRoot32BitConstants(0, WORDS as u32, w.as_ptr().cast(), 0);
            // (The depth's table is not read by this program, but has to be one.)
            list.SetComputeRootDescriptorTable(1, image);
            list.SetComputeRootDescriptorTable(2, image);
            list.SetComputeRootUnorderedAccessView(5, m.1.GetGPUVirtualAddress());
            list.SetPipelineState(&passes.parts[Part::Keep as usize]);
            list.Dispatch(w[2].div_ceil(8), w[3].div_ceil(8), 1);
            barrier(list, false);
            if let Some(clock) = clock {
                clock.mark(list, picture, 3);
                clock.ask(list, picture, 2);
            }
        }
        self.sent.store(true, Relaxed);
        true
    }
}

#[cfg(test)]
#[path = "ares_tests.rs"]
mod tests;
