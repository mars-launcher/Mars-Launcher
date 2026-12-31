// Ares (src/render/ares.rs): the light of what is near, for a picture without rays. `estimate.hlsl` knows the light around a place from afar, in cells;
// this finds what stands close by. For each point of half the picture it looks along a few lines on the screen and notes which part of the half
// sphere over the surface something covers. What is covered gets the light that thing sends out, and the rest the light around. So creases are dark, and
// bright walls tint what stands before them, out of one walk.
//
//   dxc -HV 2018 -T cs_6_0 -E <entry> -Fo <entry>.dxil ares.hlsl      (entries: ares_look, ares_trace, ares_settle, ares_smooth, ares_raise, ares_keep)
//   dxc -HV 2018 -T cs_6_6 -D LANES=32 -E <entry> -Fo <entry>_32.dxil ares.hlsl      (the same for SUSPECT_NATIVE_ARES_WAVE32, 32 lanes at a time)
//
// The way of noting: "Screen Space Indirect Lighting with Visibility Bitmask" (Therrien, Levesque, Gilet 2023); the weight of the parts: "Practical
// Realtime Strategies for Accurate Indirect Occlusion" (Jimenez and others 2016). Written anew here. Nothing newer than shader model 6.0 is used,
// but for the size of the waves where that is asked for. No program here asks which lane it is, so the size changes the speed and not the picture.
//
// With `-D DIRECTED` (`ares_directional`, off as delivered; entries ares_trace, ares_settle, ares_smooth and ares_raise, into <entry>_directed.dxil and
// <entry>_directed_32.dxil) it also keeps which way a point is open, and the light around comes from there: a place beside a wall loses the light of the
// wall's side and not that of the other. Without it these programs are what they were, instruction for instruction.
#ifdef LANES
#define WAVES [WaveSize(LANES)]
#else
#define WAVES
#endif
#define RS "RootConstants(num32BitConstants=40, b0), DescriptorTable(SRV(t0, flags=DESCRIPTORS_VOLATILE|DATA_VOLATILE))," \
           "DescriptorTable(UAV(u0, flags=DESCRIPTORS_VOLATILE)), UAV(u1), UAV(u2), UAV(u3)"
// The memory of `estimate.hlsl`, by the same names (a test compares them).
#define CX 64
#define CY 36
#define CELLS (CX * CY)
#define PX 160
#define PY 90
#define WHERE (2 * CELLS + 1)
#define DEPTHS (WHERE + CELLS)
#define WHOLE (DEPTHS + 75 * CELLS)
#define POINTS_READY (PX * PY * 3)
#define OTHERS (POINTS_READY + 1)
#define OTHER_Z (OTHERS + PX * PY * 9)

cbuffer Set : register(b0) {
    // The picture, and what is worked in: half of it.
    uint2 full; uint2 small;
    // Blocks of 8x8 in a row; HISTORY and SENT; the frame's number, for the noise; which side of the memory is written.
    uint tiles; uint flags; uint tick; uint turn;
    // The camera: what a metre at a metre's distance is in the picture, the depth's near plane and shift, and by how much the picture is moved.
    float2 scale; float near; float bias;
    float2 moved; float2 moved_before;
    // That of the picture before; the shares of the light in all and of what near things send.
    float2 scale_before; float level; float bounce;
    // From where a point is seen now to where it was seen then.
    float4 back_x; float4 back_y; float4 back_z;
    // The share of the shade; how far it looks, in metres; along how many lines, and at how many places on each side of the point.
    float contact; float reach; uint lines; uint steps;
    // Frames that make up a point's light at the most; how far apart the smoothing reads; whether the picture takes nine points for a pixel, not four;
    // and where the smoothing reads (what it writes is the other).
    uint most; uint spread; uint wide; uint from;
};
#define HISTORY 1u
#define SENT 2u

