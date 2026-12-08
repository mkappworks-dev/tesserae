// Forward, depth and shadow passes use the same Material id and face mapping.
import bevy_pbr::render::{
    mesh_bindings::mesh,
    mesh_functions,
    view_transformations::position_world_to_clip,
};
@if(!PREPASS_PIPELINE)
import bevy_pbr::render::mesh_view_bindings::globals;

// Every Chunk layer's words, as client::chunk_mesh documents them: a header,
// a table of (Material, light) words, then a record per quad, laid out as
// tesserae_core::mesh::Quad documents. Positions are in sixteenths of a Voxel
// and the entity's transform scales Voxels to metres.
@group(constants::MATERIAL_BIND_GROUP) @binding(106)
var<storage, read> quads: array<u32>;

// `render::sway`: one bit a Material slot, and the Wind and the lean.
@group(constants::MATERIAL_BIND_GROUP) @binding(113)
var<uniform> sway_slots: array<vec4<u32>, constants::CHUNK_SWAY_VECS>;

struct SwayView {
    wind: vec4<f32>,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(114)
var<uniform> sway_view: SwayView;

// The frame's time, which the depth and shadow passes bind where the main pass does not.
@if(PREPASS_PIPELINE)
@group(0) @binding(1) var<uniform> prepass_globals: bevy_render::globals::Globals;

// The mesh is its bucket's placeholder with four vertices a quad and nothing in
// them, drawn through its indices, two triangles a quad.
struct ChunkVertex {
    @builtin(instance_index) instance_index: u32,
    @builtin(vertex_index) vertex_index: u32,
}

// Mirrors bevy_pbr's VertexOutput, which the fragment stage rebuilds from this.
struct ChunkVertexOutput {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) world_position: vec4<f32>,
    @location(1) world_normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(6) @interpolate(flat) instance_index: u32,
    @location(10) @interpolate(flat) material: u32,
    @location(11) @interpolate(flat) light: u32,
    @location(12) @interpolate(flat) level: u32,
    @if(UNCLIPPED_DEPTH_ORTHO_EMULATION)
    @location(13) unclipped_depth: f32,
    // The quad's first Voxel, as `voxel_key` packs it.
    @location(14) @interpolate(flat) voxel: u32,
    // The share of the sky dome the quad faces, by `sky_view`.
    @location(15) @interpolate(flat) sky_view: f32,
    // Where the layer's water columns start in `quads`, or 0 for none.
    @location(16) @interpolate(flat) water: u32,
}

// The record's fields, as tesserae_core::mesh::layout lays them out.
const KIND_MASK: u32 = (1u << constants::CHUNK_KIND_BITS) - 1u;
const PLANE_MASK: u32 = (1u << constants::CHUNK_PLANE_BITS) - 1u;
const CORNER_MASK: u32 = (1u << constants::CHUNK_CORNER_BITS) - 1u;
const CELL_MASK: u32 = (1u << constants::CHUNK_CELL_BITS) - 1u;
const AXIS_MASK: u32 = (1u << constants::CHUNK_AXIS_BITS) - 1u;
const OFFSET_MASK: u32 = (1u << constants::CHUNK_OFFSET_BITS) - 1u;
const SPAN_MASK: u32 = (1u << constants::CHUNK_SPAN_BITS) - 1u;
const MATERIAL_MASK: u32 = (1u << constants::CHUNK_LIGHT_SHIFT) - 1u;
const SUB: u32 = constants::CHUNK_SUBDIV;
const UNIT: f32 = 1.0 / f32(constants::CHUNK_SUBDIV);

// One vertex in the layer's own space. chunk_mesh::expand is this, step for
// step, and a test holds it equal to the mesher's corners.
struct Expanded {
    position: vec3<f32>,
    normal: vec3<f32>,
    uv: vec2<f32>,
    // The Voxel behind the quad's first Voxel, in the layer's cells.
    voxel: vec3<i32>,
    material: u32,
    light: u32,
    level: u32,
    cross: bool,
    // A cross's corner at the top of its cell.
    top: bool,
}

