// =============================================================================
// EH3D-PHOENIX-CAD - crates/eh3d-phoenix-cad/src/glbscene.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
// SPDX-License-Identifier: GPL-3.0-or-later
//! The solids of a model as a binary glTF file (GLB) of the profile `phoenix-cad-glb/2`, and the
//! reading of such a file back into solids.
//!
//! Where the profile `phoenix-cad-glb/1` of [`crate::glb`] writes the boxes of the history as
//! one mesh of flat faces, this one writes a scene:
//!
//! * a root node `model` that turns the Z axis of the model (up in a CAD program) into the Y axis
//!   that glTF viewers take as up, and one child node for each solid (the box of the enclosure,
//!   every placed part, every turned and swept body), named like the solid;
//! * one material for each different material of the solids, with the colour that
//!   [`crate::interchange::material_colour`] gives it (the same one as in the OBJ and 3MF files),
//!   in the linear space glTF asks for and, as whole numbers in the `extras`, in the space of
//!   screens, so that reading the file back gives the colour exactly;
//! * curved surfaces: the vertices that triangles share keep one normal when the triangles meet at
//!   an angle below the crease of the settings (`mesh.glb_crease_deg`), so a turned or a swept body
//!   is drawn smooth, and the edges above it (the corners of the box) stay sharp;
//! * positions in `f32` metres, `u32` indices, no date, no host name and no version of the
//!   program: the same solids always give the same bytes.
//!
//! [`read_scene`] reads a file of the profile back into [`ReadBody`] values with the positions in
//! the coordinates of the model (the rotation of the root node is the viewer's business), so that
//! the caller compares their volume and box with the solids.
//! It never panics on bytes that are not a file of the profile.

use std::collections::BTreeMap;

use serde_json::Value;

use crate::interchange::material_colour;
use crate::mesh::{Mesh, P3};
use crate::CadError;

/// The name of the profile, as written in the `extras` of the file.
pub const SCENE_PROFILE: &str = "phoenix-cad-glb/2";

const MAGIC: u32 = 0x4654_6C67;
const JSON_CHUNK: u32 = 0x4E4F_534A;
const BIN_CHUNK: u32 = 0x004E_4942;
const NM_TO_M: f64 = 1.0e-9;
const M_TO_NM: f64 = 1.0e9;
/// The most solids, materials and triangles that are read from a file.
const READ_BODIES: usize = 100_000;
const READ_INDICES: usize = 600_000_000;

fn bad(why: impl Into<String>) -> CadError {
    CadError::Format(why.into())
}

/// One solid of the scene.
#[derive(Debug, Clone, Copy)]
pub struct SceneBody<'a> {
    /// The name of its node.
    pub name: &'a str,
    /// The name of its material; empty for the box.
    pub material: &'a str,
    /// Its closed surface, in nanometres.
    pub mesh: &'a Mesh,
}

/// A solid read back from a file.
#[derive(Debug, Clone, PartialEq)]
pub struct ReadBody {
    /// The name of its node.
    pub name: String,
    /// The name of its material.
    pub material: String,
    /// The colour of the material in the space of screens.
    pub srgb: [u8; 3],
    /// Its surface in the coordinates of the model, in nanometres.
    pub mesh: Mesh,
    /// The number of vertices the file holds for the solid (a corner that is sharp has one for
    /// each of its normals).
    pub vertices: usize,
}

/// A name that fits a node: letters, digits, `_`, `-`, `.` and spaces, at most 64 bytes.
fn node_name(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.' | ' ') {
                c
            } else {
                '_'
            }
        })
        .take(64)
        .collect();
    if cleaned.trim().is_empty() {
        "body".to_owned()
    } else {
        cleaned
    }
}

