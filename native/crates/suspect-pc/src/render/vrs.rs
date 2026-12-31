//! Coarser shading towards the edges of the picture (`SUSPECT_NATIVE_VRS`): the card's variable rate shading, tier 2.
//!
//! A small picture with one byte for each tile of the screen says for how many pixels the pixel program runs once: 1x1 in the middle, then a ring
//! of 2x1 (at the sides) and 1x2 (above and below), and 2x2 outside that. It counts only for draws into the scene's own targets, which are known
//! by its depth: the one bound with the engine's surfaces ([`rr::SURFACES`]), at the same size. Shadow maps, smaller targets and the interface do
//! not have it bound, so every pixel of theirs is shaded; so is that of a draw whose pixel program writes memory by its address or leaves out pixels
//! by the quad mask. Depth and the
//! edges of triangles are at full size either way. Programs for dispatches are not touched by it. Not done: coarser shading where things move fast.
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::sync::{Mutex, MutexGuard, OnceLock, PoisonError};

use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::core::Interface;

use super::Recorder;
use crate::d3d::err;
use crate::render::layouts::Bound;
use crate::render::rr;

/// 0 off, 1 low, 2 medium, 3 high.
static LEVEL: AtomicU32 = AtomicU32::new(0);
/// Levels over [`LEVEL`] that auto quality adds ([`crate::render::governor`]).
static MORE: AtomicU32 = AtomicU32::new(0);
/// The card was asked, and it cannot.
static CANNOT: AtomicBool = AtomicBool::new(false);

/// The player chooses (nothing: off).
pub(crate) fn set(level: Option<f64>) {
    LEVEL.store(level.map_or(0, |l| l.clamp(0.0, 3.0) as u32), Relaxed);
}

/// The levels there are over the player's choice.
pub(crate) fn room() -> u8 {
    if CANNOT.load(Relaxed) { 0 } else { 3u32.saturating_sub(LEVEL.load(Relaxed)) as u8 }
}

/// Auto quality adds so many levels. The player's choice stays as it is.
pub(crate) fn more(levels: u32) {
    MORE.store(levels, Relaxed);
}

/// How far from the middle every pixel is shaded, in half widths and half heights of the picture.
fn full(level: u32) -> f32 {
    match level {
        1 => 0.8,
        2 => 0.7,
        _ => 0.6,
    }
}

/// How wide the ring is where two pixels share one.
const RING: f32 = 0.2;

/// The `D3D12_SHADING_RATE` of each tile of `tile` pixels of a picture of `size`, row by row.
fn pattern([width, height]: [u32; 2], tile: u32, level: u32) -> Vec<u8> {
    let full = full(level);
    // The middle of the part of a tile that is in the picture, from -1 to 1.
    let middle = |n: u32, of: u32| (n * tile + ((n + 1) * tile).min(of)) as f32 / of as f32 - 1.0;
    let mut all = Vec::new();
    for y in 0..height.div_ceil(tile) {
        let v = middle(y, height);
        for x in 0..width.div_ceil(tile) {
            let u = middle(x, width);
            let far = u.hypot(v);
            let rate = if far < full {
                D3D12_SHADING_RATE_1X1
            } else if far >= full + RING {
                D3D12_SHADING_RATE_2X2
            } else if u.abs() >= v.abs() {
                D3D12_SHADING_RATE_2X1
            } else {
                D3D12_SHADING_RATE_1X2
            };
            all.push(rate.0 as u8);
        }
    }
    all
}

/// Frames without the scene's surfaces after which a smaller size is taken for the scene's.
const STALE: u64 = 30;

/// Which depth textures are the scene's.
#[derive(Default)]
struct Scene {
    size: [u32; 2],
    /// When its surfaces were bound last.
    frame: u64,
    depths: [Option<u32>; 4],
    next: usize,
}

impl Scene {
    /// The surfaces were bound with the depth texture number `depth`. A smaller view (a mirror's, a screen in the world) does not take over.
    fn surfaces(&mut self, size: [u32; 2], depth: u32, frame: u64) {
        let area = |[w, h]: [u32; 2]| u64::from(w) * u64::from(h);
        if size != self.size {
            if area(size) < area(self.size) && frame.saturating_sub(self.frame) < STALE {
                return;
            }
            *self = Scene { size, ..Default::default() };
        }
        self.frame = frame;
        if !self.depths.contains(&Some(depth)) {
            self.depths[self.next] = Some(depth);
            self.next = (self.next + 1) % self.depths.len();
        }
    }

    fn has(&self, size: [u32; 2], depth: u32) -> bool {
        size == self.size && self.depths.contains(&Some(depth))
    }
}