Texture2D<float> depth : register(t0);
RWTexture2D<uint> light : register(u0);
RWStructuredBuffer<float4> cells : register(u1);
RWStructuredBuffer<float4> points : register(u2);
// All of ours, one word each unless said: how far each point is (two sides), which way it faces, the light sent out there, then of two words each the
// light with its history (two sides) and two places to work in. A word of light, and one of how open (16 bits) and of how many frames (8).
RWByteAddressBuffer memory : register(u3);
#define ALL (tiles * ((small.y + 7) / 8) * 64)
#define FAR(side) ((side) * ALL)
#define FACES (2 * ALL)
#define SENDS (3 * ALL)
#define KEPT(side) ((4 + 2 * (side)) * ALL)
#define WORK(side) ((8 + 2 * (side)) * ALL)
#ifdef DIRECTED
// Behind all that, one word each, in the same order as those of the light: which way it is open (`Lit::bent`).
#define BENT(place) ((place) / 2 + 10 * ALL)
#endif

static const float3 LUMA = float3(0.2126, 0.7152, 0.0722);
static const float PI = 3.14159265;
// Farther than this is the sky.
static const float SKY = 900.0;
// As in `estimate.hlsl`: the slow mean's share of a point's light, and how much brighter than it a lamp may count.
static const float MEAN_SHARE = 0.5;
static const float LAMP_MOST = 3.0;
// The slow means are no more than so many times as bright as this frame is. Coming in from the sun, the rooms were lit by the street for seconds.
static const float MEAN_MOST = 2.0;
// Things are taken to be as thick as this, and a part of their distance.
static const float THICK = 0.25;

// A point's place in the memory: blocks lie together, as neighbours are read together.
uint at(int2 p) {
    uint2 q = uint2(clamp(p, int2(0, 0), int2(small) - 1));
    return ((q.y >> 3) * tiles + (q.x >> 3)) * 64 + ((q.y & 7) << 3 | (q.x & 7));
}
float far_at(uint side, int2 p) { return asfloat(memory.Load((FAR(side) + at(p)) * 4)); }

// R9G9B9E5, as the engine has its light.
uint pack(float3 c) {
    c = clamp(c, 0.0, 65408.0);
    float top = max(c.r, max(c.g, c.b));
    int e = clamp(int(floor(log2(max(top, 1e-9)))) + 16, 0, 31);
    float by = exp2(float(24 - e));
    if (top * by >= 511.5) { e = min(e + 1, 31); by = exp2(float(24 - e)); }
    uint3 m = min(uint3(c * by + 0.5), 511u);
    return m.r | (m.g << 9) | (m.b << 18) | (uint(e) << 27);
}
float3 unpack(uint v) { return float3(v & 511, v >> 9 & 511, v >> 18 & 511) * exp2(float(v >> 27) - 24.0); }

float3 sound(float3 c) {
    // (Each by itself: with one bad colour the others would go too.)
    return float3(isfinite(c.x) ? max(c.x, 0.0) : 0.0, isfinite(c.y) ? max(c.y, 0.0) : 0.0, isfinite(c.z) ? max(c.z, 0.0) : 0.0);
}

#ifdef DIRECTED
// Each part from -2 to 2, in 11, 11 and 10 bits; nought is nought.
uint pack_bent(float3 v) {
    v = float3(isfinite(v.x) ? v.x : 0.0, isfinite(v.y) ? v.y : 0.0, isfinite(v.z) ? v.z : 0.0);
    int3 i = int3(round(clamp(v * 0.5, -1.0, 1.0) * float3(1023.0, 1023.0, 511.0)));
    return (uint(i.x) & 2047) | (uint(i.y) & 2047) << 11 | uint(i.z) << 22;
}
float3 unpack_bent(uint v) { return float3(int(v << 21) >> 21, int(v << 10) >> 21, int(v) >> 22) * 2.0 / float3(1023.0, 1023.0, 511.0); }
#endif