fn span(hi: u32, k: u32) -> u32 {
    return (hi >> (k * constants::CHUNK_SPAN_BITS)) & SPAN_MASK;
}

fn expand(at: u32, vertex: u32) -> Expanded {
    let table = at + constants::CHUNK_HEADER_WORDS;
    let stride = quads[at + constants::CHUNK_HEADER_STRIDE];
    let corner = vertex % constants::CHUNK_VERTICES_PER_QUAD;
    let record = table + quads[at + constants::CHUNK_HEADER_TABLE_LEN] + (vertex / constants::CHUNK_VERTICES_PER_QUAD) * stride;
    let lo = quads[record];
    let hi = quads[record + 1u];
    var paint: u32;
    if stride == constants::CHUNK_WIDE_STRIDE {
        paint = quads[record + 2u];
    } else {
        paint = quads[table + (hi >> constants::CHUNK_PAINT_SHIFT)];
    }

    var out: Expanded;
    out.position = vec3<f32>(0.0);
    out.normal = vec3<f32>(0.0);
    out.cross = false;
    out.top = false;
    let kind = lo & KIND_MASK;
    if kind < constants::CHUNK_FACES {
        let positive = (kind & 1u) == 1u;
        let d = kind / 2u;
        let u = (d + 1u) % 3u;
        let v = (d + 2u) % 3u;
        let plane = i32((lo >> constants::CHUNK_PLANE_SHIFT) & PLANE_MASK) - constants::CHUNK_PLANE_BIAS;
        let u0 = (lo >> constants::CHUNK_U0_SHIFT) & CORNER_MASK;
        let v0 = (lo >> constants::CHUNK_V0_SHIFT) & CORNER_MASK;
        let u1 = u0 + (hi & CORNER_MASK) + 1u;
        let v1 = v0 + ((hi >> constants::CHUNK_DV_SHIFT) & CORNER_MASK) + 1u;
        // Wound counter-clockwise seen from the face's side.
        let middle = corner == 1u || corner == 2u;
        let high_u = select(corner >= 2u, middle, positive);
        let high_v = select(middle, corner >= 2u, positive);
        let cu = select(u0, u1, high_u);
        let cv = select(v0, v1, high_v);
        out.position[d] = f32(plane) * UNIT;
        out.position[u] = f32(cu) * UNIT;
        out.position[v] = f32(cv) * UNIT;
        out.normal[d] = select(-1.0, 1.0, positive);
        // From the Voxel the quad starts in, so a tiling sampler repeats per Voxel.
        out.uv = vec2<f32>(f32(cu - u0 / SUB * SUB), f32(cv - v0 / SUB * SUB)) * UNIT;
        out.voxel[d] = i32(floor(f32(plane) * UNIT - out.normal[d] * 0.5));
        out.voxel[u] = i32(u0 / SUB);
        out.voxel[v] = i32(v0 / SUB);
    } else {
        let c = lo >> constants::CHUNK_CELL_SHIFT;
        let bits: u32 = constants::CHUNK_CELL_BITS;
        let cell = vec3<u32>(c & CELL_MASK, (c >> bits) & CELL_MASK, (c >> (2u * bits)) & CELL_MASK);
        out.voxel = vec3<i32>(cell);
        let reversed = ((lo >> constants::CHUNK_REVERSED_SHIFT) & 1u) == 1u;
        let i = select(corner, 3u - corner, reversed);
        let high_u = i == 1u || i == 2u;
        let high_v = i >= 2u;
        out.uv = vec2<f32>(f32(high_u), f32(high_v));
        let side = select(1.0, -1.0, reversed);
        if kind == constants::CHUNK_KIND_CROSS {
            let rising = ((lo >> constants::CHUNK_DIAGONAL_SHIFT) & 1u) == 0u;
            let x = select(!high_u, high_u, rising);
            out.position = vec3<f32>(cell + vec3<u32>(u32(x), u32(high_v), u32(high_u)));
            out.normal.z = side;
            out.cross = true;
            out.top = high_v;
        } else {
            let d = (lo >> constants::CHUNK_AXIS_SHIFT) & AXIS_MASK;
            let u = (d + 1u) % 3u;
            let v = (d + 2u) % 3u;
            let offset = (lo >> constants::CHUNK_OFFSET_SHIFT) & OFFSET_MASK;
            let cu = select(span(hi, 0u), span(hi, 1u) + 1u, high_u);
            let cv = select(span(hi, 2u), span(hi, 3u) + 1u, high_v);
            out.position[d] = f32(cell[d] * SUB + offset) * UNIT;
            out.position[u] = f32(cell[u] * SUB + cu) * UNIT;
            out.position[v] = f32(cell[v] * SUB + cv) * UNIT;
            out.normal[d] = side;
        }
    }
    out.material = paint & MATERIAL_MASK;
    out.light = paint >> constants::CHUNK_LIGHT_SHIFT;
    out.level = quads[at + constants::CHUNK_HEADER_LEVEL];
    return out;
}