fn sub(a: P3, b: P3) -> P3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn cross(a: P3, b: P3) -> P3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn dot(a: P3, b: P3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn unit(v: P3) -> Option<P3> {
    let n = dot(v, v).sqrt();
    (n > 0.0 && n.is_finite()).then(|| [v[0] / n, v[1] / n, v[2] / n])
}

/// The vertices of a mesh, one for each corner of a triangle that has a normal of its own, and the
/// indices. The normal of a corner is the sum, weighted by area, of the normals of the triangles
/// at its vertex that make an angle below the crease with its own triangle.
struct Smooth {
    positions: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
    indices: Vec<u32>,
}

fn smooth(mesh: &Mesh, crease_deg: u32) -> Smooth {
    let weighted: Vec<P3> = mesh
        .triangles
        .iter()
        .map(|t| {
            let [a, b, c] = mesh.corners(t);
            cross(sub(b, a), sub(c, a))
        })
        .collect();
    let facing: Vec<Option<P3>> = weighted.iter().map(|w| unit(*w)).collect();
    let mut incident: Vec<Vec<u32>> = vec![Vec::new(); mesh.vertices.len()];
    for (i, t) in mesh.triangles.iter().enumerate() {
        for v in t {
            incident[*v as usize].push(i as u32);
        }
    }
    let limit = f64::from(crease_deg).to_radians().cos() - 1.0e-9;
    let mut out = Smooth {
        positions: Vec::new(),
        normals: Vec::new(),
        indices: Vec::with_capacity(mesh.triangles.len() * 3),
    };
    let mut made: BTreeMap<(u32, [i32; 3]), u32> = BTreeMap::new();
    for (i, t) in mesh.triangles.iter().enumerate() {
        for v in t {
            let own = facing[i].unwrap_or([0.0, 0.0, 1.0]);
            let mut sum = [0.0f64; 3];
            for &j in &incident[*v as usize] {
                let near = facing[j as usize].is_some_and(|f| dot(f, own) >= limit);
                if near || j as usize == i {
                    let w = weighted[j as usize];
                    sum = [sum[0] + w[0], sum[1] + w[1], sum[2] + w[2]];
                }
            }
            let n = unit(sum).unwrap_or(own);
            let key = (*v, n.map(|x| (x * 1.0e5).round() as i32));
            let index = *made.entry(key).or_insert_with(|| {
                let p = mesh.vertices[*v as usize];
                out.positions.push(p.map(|x| (x * NM_TO_M) as f32));
                out.normals.push(n.map(|x| x as f32));
                (out.positions.len() - 1) as u32
            });
            out.indices.push(index);
        }
    }
    out
}

/// The colour of a material in the linear space that glTF asks for, from the one of screens.
fn linear(c: u8) -> f64 {
    let s = f64::from(c) / 255.0;
    let l = if s <= 0.04045 {
        s / 12.92
    } else {
        ((s + 0.055) / 1.055).powf(2.4)
    };
    (l * 10_000.0).round() / 10_000.0
}

/// Writes the solids as a GLB file of the profile. `crease_deg` is the angle above which the
/// triangles that share a vertex keep a sharp edge (`mesh.glb_crease_deg`). An empty list, a solid
/// with no triangles and more triangles than `max_triangles` are refused (`PHOENIX-CAD-018` and
/// `PHOENIX-CAD-050`).
pub fn scene_to_glb(
    bodies: &[SceneBody],
    crease_deg: u32,
    max_triangles: u32,
) -> Result<Vec<u8>, CadError> {
    if bodies.is_empty() {
        return Err(bad("there is no solid to write"));
    }
    let triangles: u64 = bodies.iter().map(|b| b.mesh.triangles.len() as u64).sum();
    if triangles == 0 || bodies.iter().any(|b| b.mesh.triangles.is_empty()) {
        return Err(bad("a solid has no triangles"));
    }
    if triangles > u64::from(max_triangles) {
        return Err(CadError::ExportLimit(format!(
            "{triangles} triangles, more than the {max_triangles} allowed"
        )));
    }
    let mut materials: Vec<&str> = Vec::new();
    for b in bodies {
        if !materials.contains(&b.material) {
            materials.push(b.material);
        }
    }
    let mut bin: Vec<u8> = Vec::new();
    let mut views: Vec<String> = Vec::new();
    let mut accessors: Vec<String> = Vec::new();
    let mut meshes: Vec<String> = Vec::new();
    let mut nodes: Vec<String> = Vec::new();
    for (k, body) in bodies.iter().enumerate() {
        let s = smooth(body.mesh, crease_deg);
        let n = s.positions.len();
        let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
        for p in &s.positions {
            for axis in 0..3 {
                lo[axis] = lo[axis].min(p[axis]);
                hi[axis] = hi[axis].max(p[axis]);
            }
        }
        let first_view = views.len();
        let first_accessor = accessors.len();
        for (data, target) in [(&s.positions, 34962u32), (&s.normals, 34962)] {
            views.push(format!(
                "{{\"buffer\":0,\"byteOffset\":{},\"byteLength\":{},\"target\":{target}}}",
                bin.len(),
                data.len() * 12
            ));
            for v in data {
                for x in v {
                    bin.extend_from_slice(&x.to_le_bytes());
                }
            }
        }
        views.push(format!(
            "{{\"buffer\":0,\"byteOffset\":{},\"byteLength\":{},\"target\":34963}}",
            bin.len(),
            s.indices.len() * 4
        ));
        for i in &s.indices {
            bin.extend_from_slice(&i.to_le_bytes());
        }
        accessors.push(format!(
            "{{\"bufferView\":{first_view},\"componentType\":5126,\"count\":{n},\"type\":\"VEC3\",\"min\":[{},{},{}],\"max\":[{},{},{}]}}",
            lo[0], lo[1], lo[2], hi[0], hi[1], hi[2]
        ));
        accessors.push(format!(
            "{{\"bufferView\":{},\"componentType\":5126,\"count\":{n},\"type\":\"VEC3\"}}",
            first_view + 1
        ));
        accessors.push(format!(
            "{{\"bufferView\":{},\"componentType\":5125,\"count\":{},\"type\":\"SCALAR\"}}",
            first_view + 2,
            s.indices.len()
        ));
        let material = materials
            .iter()
            .position(|m| *m == body.material)
            .unwrap_or(0);
        meshes.push(format!(
            "{{\"primitives\":[{{\"attributes\":{{\"POSITION\":{first_accessor},\"NORMAL\":{}}},\"indices\":{},\"material\":{material},\"mode\":4}}]}}",
            first_accessor + 1,
            first_accessor + 2
        ));
        nodes.push(format!(
            "{{\"name\":\"{}\",\"mesh\":{k},\"extras\":{{\"material\":\"{}\"}}}}",
            node_name(body.name),
            if body.material.is_empty() {
                String::new()
            } else {
                node_name(body.material)
            }
        ));
    }
    let materials_json: Vec<String> = materials
        .iter()
        .map(|m| {
            let c = material_colour(m);
            format!(
                "{{\"name\":\"{}\",\"pbrMetallicRoughness\":{{\"baseColorFactor\":[{},{},{},1],\"metallicFactor\":0,\"roughnessFactor\":0.6}},\"extras\":{{\"srgb\":[{},{},{}]}}}}",
                if m.is_empty() { "default".to_owned() } else { node_name(m) },
                linear(c[0]),
                linear(c[1]),
                linear(c[2]),
                c[0],
                c[1],
                c[2]
            )
        })
        .collect();
    let children: Vec<String> = (1..=bodies.len()).map(|i| i.to_string()).collect();
    let mut all_nodes = vec![format!(
        "{{\"name\":\"model\",\"rotation\":[-0.70710678,0,0,0.70710678],\"children\":[{}]}}",
        children.join(",")
    )];
    all_nodes.extend(nodes);
    let json = format!(
        concat!(
            "{{\"asset\":{{\"version\":\"2.0\",\"generator\":\"{profile}\"}},",
            "\"scene\":0,\"scenes\":[{{\"nodes\":[0]}}],",
            "\"nodes\":[{nodes}],\"meshes\":[{meshes}],\"materials\":[{materials}],",
            "\"accessors\":[{accessors}],\"bufferViews\":[{views}],",
            "\"buffers\":[{{\"byteLength\":{bin_len}}}],",
            "\"extras\":{{\"profile\":\"{profile}\",\"unit\":\"m\",\"axes\":\"z up in the model, turned to y up in the node model\"}}}}"
        ),
        profile = SCENE_PROFILE,
        nodes = all_nodes.join(","),
        meshes = meshes.join(","),
        materials = materials_json.join(","),
        accessors = accessors.join(","),
        views = views.join(","),
        bin_len = bin.len(),
    );
    let mut json_bytes = json.into_bytes();
    while !json_bytes.len().is_multiple_of(4) {
        json_bytes.push(b' ');
    }
    while !bin.len().is_multiple_of(4) {
        bin.push(0);
    }
    let total = 12 + 8 + json_bytes.len() + 8 + bin.len();
    let mut out = Vec::with_capacity(total);
    out.extend_from_slice(&MAGIC.to_le_bytes());
    out.extend_from_slice(&2u32.to_le_bytes());
    out.extend_from_slice(&(total as u32).to_le_bytes());
    out.extend_from_slice(&(json_bytes.len() as u32).to_le_bytes());
    out.extend_from_slice(&JSON_CHUNK.to_le_bytes());
    out.extend_from_slice(&json_bytes);
    out.extend_from_slice(&(bin.len() as u32).to_le_bytes());
    out.extend_from_slice(&BIN_CHUNK.to_le_bytes());
    out.extend_from_slice(&bin);
    Ok(out)
}

fn word(bytes: &[u8], at: usize) -> Option<u32> {
    let b = bytes.get(at..at.checked_add(4)?)?;
    Some(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

/// The JSON and the binary chunk of a GLB file.
pub(crate) fn chunks(bytes: &[u8]) -> Result<(&str, &[u8]), CadError> {
    if word(bytes, 0) != Some(MAGIC) {
        return Err(bad("the file does not start with glTF"));
    }
    if word(bytes, 4) != Some(2) {
        return Err(bad("the version of glTF is not 2"));
    }
    if word(bytes, 8).map(|l| l as usize) != Some(bytes.len()) {
        return Err(bad(
            "the length of the header is not the length of the file",
        ));
    }
    let json_len = word(bytes, 12).ok_or_else(|| bad("no JSON chunk"))? as usize;
    if word(bytes, 16) != Some(JSON_CHUNK) || !json_len.is_multiple_of(4) {
        return Err(bad(
            "the first chunk is not a JSON chunk of a whole number of words",
        ));
    }
    let json_end = 20usize
        .checked_add(json_len)
        .filter(|e| *e <= bytes.len())
        .ok_or_else(|| bad("the JSON chunk is longer than the file"))?;
    let json =
        std::str::from_utf8(&bytes[20..json_end]).map_err(|_| bad("the JSON is not text"))?;
    let bin_len = word(bytes, json_end).ok_or_else(|| bad("no binary chunk"))? as usize;
    if word(bytes, json_end + 4) != Some(BIN_CHUNK) || !bin_len.is_multiple_of(4) {
        return Err(bad(
            "the second chunk is not a binary chunk of a whole number of words",
        ));
    }
    let bin_start = json_end + 8;
    if bin_start.checked_add(bin_len) != Some(bytes.len()) {
        return Err(bad("the binary chunk does not end the file"));
    }
    Ok((json, &bytes[bin_start..]))
}

fn field<'a>(v: &'a Value, key: &str) -> Result<&'a Value, CadError> {
    v.get(key)
        .ok_or_else(|| bad(format!("the file has no \"{key}\"")))
}

fn list<'a>(v: &'a Value, key: &str) -> Result<&'a Vec<Value>, CadError> {
    field(v, key)?
        .as_array()
        .ok_or_else(|| bad(format!("\"{key}\" is not a list")))
}