struct Lit {
    float3 light; float open; uint frames;
#ifdef DIRECTED
    // For each covered part of the half sphere, the way the surface faces less 1.5 times the way to that part. (The mean way of a half sphere, each part by
    // the light it gives, is 2/3 long.) So it is nought in the open, and through `open` it is by how much the mean open way is off the surface's.
    float3 bent;
#endif
};
Lit lit_at(uint place, int2 p) {
    uint2 v = memory.Load2((place + 2 * at(p)) * 4);
    Lit l;
    l.light = unpack(v.x);
    l.open = float(v.y & 0xffff) / 65535.0;
    l.frames = v.y >> 16 & 255;
#ifdef DIRECTED
    l.bent = unpack_bent(memory.Load((BENT(place) + at(p)) * 4));
#endif
    return l;
}
void put_lit(uint place, int2 p, Lit l) {
    memory.Store2((place + 2 * at(p)) * 4, uint2(pack(sound(l.light)), uint(saturate(l.open) * 65535.0 + 0.5) | l.frames << 16));
#ifdef DIRECTED
    memory.Store((BENT(place) + at(p)) * 4, pack_bent(l.bent));
#endif
}

// Which way a surface faces, in 15 bits each, and in the last two which of the four pixels the point is.
uint pack_face(float3 n, uint which) {
    n /= abs(n.x) + abs(n.y) + abs(n.z);
    float2 o = n.z >= 0.0 ? n.xy : (1.0 - abs(n.yx)) * float2(n.x >= 0.0 ? 1.0 : -1.0, n.y >= 0.0 ? 1.0 : -1.0);
    uint2 q = uint2(saturate(o * 0.5 + 0.5) * 32767.0 + 0.5);
    return q.x | q.y << 15 | which << 30;
}
float3 face(uint v) {
    float2 o = float2(v & 32767, v >> 15 & 32767) / 32767.0 * 2.0 - 1.0;
    float3 n = float3(o, 1.0 - abs(o.x) - abs(o.y));
    float t = saturate(-n.z);
    n.xy += float2(n.x >= 0.0 ? -t : t, n.y >= 0.0 ? -t : t);
    return normalize(n);
}

// ---- Places. x to the right, y up, z away from the eye, in metres.

float away(float d) { return min(near / max(d + bias, 1e-7), 1000.0); }
// `at`: from 0 to 1 over the picture.
float3 place(float2 at, float z) {
    float2 ndc = float2(at.x * 2.0 - 1.0, 1.0 - at.y * 2.0) + moved;
    return float3(ndc / scale * z, z);
}
float3 of_pixel(int2 p) {
    p = clamp(p, int2(0, 0), int2(full) - 1);
    return place((float2(p) + 0.5) / float2(full), away(depth.Load(int3(p, 0))));
}
// The pixel of the whole picture a point stands for.
int2 pixel(int2 p, uint which) { return min(p * 2 + int2(which & 1, which >> 1), int2(full) - 1); }
float3 of_point(int2 p, uint which) { return place((float2(pixel(p, which)) + 0.5) / float2(full), far_at(turn, p)); }

float3 facing(int2 p, float3 c) {
    float3 l = of_pixel(p + int2(-1, 0)), r = of_pixel(p + int2(1, 0));
    float3 u = of_pixel(p + int2(0, -1)), d = of_pixel(p + int2(0, 1));
    // The nearer neighbour of the two, by where a flat surface would go on. (1/z is even over it.)
    float3 dx = abs(l.z - c.z) < abs(r.z - c.z) ? c - l : r - c;
    float3 dy = abs(u.z - c.z) < abs(d.z - c.z) ? c - u : d - c;
    float3 n = normalize(cross(dy, dx) + float3(0, 0, -1e-9));
    return dot(n, c) > 0.0 ? -n : n;
}

// Where a place was in the picture before: x and y from 0 to 1, z its distance then.
float3 before(float3 p) {
    float4 v = float4(p, 1.0);
    float3 b = float3(dot(v, back_x), dot(v, back_y), dot(v, back_z));
    if (b.z < 1e-3) return float3(-1.0, -1.0, 0.0);
    float2 ndc = b.xy * scale_before / b.z - moved_before;
    return float3(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5, b.z);
}
bool within(float2 at) { return all(at >= 0.0) && all(at < 1.0); }

// ---- What each point of half the picture stands for: by turns the nearest and the farthest of its four pixels, so that beside every edge there are points on
// both sides of it.