fn time_s() -> f32 {
@if(PREPASS_PIPELINE) {
    return prepass_globals.time;
} @else {
    return globals.time;
}
}

fn sways(material: u32) -> bool {
    let word = sway_slots[material / 128u][(material / 32u) % 4u];
    return ((word >> (material % 32u)) & 1u) == 1u;
}

// How far a swaying top moves, in metres in the World: along the Wind, its strength, and the sky
// light the plant stands in, so one under a roof is still. Each rate is whole cycles an hour, so
// the sway runs on unbroken where `globals.time` wraps; the phase comes from the cell's position
// in metres, so neighbours do not move as one.
fn sway_offset(cell_m: vec3<f32>, light: u32) -> vec2<f32> {
    let level = f32((light >> 4u) & constants::CHUNK_MAX_LIGHT) / f32(constants::CHUNK_MAX_LIGHT);
    let lean = sway_view.wind.w * sway_view.wind.z * smoothstep(0.4, 1.0, level);
    if lean <= 0.0 {
        return vec2<f32>(0.0);
    }
    let t = time_s();
    let phase = dot(cell_m.xz, vec2<f32>(0.731, 1.137));
    let r0 = bitcast<f32>(constants::CHUNK_SWAY_RATE_0);
    let r1 = bitcast<f32>(constants::CHUNK_SWAY_RATE_1);
    let r2 = bitcast<f32>(constants::CHUNK_SWAY_RATE_2);
    let gust = 0.75 + 0.25 * sin(r2 * t + 0.3 * phase);
    let along = (0.6 + 0.3 * sin(r0 * t + phase) + 0.1 * sin(r1 * t + 1.7 * phase)) * gust;
    let across = 0.15 * sin(r1 * t + 2.3 * phase);
    let toward = normalize(sway_view.wind.xy + vec2<f32>(1e-6, 0.0));
    return (toward * along + vec2<f32>(-toward.y, toward.x) * across) * lean;
}

// The LOD level of the layer this vertex belongs to.
fn vertex_level(in: ChunkVertex) -> u32 {
    return quads[mesh_functions::get_tag(in.instance_index) + constants::CHUNK_HEADER_LEVEL];
}

// Ten bits of a cell coordinate: the turns repeat every 1024 cells, out of sight.
const KEY_CELL_BITS: u32 = 10u;
const KEY_CELL_MASK: u32 = (1u << KEY_CELL_BITS) - 1u;
const KEY_V_SHIFT: u32 = KEY_CELL_BITS;
const KEY_DEPTH_SHIFT: u32 = 2u * KEY_CELL_BITS;
const KEY_AXIS_SHIFT: u32 = 3u * KEY_CELL_BITS;
// The cell along the normal and the normal's axis, which a step across the face keeps.
const KEY_PLANE_MASK: u32 = ~((1u << KEY_DEPTH_SHIFT) - 1u);