/// For the one line in the log.
#[derive(Default)]
struct Count {
    first: Option<u64>,
    frame: u64,
    passes: u32,
}

/// The picture of rates of a size and a level; nothing: it could not be made.
type Rates = ([u32; 2], u32, Option<ID3D12Resource>);

/// What the renderer keeps for it.
#[derive(Default)]
pub(super) struct Vrs {
    /// The card's tile in pixels; 0: it cannot.
    tile: OnceLock<u32>,
    scene: Mutex<Scene>,
    /// They stay, so no list loses one it names. (Some KiB each.)
    images: Mutex<Vec<Rates>>,
    count: Mutex<Count>,
    said: AtomicBool,
}

// SAFETY: D3D12 objects are free-threaded; the rest is behind locks.
unsafe impl Send for Vrs {}
// SAFETY: as above.
unsafe impl Sync for Vrs {}

fn lock<T>(of: &Mutex<T>) -> MutexGuard<'_, T> {
    of.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Vrs {
    fn tile(&self, device: &ID3D12Device) -> u32 {
        *self.tile.get_or_init(|| {
            let mut said = D3D12_FEATURE_DATA_D3D12_OPTIONS6::default();
            // SAFETY: a plain query with the structure it writes.
            let known = unsafe { device.CheckFeatureSupport(D3D12_FEATURE_D3D12_OPTIONS6, (&raw mut said).cast(), size_of_val(&said) as u32) }.is_ok();
            let tile = if known && said.VariableShadingRateTier.0 >= D3D12_VARIABLE_SHADING_RATE_TIER_2.0 { said.ShadingRateImageTileSize } else { 0 };
            if tile == 0 {
                CANNOT.store(true, Relaxed);
                tracing::info!("PC renderer: coarse shading: this card has no variable rate shading of tier 2: every pixel is shaded");
            }
            tile
        })
    }

    fn image(&self, device: &ID3D12Device, size: [u32; 2], tile: u32, level: u32) -> Option<ID3D12Resource> {
        let mut images = lock(&self.images);
        if let Some((.., image)) = images.iter().find(|(s, l, _)| (*s, *l) == (size, level)) {
            return image.clone();
        }
        let image = make(device, size, tile, level).inspect_err(|e| tracing::warn!("PC renderer: coarse shading: {e}")).ok();
        images.push((size, level, image.clone()));
        image
    }

    /// A pass of `frame` took the picture of rates. The log hears once how many do in a frame.
    fn took(&self, frame: u64, tile: u32, size: [u32; 2]) {
        if self.said.load(Relaxed) {
            return;
        }
        let mut c = lock(&self.count);
        let first = *c.first.get_or_insert(frame);
        if frame != c.frame {
            // (The first frame may have begun before it was switched on.)
            if c.passes > 0 && c.frame != first && !self.said.swap(true, Relaxed) {
                let [w, h] = size.map(|n| n.div_ceil(tile));
                let passes = c.passes;
                tracing::info!("PC renderer: coarse shading: tiles of {tile} pixels, picture of rates {w}x{h} for {}x{}, {passes} passes in a frame", size[0], size[1]);
            }
            (c.frame, c.passes) = (frame, 0);
        }
        c.passes += 1;
    }
}