[RootSignature(RS)]
WAVES
[numthreads(8, 8, 1)]
void ares_look(uint3 id : SV_DispatchThreadID) {
    if (any(id.xy >= small)) return;
    int2 p = int2(id.xy);
    bool nearest = ((id.x ^ id.y) & 1) == 0;
    float best = 0.0;
    uint which = 0;
    for (uint i = 0; i < 4; i++) {
        float d = depth.Load(int3(pixel(p, i), 0));
        if (i == 0 || (nearest ? d > best : d < best)) { best = d; which = i; }
    }
    int2 q = pixel(p, which);
    float3 c = of_pixel(q);
    memory.Store((FAR(turn) + at(p)) * 4, asuint(c.z));
    memory.Store((FACES + at(p)) * 4, pack_face(facing(q, c), which));
}

// ---- The walk.

float noise(float2 p) { return frac(52.9829189 * frac(dot(p, float2(0.06711056, 0.00583715)))); }

// The light a point of the frame before sends, seen now at `p` of the screen and at `where` in the room.
float3 sent(int2 p, float3 where, float held) {
    float3 l;
    float3 b = before(where);
    int2 q = int2(b.xy * float2(small));
    if ((flags & SENT) != 0 && within(b.xy) && abs(far_at(1 - turn, q) - b.z) < 0.1 * b.z) {
        l = unpack(memory.Load((SENDS + at(q)) * 4));
    } else {
        // What was not seen then sends what its part of the picture does.
        uint2 c = min(uint2(p) * uint2(CX, CY) / small, uint2(CX, CY) - 1);
        l = sound(cells[c.y * CX + c.x].rgb);
    }
    // The engine lights what is beside a lamp by itself.
    return l / max(1.0, dot(l, LUMA) / held);
}

// How much of the light over a surface comes from between the way it faces least and an angle `h` from the eye's direction, both in one plane;
// `g`: the surface's own angle there. (The whole is `cos g + g sin g`.)
float upto(float h, float g) { return (h < 0.0 ? -0.25 : 0.25) * (cos(g) - cos(2.0 * h - g) + 2.0 * h * sin(g)); }