fn index(v: &Value, what: &str) -> Result<usize, CadError> {
    v.as_u64()
        .and_then(|n| usize::try_from(n).ok())
        .ok_or_else(|| bad(format!("{what} is not a whole number")))
}

/// The bytes of the accessor `at` of the file: its count, its component type and its bytes, with
/// every length checked against the binary chunk.
fn accessor<'a>(
    root: &Value,
    bin: &'a [u8],
    at: usize,
    component: u64,
    kind: &str,
    width: usize,
) -> Result<(usize, &'a [u8]), CadError> {
    let accessors = list(root, "accessors")?;
    let a = accessors
        .get(at)
        .ok_or_else(|| bad("an accessor does not exist"))?;
    if field(a, "componentType")?.as_u64() != Some(component)
        || field(a, "type")?.as_str() != Some(kind)
    {
        return Err(bad("an accessor is not of the type of the profile"));
    }
    let count = index(field(a, "count")?, "a count")?;
    let view = list(root, "bufferViews")?
        .get(index(field(a, "bufferView")?, "a buffer view")?)
        .ok_or_else(|| bad("a buffer view does not exist"))?;
    if index(field(view, "buffer")?, "a buffer")? != 0 {
        return Err(bad("the file has more than one buffer"));
    }
    let offset = index(field(view, "byteOffset")?, "an offset")?;
    let length = index(field(view, "byteLength")?, "a length")?;
    let need = count
        .checked_mul(width)
        .ok_or_else(|| bad("the counts are too large"))?;
    if need > length || !offset.is_multiple_of(4) {
        return Err(bad("a buffer view is shorter than its accessor needs"));
    }
    let end = offset
        .checked_add(need)
        .filter(|e| *e <= bin.len())
        .ok_or_else(|| bad("a buffer view reaches past the binary chunk"))?;
    Ok((count, &bin[offset..end]))
}