// A Voxel in world cells as one word: its cells along the face's u and v axes,
// then along the normal, then the normal's axis. A merged quad keys its first
// Voxel; `voxel_at` steps from there by the face's UV, which counts whole
// Voxels, so no fragment needs its world position to find its Voxel.
fn voxel_key(cell: vec3<i32>, normal: vec3<f32>) -> u32 {
    let d = select(select(2u, 1u, abs(normal.y) > 0.5), 0u, abs(normal.x) > 0.5);
    let c = bitcast<vec3<u32>>(cell) & vec3<u32>(KEY_CELL_MASK);
    return c[(d + 1u) % 3u] | (c[(d + 2u) % 3u] << KEY_V_SHIFT) | (c[d] << KEY_DEPTH_SHIFT) | (d << KEY_AXIS_SHIFT);
}

fn voxel_at(key: u32, uv: vec2<f32>) -> u32 {
    let step = vec2<u32>(floor(uv));
    let u = (key + step.x) & KEY_CELL_MASK;
    let v = ((key >> KEY_V_SHIFT) + step.y) & KEY_CELL_MASK;
    return u | (v << KEY_V_SHIFT) | (key & KEY_PLANE_MASK);
}

// `render::chunk_material::SKY_VIEW`: a top face sees the whole sky, a wall about half of it and
// the ground, an underside little. A cross is exempt: its normal is one of its two planes', not the
// plant's, and a grass tuft or a flower read as lit whichever way it stands.
fn sky_view(normal: vec3<f32>, cross: bool) -> f32 {
    if cross {
        return 1.0;
    }
    let side = bitcast<f32>(constants::CHUNK_SKY_VIEW_SIDE);
    let bottom = bitcast<f32>(constants::CHUNK_SKY_VIEW_BOTTOM);
    return select(mix(side, bottom, -normal.y), mix(side, 1.0, normal.y), normal.y >= 0.0);
}

// No area and nothing rasterizes: every corner at one point outside the clip volume.
const NO_AREA: vec4<f32> = vec4<f32>(2.0, 2.0, 0.5, 1.0);

fn transform_vertex(in: ChunkVertex) -> ChunkVertexOutput {
    // The tag is where the layer's words start; the vertex, less the mesh's
    // own first vertex, is the index the placeholder drew it by.
    let at = mesh_functions::get_tag(in.instance_index);
    let vertex = in.vertex_index - mesh[in.instance_index].first_vertex_index;
    var out: ChunkVertexOutput;
    if vertex / constants::CHUNK_VERTICES_PER_QUAD >= quads[at + constants::CHUNK_HEADER_QUADS] {
        // The bucket's padding.
        out.clip_position = NO_AREA;
        return out;
    }
    let quad = expand(at, vertex);

    let world_from_local = mesh_functions::get_world_from_local(in.instance_index);

    out.world_position = mesh_functions::mesh_position_local_to_world(
        world_from_local,
        vec4<f32>(quad.position, 1.0),
    );
    if quad.top && sways(quad.material) {
        let cell_m = mesh_functions::mesh_position_local_to_world(
            world_from_local,
            vec4<f32>(vec3<f32>(quad.voxel) + 0.5, 1.0),
        ).xyz;
        let moved = sway_offset(cell_m, quad.light);
        out.world_position.x += moved.x;
        out.world_position.z += moved.y;
    }
    out.clip_position = position_world_to_clip(out.world_position.xyz);
    out.world_normal = mesh_functions::mesh_normal_local_to_world(
        quad.normal,
        in.instance_index,
    );
    out.uv = quad.uv;
@if(UNCLIPPED_DEPTH_ORTHO_EMULATION) {
    out.unclipped_depth = out.clip_position.z;
    out.clip_position.z = min(out.clip_position.z, 1.0);
}
    out.instance_index = in.instance_index;
    // The mesh's scale is its level's Voxel in metres, and a Chunk starts on a whole cell.
    let origin = vec3<i32>(round(world_from_local[3].xyz / length(world_from_local[0].xyz)));
    out.voxel = voxel_key(quad.voxel + origin, quad.normal);
    out.material = quad.material;
    out.light = quad.light;
    out.level = quad.level;
    out.sky_view = sky_view(quad.normal, quad.cross);
    let water = quads[at + constants::CHUNK_HEADER_WATER];
    out.water = select(0u, at + water, water != 0u);
    return out;
}