[RootSignature(RS)]
WAVES
[numthreads(8, 8, 1)]
void ares_trace(uint3 id : SV_DispatchThreadID) {
    if (any(id.xy >= small)) return;
    int2 p = int2(id.xy);
    uint faces = memory.Load((FACES + at(p)) * 4);
    float3 c = of_point(p, faces >> 30);
    Lit found;
    found.light = 0.0;
    found.open = 1.0;
    found.frames = 1;
#ifdef DIRECTED
    found.bent = 0.0;
    float3 bent = 0.0;
#endif
    // So many points are as wide as it looks. In the distance that is nothing.
    float span = min(reach * scale.y * 0.5 * float(small.y) / c.z, 0.8 * float(small.y));
    if (c.z >= SKY || span < 1.5) {
        put_lit(WORK(0), p, found);
        return;
    }
    float3 n = face(faces), v = -normalize(c);
    // (A little off the surface: the depth is not exact.)
    c += n * (0.002 + 0.0015 * c.z);
    float held = clamp(LAMP_MOST * max(dot(sound(cells[CELLS].rgb), LUMA), cells[WHOLE].w), 1e-3, 20.0);
    float turned = noise(float2(p) + 5.588238 * float(tick & 63));
    float shift = frac(noise(float2(p.yx) + 47.0) + 0.61803399 * float(tick & 63));
    float whole = 0.0, open = 0.0;
    float3 light_sum = 0.0;
    for (uint s = 0; s < lines; s++) {
        float a = (float(s) + turned) * PI / float(lines);
        float2 way = float2(cos(a), sin(a));
        // The plane of the eye's direction and the line; in it the surface faces along `m`.
        float3 along = float3(way.x, -way.y, 0.0);
        along = normalize(along - dot(along, v) * v);
        float3 axis = cross(along, v);
        float3 m = n - axis * dot(n, axis);
        float size = length(m);
        if (size < 1e-3) continue;
        float g = acos(clamp(dot(m, v) / size, -1.0, 1.0)) * (dot(m, along) < 0.0 ? -1.0 : 1.0);
        float least = upto(g - 0.5 * PI, g), all_of_it = cos(g) + g * sin(g);
        float weight = size * all_of_it;
        uint covered = 0;
        // The place looked at before on each side, and which part it is seen at. At first the point itself, whose surface ends the half sphere.
        float3 last[2] = { float3(0.0, 0.0, 0.0), float3(0.0, 0.0, 0.0) };
        float last_part[2] = { 1.0, 0.0 };
        for (uint i = 0; i < 2 * steps; i++) {
            // By turns to one side and the other, each time farther out.
            float side = (i & 1) == 0 ? 1.0 : -1.0;
            float t = (float(i >> 1) + shift) / float(steps);
            int2 q = p + int2(round(way * side * (1.0 + t * t * span)));
            if (any(q < 0) || any(q >= int2(small)) || all(q == p)) continue;
            float z = far_at(turn, q);
            if (z >= SKY) { last[i & 1] = float3(0.0, 0.0, 1e9); continue; }
            float3 o = place((float2(q) * 2.0 + 1.0) / float2(full), z);
            float3 d = o - c;
            float dd = dot(d, d);
            // One surface goes from the last place to this one if it is not much farther away or nearer than it lies beside it.
            float3 between = d - last[i & 1];
            bool joined = abs(between.z) < length(between.xy) + THICK;
#ifdef DIRECTED
            // Where the part that ends here began: at the last place, or at first along the surface.
            float3 began = dot(last[i & 1], last[i & 1]) > 0.0 ? last[i & 1] : d - n * dot(d, n);
#endif
            last[i & 1] = d;
            // What is near the end of the reach fades, so that nothing jumps in or out.
            float fades = saturate(2.0 - 2.0 * dd / (reach * reach));
            if (fades <= 0.0) continue;
            float3 behind = d - v * (THICK + 0.02 * z);
            float2 h = side * acos(clamp(float2(dot(d, v) / sqrt(dd + 1e-8), dot(behind, v) / sqrt(dot(behind, behind) + 1e-8)), -1.0, 1.0));
            h = clamp(h, g - 0.5 * PI, g + 0.5 * PI);
            float2 part = saturate((float2(upto(h.x, g), upto(h.y, g)) - least) / all_of_it);
            // Then all between the two is covered, not only what this place is thick.
            if (joined) part.y = (i & 1) == 0 ? max(part.y, last_part[0]) : min(part.y, last_part[1]);
            last_part[i & 1] = part.x;
            float low = min(part.x, part.y), high = max(part.x, part.y);
            uint first = uint(low * 32.0 + 0.5), count = uint((high - low) * fades * 32.0 + 0.5);
            // (From the side the point sees first, which is the one towards the eye. Of what goes on from the last place, from there.)
            if (joined ? part.x < part.y : part.x > part.y) first = uint(high * 32.0 + 0.5) - min(count, uint(high * 32.0 + 0.5));
            count = min(count, 32 - min(first, 32u));
            if (count == 0) continue;
            uint bits = (count >= 32 ? 0xffffffffu : (1u << count) - 1u) << first;
            uint fresh = bits & ~covered;
            covered |= bits;
            if (fresh != 0) light_sum += weight * float(countbits(fresh)) / 32.0 * sent(q, o, held);
#ifdef DIRECTED
            float3 to = d / sqrt(dd + 1e-8);
            if (joined) to += began / sqrt(dot(began, began) + 1e-8);
            to /= sqrt(dot(to, to) + 1e-8);
            bent += weight * float(countbits(fresh)) / 32.0 * (n - 1.5 * to);
#endif
        }
        whole += weight;
        open += weight * (1.0 - float(countbits(covered)) / 32.0);
    }
    if (whole > 0.0) {
        found.light = light_sum / whole;
        found.open = open / whole;
#ifdef DIRECTED
        found.bent = bent / whole;
#endif
    }
    put_lit(WORK(0), p, found);
}

// ---- With the frames before.