/// Makes the picture of rates and has the card fill it, on a queue of its own that waits for nothing, and waits for that: it is there before any
/// list that names it runs. Once for a size and a level.
fn make(device: &ID3D12Device, size: [u32; 2], tile: u32, level: u32) -> Result<ID3D12Resource, String> {
    let [width, height] = size.map(|n| n.div_ceil(tile));
    let pitch = width.next_multiple_of(D3D12_TEXTURE_DATA_PITCH_ALIGNMENT);
    let rates = pattern(size, tile, level);
    let one = DXGI_SAMPLE_DESC { Count: 1, Quality: 0 };

    let from_desc = D3D12_RESOURCE_DESC {
        Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
        Width: u64::from(pitch) * u64::from(height),
        Height: 1,
        DepthOrArraySize: 1,
        MipLevels: 1,
        SampleDesc: one,
        Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
        ..Default::default()
    };
    let upload = D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_UPLOAD, ..Default::default() };
    let mut bytes: Option<ID3D12Resource> = None;
    // SAFETY: a plain creation.
    unsafe { device.CreateCommittedResource(&upload, D3D12_HEAP_FLAG_NONE, &from_desc, D3D12_RESOURCE_STATE_GENERIC_READ, None, &mut bytes) }
        .map_err(err("its bytes"))?;
    let bytes = bytes.ok_or("no bytes for it")?;
    let mut mapped = std::ptr::null_mut();
    // SAFETY: a buffer of `pitch * height` bytes that the processor writes; `rates` has `width * height`.
    unsafe {
        bytes.Map(0, None, Some(&mut mapped)).map_err(err("the mapping of its bytes"))?;
        for (y, row) in rates.chunks_exact(width as usize).enumerate() {
            std::ptr::copy_nonoverlapping(row.as_ptr(), mapped.cast::<u8>().add(y * pitch as usize), row.len());
        }
        bytes.Unmap(0, None);
    }

    let desc = D3D12_RESOURCE_DESC1 {
        Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
        Width: width.into(),
        Height: height,
        DepthOrArraySize: 1,
        MipLevels: 1,
        Format: DXGI_FORMAT_R8_UINT,
        SampleDesc: one,
        ..Default::default()
    };
    let own = D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() };
    let newer: ID3D12Device10 = device.cast().map_err(err("the device is no ID3D12Device10"))?;
    let mut image: Option<ID3D12Resource> = None;
    // SAFETY: a plain creation.
    unsafe { newer.CreateCommittedResource3(&own, D3D12_HEAP_FLAG_NONE, &desc, D3D12_BARRIER_LAYOUT_COPY_DEST, None, None, None, &mut image) }
        .map_err(err("the picture of rates"))?;
    let image = image.ok_or("no picture of rates")?;

    let kind = D3D12_COMMAND_LIST_TYPE_DIRECT;
    // SAFETY: plain creations; a list of ours that names what lives until the card is through with it, which is waited for.
    unsafe {
        let queue: ID3D12CommandQueue =
            device.CreateCommandQueue(&D3D12_COMMAND_QUEUE_DESC { Type: kind, ..Default::default() }).map_err(err("a queue"))?;
        let allocator: ID3D12CommandAllocator = device.CreateCommandAllocator(kind).map_err(err("memory for a list"))?;
        let list: ID3D12GraphicsCommandList7 = device.CreateCommandList(0, kind, &allocator, None).map_err(err("a list"))?;
        let fence: ID3D12Fence = device.CreateFence(0, D3D12_FENCE_FLAG_NONE).map_err(err("a fence"))?;
        let to = D3D12_TEXTURE_COPY_LOCATION {
            pResource: std::mem::transmute_copy(&image),
            Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
            Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { SubresourceIndex: 0 },
        };
        let footprint = D3D12_SUBRESOURCE_FOOTPRINT { Format: DXGI_FORMAT_R8_UINT, Width: width, Height: height, Depth: 1, RowPitch: pitch };
        let from = D3D12_TEXTURE_COPY_LOCATION {
            pResource: std::mem::transmute_copy(&bytes),
            Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
            Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { PlacedFootprint: D3D12_PLACED_SUBRESOURCE_FOOTPRINT { Offset: 0, Footprint: footprint } },
        };
        list.CopyTextureRegion(&to, 0, 0, 0, &from, None);
        let barrier = D3D12_TEXTURE_BARRIER {
            SyncBefore: D3D12_BARRIER_SYNC_COPY,
            SyncAfter: D3D12_BARRIER_SYNC_ALL,
            AccessBefore: D3D12_BARRIER_ACCESS_COPY_DEST,
            AccessAfter: D3D12_BARRIER_ACCESS_SHADING_RATE_SOURCE,
            LayoutBefore: D3D12_BARRIER_LAYOUT_COPY_DEST,
            LayoutAfter: D3D12_BARRIER_LAYOUT_SHADING_RATE_SOURCE,
            pResource: std::mem::transmute_copy(&image),
            Subresources: D3D12_BARRIER_SUBRESOURCE_RANGE { IndexOrFirstMipLevel: u32::MAX, ..Default::default() },
            Flags: D3D12_TEXTURE_BARRIER_FLAG_NONE,
        };
        let group = D3D12_BARRIER_GROUP { Type: D3D12_BARRIER_TYPE_TEXTURE, NumBarriers: 1, Anonymous: D3D12_BARRIER_GROUP_0 { pTextureBarriers: &barrier } };
        list.Barrier(&[group]);
        list.Close().map_err(err("a list that does not close"))?;
        queue.ExecuteCommandLists(&[Some(list.cast::<ID3D12CommandList>().map_err(err("a list"))?)]);
        queue.Signal(&fence, 1).map_err(err("a signal"))?;
        // (With no event the call returns when the fence is there.)
        fence.SetEventOnCompletion(1, Default::default()).map_err(err("the wait"))?;
    }
    Ok(image)
}