/// Reads a GLB file of the profile `phoenix-cad-glb/2` into its solids, in the order of the nodes,
/// with the positions in the coordinates of the model (nanometres). Whatever is wrong is a
/// `PHOENIX-CAD-018` that says what.
pub fn read_scene(bytes: &[u8]) -> Result<Vec<ReadBody>, CadError> {
    let (json, bin) = chunks(bytes)?;
    let root: Value = serde_json::from_str(json.trim_end_matches(' '))
        .map_err(|e| bad(format!("the JSON is not valid: {e}")))?;
    if root
        .get("extras")
        .and_then(|e| e.get("profile"))
        .and_then(Value::as_str)
        != Some(SCENE_PROFILE)
    {
        return Err(bad("the file is not of the profile phoenix-cad-glb/2"));
    }
    let nodes = list(&root, "nodes")?;
    let top = nodes.first().ok_or_else(|| bad("the file has no node"))?;
    let children = list(top, "children")?;
    if children.len() > READ_BODIES {
        return Err(bad("the file has too many solids"));
    }
    let meshes = list(&root, "meshes")?;
    let materials = list(&root, "materials")?;
    let mut indices_total = 0usize;
    let mut out = Vec::with_capacity(children.len());
    for child in children {
        let node = nodes
            .get(index(child, "a child")?)
            .ok_or_else(|| bad("a child node does not exist"))?;
        let name = field(node, "name")?
            .as_str()
            .ok_or_else(|| bad("a name is not text"))?
            .to_owned();
        let mesh = meshes
            .get(index(field(node, "mesh")?, "a mesh")?)
            .ok_or_else(|| bad("a mesh does not exist"))?;
        let primitive = list(mesh, "primitives")?
            .first()
            .ok_or_else(|| bad("a mesh has no primitive"))?;
        let attributes = field(primitive, "attributes")?;
        let position = index(field(attributes, "POSITION")?, "the positions")?;
        let (n, raw) = accessor(&root, bin, position, 5126, "VEC3", 12)?;
        let normal = index(field(attributes, "NORMAL")?, "the normals")?;
        let (n_normals, _) = accessor(&root, bin, normal, 5126, "VEC3", 12)?;
        if n != n_normals || n == 0 {
            return Err(bad("the counts of positions and normals differ"));
        }
        let (m, idx) = accessor(
            &root,
            bin,
            index(field(primitive, "indices")?, "the indices")?,
            5125,
            "SCALAR",
            4,
        )?;
        indices_total = indices_total.saturating_add(m);
        if m == 0 || !m.is_multiple_of(3) || indices_total > READ_INDICES {
            return Err(bad("the indices do not make triangles"));
        }
        let float = |i: usize| {
            f32::from_le_bytes([raw[i * 4], raw[i * 4 + 1], raw[i * 4 + 2], raw[i * 4 + 3]])
        };
        let mut vertices: Vec<P3> = Vec::with_capacity(n);
        for v in 0..n {
            let mut p = [0.0f64; 3];
            for (axis, slot) in p.iter_mut().enumerate() {
                let x = float(v * 3 + axis);
                if !x.is_finite() {
                    return Err(bad("a position is not a number"));
                }
                *slot = f64::from(x) * M_TO_NM;
            }
            vertices.push(p);
        }
        let mut triangles = Vec::with_capacity(m / 3);
        for t in 0..m / 3 {
            let mut tri = [0u32; 3];
            for (k, slot) in tri.iter_mut().enumerate() {
                let o = (t * 3 + k) * 4;
                let v = u32::from_le_bytes([idx[o], idx[o + 1], idx[o + 2], idx[o + 3]]);
                if v as usize >= n {
                    return Err(bad("an index points past the last vertex"));
                }
                *slot = v;
            }
            triangles.push(tri);
        }
        let material = materials
            .get(index(field(primitive, "material")?, "a material")?)
            .ok_or_else(|| bad("a material does not exist"))?;
        let srgb = field(field(material, "extras")?, "srgb")?
            .as_array()
            .filter(|c| c.len() == 3)
            .and_then(|c| {
                let mut rgb = [0u8; 3];
                for (slot, v) in rgb.iter_mut().zip(c) {
                    *slot = u8::try_from(v.as_u64()?).ok()?;
                }
                Some(rgb)
            })
            .ok_or_else(|| bad("the colour of a material is not three whole numbers"))?;
        let material_name = match field(node, "extras")?
            .get("material")
            .and_then(Value::as_str)
        {
            Some(m) => m.to_owned(),
            None => return Err(bad("a node has no material in its extras")),
        };
        out.push(ReadBody {
            name,
            material: material_name,
            srgb,
            mesh: Mesh {
                vertices,
                triangles,
            },
            vertices: n,
        });
    }
    Ok(out)
}

#[cfg(test)]
mod tests;