[RootSignature(RS)]
WAVES
[numthreads(8, 8, 1)]
void ares_settle(uint3 id : SV_DispatchThreadID) {
    if (any(id.xy >= small)) return;
    int2 p = int2(id.xy);
    Lit now = lit_at(WORK(0), p);
    float3 c = of_point(p, memory.Load((FACES + at(p)) * 4) >> 30);
    if ((flags & HISTORY) == 0 || c.z >= SKY) {
        put_lit(KEPT(turn), p, now);
        return;
    }
    float3 b = before(c);
    float2 g = b.xy * float2(small) - 0.5;
    int2 g0 = int2(floor(g));
    float2 f = g - float2(g0);
    float3 was = 0.0;
    float open = 0.0, frames = 0.0, sum = 0.0;
#ifdef DIRECTED
    float3 bent = 0.0;
#endif
    if (within(b.xy)) {
        for (int k = 0; k < 4; k++) {
            int2 q = g0 + int2(k & 1, k >> 1);
            if (any(q < 0) || any(q >= int2(small))) continue;
            // The surface has to be the one that is there now.
            if (abs(far_at(1 - turn, q) - b.z) > 0.03 * b.z + 0.02) continue;
            Lit one = lit_at(KEPT(1 - turn), q);
            float w = (k & 1 ? f.x : 1.0 - f.x) * (k >> 1 ? f.y : 1.0 - f.y);
            was += w * one.light;
            open += w * one.open;
#ifdef DIRECTED
            bent += w * one.bent;
#endif
            frames += w * float(one.frames);
            sum += w;
        }
    }
    if (sum < 0.05) {
        put_lit(KEPT(turn), p, now);
        return;
    }
    was /= sum;
    open /= sum;
    frames /= sum;
    // What is around the point now says how far off the light of before may be: with a door opened, or a lamp put out, it follows at once.
    float4 mean = 0.0, square = 0.0;
#ifdef DIRECTED
    bent /= sum;
    // The camera may have turned: from the view of then to that of now.
    bent = bent.x * back_x.xyz + bent.y * back_y.xyz + bent.z * back_z.xyz;
    float3 bent_mean = 0.0, bent_square = 0.0;
    float brightest = 0.0;
#endif
    for (int y = -1; y <= 1; y++) for (int x = -1; x <= 1; x++) {
        Lit one = lit_at(WORK(0), p + int2(x, y));
        float4 v = float4(one.light, one.open);
        mean += v;
        square += v * v;
#ifdef DIRECTED
        bent_mean += one.bent;
        bent_square += one.bent * one.bent;
        if (x != 0 || y != 0) brightest = max(brightest, dot(one.light, LUMA));
#endif
    }
    mean /= 9.0;
    float4 room = 1.5 * sqrt(max(square / 9.0 - mean * mean, 0.0)) + 0.05 * mean + 0.01 * float4(LUMA.yyy * mean.y, 1.0);
    float4 kept = clamp(float4(was, open), mean - room, mean + room);
    now.frames = uint(min(frames + 1.0, float(most)) + 0.5);
    float share = 1.0 / float(max(now.frames, 1u));
#ifdef DIRECTED
    bent_mean /= 9.0;
    float3 bent_room = 1.5 * sqrt(max(bent_square / 9.0 - bent_mean * bent_mean, 0.0)) + 0.05;
    now.bent = lerp(clamp(bent, bent_mean - bent_room, bent_mean + bent_room), now.bent, share);
    // A glint: one line met a lamp, and none of the points beside this one did. It would stay for as many frames as are kept.
    now.light /= max(1.0, dot(now.light, LUMA) / (1.5 * brightest + 0.02 * dot(sound(cells[CELLS].rgb), LUMA) + 1e-6));
#endif
    now.light = lerp(kept.rgb, now.light, share);
    now.open = lerp(kept.a, now.open, share);
    put_lit(KEPT(turn), p, now);
}

// ---- With what lies beside it, on the same surface.

