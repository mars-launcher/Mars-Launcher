//! Water fixes ported from VODKA Continued (GPL-3.0-or-later), read from the text of our replacements and worked through on the processor.

const SUBMERGED: &str = include_str!("../../../shaders/replace/926c46bab3b86bd6.compute.hlsl");

/// The froxel columns group `g` of 8 pixels writes, of `columns` over an image `pixels` wide: the shader's arithmetic.
fn footprint(g: u32, pixels: u32, columns: u32) -> std::ops::Range<u32> {
    let group_uv = (1.0 / pixels as f32) * 8.0;
    let edge = |g: u32| ((g as f32 * group_uv).clamp(0.0, 1.0) * columns as f32 + 0.5).floor() as u32;
    edge(g)..edge(g + 1)
}

/// Under water, every column of the volume is written by one group of pixels and no second one.
#[test]
fn every_column_under_water_is_written_once() {
    for store in ["v120[uint3(x, y, uint(z))]", "v140[uint3(x, y, uint(z))]", "y < K.cellEnd.y", "x < K.cellEnd.x"] {
        assert_eq!(SUBMERGED.matches(store).count(), 1, "{store}");
    }
    // (Across and down, at several sizes of picture and volume.)
    for (pixels, columns) in [(1920, 160), (1080, 90), (1280, 240), (960, 320), (540, 68), (1707, 214), (720, 128)] {
        let written: Vec<u32> = (0..u32::div_ceil(pixels, 8)).flat_map(|g| footprint(g, pixels, columns)).collect();
        assert_eq!(written, (0..columns).collect::<Vec<_>>(), "{pixels} {columns}");
    }
}

const TILE_LISTS: &str = include_str!("../../../shaders/replace/1aa247ed3653b616.compute.hlsl");

/// Each tile of water takes its place in a list with an atomic add of its own. Handing places out for a whole wave at once, as the
/// translation does, left most tiles lit by lamps dark.
#[test]
fn every_tile_of_water_takes_its_own_place() {
    let code: String = TILE_LISTS.lines().map(|l| l.split("//").next().unwrap_or("")).collect::<Vec<_>>().join("\n");
    assert_eq!(code.matches("InterlockedAdd(raw_at(r, off), 1u, n)").count(), 1);
    assert!(!code.contains("Wave"), "no operation across lanes");
}

/// The noise against which `f0c91b4d2578f5bf` fades reflections out, at a pixel, in the frame it takes the number `n` for.
fn noise(x: f32, y: f32, n: u32) -> f32 {
    let shift = 5.588_238 * n as f32;
    (52.982_918 * (0.067_110_56 * (x + shift) + 0.005_837_15 * (y + shift)).fract()).fract()
}

/// The largest gap, over a block of pixels, between a fade and the share of frames that pass it when one frame in `stride` is seen, as one place
/// of an upscaler's jitter so long sees them: what of the noise stays on the screen as grain.
fn worst_gap(stride: u32, read: fn(u32) -> u32) -> f32 {
    let mut worst = 0.0f32;
    for (x, y) in (0..64).flat_map(|y| (0..64).map(move |x| (x as f32 + 0.5, y as f32 + 0.5))) {
        for fade in [0.25, 0.5, 0.75] {
            let passes = (0..8).filter(|n| fade > noise(x, y, read(n * stride))).count();
            worst = worst.max((passes as f32 / 8.0 - fade).abs());
        }
    }
    worst
}

/// The noise takes the whole number of the frame, not its last three bits, and averages to the fade at every place of the jitter.
#[test]
fn the_grain_of_half_rough_floors_averages_out() {
    for source in [
        include_str!("../../../shaders/replace/f0c91b4d2578f5bf.compute.hlsl"),
        include_str!("../../../shaders/replace/f0c91b4d2578f5bf.compute.rooted.hlsl"),
    ] {
        assert_eq!(source.matches("eval_ign(pCenter, (float)((frameIdx5504 + 4u) & 0xffu))").count(), 1);
    }
    for stride in [8, 16, 32] {
        let (last_bits, whole) = (worst_gap(stride, |f| (f & 7) + 4), worst_gap(stride, |f| (f + 4) & 0xff));
        assert!(last_bits >= 0.75, "{stride}: {last_bits}");
        assert!(whole <= 0.26, "{stride}: {whole}");
    }
}