/// The picture of rates that the bound targets take.
pub(super) struct Coarse {
    image: ID3D12Resource,
    /// Of the targets.
    size: [u32; 2],
    tile: u32,
}

impl Recorder {
    /// For the targets just bound, seen in `formats` (the colours): their picture of rates. None: every pixel of theirs is shaded.
    pub(super) fn coarse_for(&self, formats: &[u32]) -> Option<Coarse> {
        let level = (LEVEL.load(Relaxed) + MORE.load(Relaxed)).min(3);
        if level == 0 || self.compute_queue || formats.is_empty() {
            return None;
        }
        let r = self.shared();
        let tile = r.vrs.tile(&r.device);
        if tile == 0 {
            return None;
        }
        let depth = self.bound.iter().find(|b| b.tex.depth())?;
        let size = [depth.tex.title.width as u32, depth.tex.title.height];
        let fits = |b: &Bound| {
            let t = &b.tex.title;
            [t.width as u32, t.height] == size && t.samples == 1 && !t.volume() && b.range.mips[0] == 0 && b.range.slices == [0, 1]
        };
        if !self.bound.iter().all(fits) {
            return None;
        }
        {
            let mut scene = lock(&r.vrs.scene);
            if formats == rr::SURFACES {
                scene.surfaces(size, depth.tex.id, r.space.frames());
            }
            if !scene.has(size, depth.tex.id) {
                return None;
            }
        }
        Some(Coarse { image: r.vrs.image(&r.device, size, tile, level)?, size, tile })
    }

    /// Before a draw: the picture of rates is set if the draw `may` take it, is into targets that have one and over all of them; if not, every
    /// pixel is shaded. (A list begins that way.)
    ///
    /// # Safety
    /// `list` is the open list of this recorder.
    pub(super) unsafe fn shade(&mut self, list: &ID3D12GraphicsCommandList7, may: bool) {
        let viewport = self.fixed.viewport.map(|v| v.map(f32::from_bits));
        let coarse = self.coarse.as_ref().filter(|c| {
            let [w, h] = c.size.map(|n| n as f32);
            may && viewport.is_some_and(|[x, y, across, down, ..]| x == 0.0 && y == 0.0 && across == w && down == h)
        });
        let want = coarse.map_or(0, |c| c.image.as_raw() as usize);
        if self.fixed.shading == want {
            return;
        }
        self.fixed.shading = want;
        // SAFETY: the caller's; the card has tier 2 or there is no picture to set; the picture stays as long as the renderer, in its layout.
        unsafe {
            match coarse {
                Some(c) => {
                    // The draw's own rate and its primitive's stay, and the picture's goes over them.
                    let combine = [D3D12_SHADING_RATE_COMBINER_PASSTHROUGH, D3D12_SHADING_RATE_COMBINER_OVERRIDE];
                    list.RSSetShadingRateImage(&c.image);
                    list.RSSetShadingRate(D3D12_SHADING_RATE_1X1, Some(combine.as_ptr()));
                    let r = self.shared();
                    r.vrs.took(r.space.frames(), c.tile, c.size);
                }
                None => {
                    list.RSSetShadingRate(D3D12_SHADING_RATE_1X1, None);
                    list.RSSetShadingRateImage(None);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_middle_is_fine_and_the_edges_are_coarse() {
        let [fine, tall, wide, coarse] =
            [D3D12_SHADING_RATE_1X1, D3D12_SHADING_RATE_1X2, D3D12_SHADING_RATE_2X1, D3D12_SHADING_RATE_2X2].map(|r| r.0 as u8);
        // 100x50 tiles.
        let high = pattern([1600, 800], 16, 3);
        assert_eq!(high.len(), 5000);
        let at = |x: usize, y: usize| high[y * 100 + x];
        assert_eq!([at(50, 25), at(13, 25), at(50, 6), at(0, 0), at(99, 49)], [fine, wide, tall, coarse, coarse]);
        // The lower the level, the farther out it begins.
        assert_eq!(pattern([1600, 800], 16, 1)[25 * 100 + 13], fine);
        // A tile that sticks out of the picture counts by the part inside.
        assert_eq!(pattern([20, 20], 16, 3).len(), 4);
    }

    #[test]
    fn a_smaller_view_is_not_the_scene() {
        let mut s = Scene::default();
        s.surfaces([1920, 1080], 7, 1);
        s.surfaces([960, 540], 8, 2);
        assert!(s.has([1920, 1080], 7) && !s.has([960, 540], 8) && !s.has([1920, 1080], 8));
        // The game draws smaller from now on.
        s.surfaces([960, 540], 9, 100);
        assert!(s.has([960, 540], 9) && !s.has([1920, 1080], 7));
    }
}