[RootSignature(RS)]
WAVES
[numthreads(8, 8, 1)]
void ares_smooth(uint3 id : SV_DispatchThreadID) {
    if (any(id.xy >= small)) return;
    int2 p = int2(id.xy);
    uint source = from == 0 ? KEPT(turn) : WORK(from & 1);
    uint target = WORK((from + 1) & 1);
    Lit middle = lit_at(source, p);
    uint faces = memory.Load((FACES + at(p)) * 4);
    float3 c = of_point(p, faces >> 30);
    if (c.z >= SKY) {
        put_lit(target, p, middle);
        return;
    }
    float3 n = face(faces);
    // Light with a history needs less of it, and stays sharper.
    float soft = middle.frames >= 6 ? 0.6 : 1.0;
    float4 all = float4(middle.light, middle.open);
    float sum = 1.0;
#ifdef DIRECTED
    float3 bent = middle.bent;
#endif
    for (int y = -1; y <= 1; y++) for (int x = -1; x <= 1; x++) {
        if (x == 0 && y == 0) continue;
        int2 q = p + int2(x, y) * int(spread);
        if (any(q < 0) || any(q >= int2(small))) continue;
        uint other = memory.Load((FACES + at(q)) * 4);
        float3 o = of_point(q, other >> 30);
        float off = abs(dot(o - c, n)) / (0.01 * c.z + 0.005);
        float w = (x == 0 || y == 0 ? 0.75 : 0.5) * soft * exp(-off * off) * pow(saturate(dot(face(other), n)), 8.0);
        Lit one = lit_at(source, q);
        all += w * float4(one.light, one.open);
#ifdef DIRECTED
        bent += w * one.bent;
#endif
        sum += w;
    }
    middle.light = all.rgb / sum;
    middle.open = all.a / sum;
#ifdef DIRECTED
    middle.bent = bent / sum;
#endif
    put_lit(target, p, middle);
}

// ---- For each pixel: the light around as `estimate.hlsl` has it for its place, what is near taken from it, and the light of that put in.

float at_depth(float z, float at) {
    float off = abs(z - at) / at;
    return 1.0 / ((0.02 + off) * (1.0 + 100.0 * off * off));
}

// The light around that comes to a surface facing along `n` (or, where a part of it is covered, from the mean open way), by the light's points: their sums and `sum`,
// the sum of their weights.
float3 from_around(float4 r, float4 gr, float4 b, float sum, float3 n) {
    float3 here = float3(r.w, gr.w, b.w) / sum;
    // (Those points have y up and z away, as here.)
    float3 around = here + 1.2 * float3(dot(r.xyz, n), dot(gr.xyz, n), dot(b.xyz, n)) / sum;
    around = clamp(around, 0.2 * here, 2.5 * here);
    // The picture's slow mean and what the lamps were held down by, both no more than this frame allows. It is measured with all of the lamps' light, which
    // stays whatever comes out here: measured by the light at the place, or without the lamps, a hall got ever less, as what it sent out went with it.
    float3 mean = cells[CELLS].rgb;
    float3 evenly = max(cells[WHOLE].rgb - mean, 0.0);
    float allowed = min(1.0, MEAN_MOST * cells[CELLS].a / max(dot(cells[WHOLE].rgb, LUMA), 1e-6));
    return lerp(around, mean * allowed, MEAN_SHARE) + evenly * allowed;
}

[RootSignature(RS)]
WAVES
[numthreads(8, 8, 1)]
void ares_raise(uint3 id : SV_DispatchThreadID) {
    if (any(id.xy >= full)) return;
    // The engine's light stays until there is any of ours.
    if (cells[CELLS].a == 0.0 || points[POINTS_READY].x == 0.0) return;
    int2 p = int2(id.xy);
    float3 c = of_pixel(p);
    float3 n = facing(p, c);

    // Between the four of the light's points around, those at its own depth first; which four is dithered a little.
    float2 g = (float2(p) + 0.5) / float2(full) * float2(PX, PY) - 0.5 + (noise(float2(p)) - 0.5) * 0.5;
    int2 g0 = int2(floor(g));
    float2 f = g - float2(g0);
    float4 r = 0.0, gr = 0.0, b = 0.0;
    float sum = 0.0;
    for (int k = 0; k < 4; k++) {
        int2 q = clamp(g0 + int2(k & 1, k >> 1), int2(0, 0), int2(PX, PY) - 1);
        uint one = q.y * PX + q.x;
        float4 zs = points[OTHER_Z + one];
        float even = (k & 1 ? f.x : 1.0 - f.x) * (k >> 1 ? f.y : 1.0 - f.y) + 1e-3;
        for (uint j = 0; j < 4; j++) {
            if (j > 0 && zs[j] <= 0.0) continue;
            uint from_here = j == 0 ? one * 3 : OTHERS + ((j - 1) * PX * PY + one) * 3;
            float w = even * at_depth(zs[j], c.z);
            r += w * points[from_here];
            gr += w * points[from_here + 1];
            b += w * points[from_here + 2];
            sum += w;
        }
    }
#ifndef DIRECTED
    float3 around = from_around(r, gr, b, sum, n);
#endif

    // What is near, from the points on this pixel's surface.
    float2 h = (float2(p) + 0.5) * 0.5 - 0.5;
    int2 h0 = wide != 0 ? int2(round(h)) - 1 : int2(floor(h));
    int across = wide != 0 ? 3 : 2;
    float4 near_by = 0.0;
    float total = 0.0;
    float4 any_of_them = float4(0.0, 0.0, 0.0, 1.0);
    float nearest = 1e9;
#ifdef DIRECTED
    float3 bent = 0.0, bent_of_them = 0.0, faces_there = n;
#endif
    for (int y = 0; y < across; y++) for (int x = 0; x < across; x++) {
        int2 q = h0 + int2(x, y);
        if (any(q < 0) || any(q >= int2(small))) continue;
        uint faces = memory.Load((FACES + at(q)) * 4);
        float3 o = of_point(q, faces >> 30);
        Lit one = lit_at(WORK(from & 1), q);
        float2 d = (float2(pixel(q, faces >> 30)) - float2(p)) * 0.5;
        float off = abs(dot(o - c, n)) / (0.008 * c.z + 0.004);
        float w = exp(-dot(d, d) - off * off) * pow(saturate(dot(face(faces), n)), 4.0);
        near_by += w * float4(one.light, one.open);
        total += w;
#ifdef DIRECTED
        bent += w * one.bent;
        if (abs(o.z - c.z) < nearest) { bent_of_them = one.bent; faces_there = face(faces); }
#endif
        // With no point on its surface, the one whose depth is nearest.
        if (abs(o.z - c.z) < nearest) { nearest = abs(o.z - c.z); any_of_them = float4(one.light, one.open); }
    }
    near_by = total > 1e-4 ? near_by / total : any_of_them;
#ifdef DIRECTED
    // A pixel at an edge that faces as none of the points around it do has no true direction of its own: it takes that of the point it is nearest to.
    bent = total > 1e-4 ? bent / total : bent_of_them;
    float3 way = (total > 1e-4 ? n : faces_there) + min(contact, 1.0) * bent / max(near_by.a, 0.1);
    way /= max(1.0, length(way) / 1.5);
    float3 around = from_around(r, gr, b, sum, way);
#endif
    float open = max(1.0 - contact * (1.0 - near_by.a), 0.0);
    float3 all = (sound(around) * open + bounce * near_by.rgb) * level;
    light[p] = pack(sound(all));
}

// ---- At the end of the frame: what surfaces send out, for the next one.

RWTexture2D<float3> radiance : register(u0);
[RootSignature(RS)]
WAVES
[numthreads(8, 8, 1)]
void ares_keep(uint3 id : SV_DispatchThreadID) {
    if (any(id.xy >= small)) return;
    uint2 size;
    radiance.GetDimensions(size.x, size.y);
    uint2 first = id.xy * size / small, end = min(max((id.xy + 1) * size / small, first + 1), first + 4);
    float3 sum = 0.0;
    float count = 0.0;
    for (uint y = first.y; y < end.y; y++) for (uint x = first.x; x < end.x; x++) {
        float3 c = sound(radiance[min(uint2(x, y), size - 1)]);
        // Glints count, but not for everything.
        sum += c / max(1.0, dot(c, LUMA) / 20.0);
        count += 1.0;
    }
    memory.Store((SENDS + at(int2(id.xy))) * 4, pack(sum / max(count, 1.0)));
}
