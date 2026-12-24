// =============================================================================
// EH3D-PHOENIX-CAD - crates/eh3d-phoenix-cad/src/glbread.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
// SPDX-License-Identifier: GPL-3.0-or-later
//! The triangles of a binary glTF 2.0 file (GLB) as solids, for `mesh-info`, `mesh-convert` and
//! the other commands that read a file of triangles.
//!
//! Each node of the scene that has a mesh gives a solid, with the transforms of the node and of its
//! parents (a matrix, or translation, rotation and scale). The lengths are metres and `y` points
//! up in glTF; the solid comes back in the coordinates of a model, with `z` up
//! (`(x, y, z)` of the file is `(x, -z, y)`), which turns a file that this program wrote back into
//! its own coordinates. Corners at the same place are one vertex again.
//!
//! What is read: the buffer inside the file, positions of single precision numbers, indices of one,
//! two or four bytes or none, and lists of triangles. Strips, fans, points and lines are left out
//! and told; a sparse accessor, a buffer of another file and an extension that the file requires
//! are refused. Materials, textures, animations and cameras are not looked at.

use serde_json::Value;

use crate::glbscene::chunks;
use crate::interchange::{merge_by, Body};
use crate::stlread::ReadWarning;

/// The deepest a node may lie under the nodes of the scene.
const MAX_DEPTH: usize = 64;

/// A transform: the columns of the linear part and the translation.
#[derive(Debug, Clone, Copy)]
struct Place {
    m: [[f64; 3]; 3],
    t: [f64; 3],
}

impl Place {
    const ID: Place = Place {
        m: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
        t: [0.0; 3],
    };

    fn apply(&self, p: [f64; 3]) -> [f64; 3] {
        std::array::from_fn(|r| {
            self.m[0][r] * p[0] + self.m[1][r] * p[1] + self.m[2][r] * p[2] + self.t[r]
        })
    }

    /// First `inner`, then `self`.
    fn then(&self, inner: &Place) -> Place {
        let turn = |v: [f64; 3]| -> [f64; 3] {
            std::array::from_fn(|r| self.m[0][r] * v[0] + self.m[1][r] * v[1] + self.m[2][r] * v[2])
        };
        Place {
            m: std::array::from_fn(|c| turn(inner.m[c])),
            t: self.apply(inner.t),
        }
    }

    fn reverses(&self) -> bool {
        let [a, b, c] = self.m;
        a[0] * (b[1] * c[2] - b[2] * c[1]) - b[0] * (a[1] * c[2] - a[2] * c[1])
            + c[0] * (a[1] * b[2] - a[2] * b[1])
            < 0.0
    }
}

fn numbers<const N: usize>(node: &Value, key: &str, default: [f64; N]) -> Result<[f64; N], String> {
    let Some(value) = node.get(key) else {
        return Ok(default);
    };
    let list = value
        .as_array()
        .filter(|a| a.len() == N)
        .ok_or_else(|| format!("\"{key}\" of a node does not have {N} numbers"))?;
    let mut out = default;
    for (slot, v) in out.iter_mut().zip(list) {
        *slot = v
            .as_f64()
            .filter(|x| x.is_finite())
            .ok_or_else(|| format!("\"{key}\" of a node has a value that is not a number"))?;
    }
    Ok(out)
}

/// The transform of a node.
fn placement(node: &Value) -> Result<Place, String> {
    if node.get("matrix").is_some() {
        let v: [f64; 16] = numbers(node, "matrix", [0.0; 16])?;
        return Ok(Place {
            m: std::array::from_fn(|c| std::array::from_fn(|r| v[c * 4 + r])),
            t: [v[12], v[13], v[14]],
        });
    }
    let t = numbers(node, "translation", [0.0; 3])?;
    let [x, y, z, w] = numbers(node, "rotation", [0.0, 0.0, 0.0, 1.0])?;
    let s = numbers(node, "scale", [1.0; 3])?;
    let n = (x * x + y * y + z * z + w * w).sqrt();
    if n <= 0.0 {
        return Err("a rotation of a node is zero".to_owned());
    }
    let (x, y, z, w) = (x / n, y / n, z / n, w / n);
    let columns = [
        [
            1.0 - 2.0 * (y * y + z * z),
            2.0 * (x * y + z * w),
            2.0 * (x * z - y * w),
        ],
        [
            2.0 * (x * y - z * w),
            1.0 - 2.0 * (x * x + z * z),
            2.0 * (y * z + x * w),
        ],
        [
            2.0 * (x * z + y * w),
            2.0 * (y * z - x * w),
            1.0 - 2.0 * (x * x + y * y),
        ],
    ];
    Ok(Place {
        m: std::array::from_fn(|c| columns[c].map(|v| v * s[c])),
        t,
    })
}

struct File<'a> {
    root: Value,
    bin: &'a [u8],
}

/// The elements of an accessor: how many, the bytes from the first and the step between them.
struct Elements<'a> {
    count: usize,
    component: u64,
    data: &'a [u8],
    stride: usize,
}

impl<'a> File<'a> {
    fn item(&self, list: &str, at: &Value) -> Result<&Value, String> {
        at.as_u64()
            .and_then(|i| usize::try_from(i).ok())
            .and_then(|i| self.root.get(list)?.get(i))
            .ok_or_else(|| format!("an item of \"{list}\" does not exist"))
    }

    fn elements(&self, at: &Value, kind: &str, width: usize) -> Result<Elements<'a>, String> {
        let a = self.item("accessors", at)?;
        if a.get("sparse").is_some() {
            return Err("sparse accessors are not read".to_owned());
        }
        let component = a.get("componentType").and_then(Value::as_u64).unwrap_or(0);
        let size = match component {
            5121 => 1,
            5123 => 2,
            5125 | 5126 => 4,
            _ => return Err("an accessor has a component type that is not read".to_owned()),
        };
        if a.get("type").and_then(Value::as_str) != Some(kind) {
            return Err(format!("an accessor is not of the type {kind}"));
        }
        let whole = |v: Option<&Value>, default: u64| {
            v.map_or(Some(default), Value::as_u64)
                .and_then(|n| usize::try_from(n).ok())
                .ok_or_else(|| "a number of the buffers is not a whole number".to_owned())
        };
        let count = whole(a.get("count"), 0)?;
        let view = self.item(
            "bufferViews",
            a.get("bufferView")
                .ok_or("an accessor has no buffer view")?,
        )?;
        if view.get("buffer").and_then(Value::as_u64) != Some(0)
            || self
                .root
                .get("buffers")
                .and_then(|b| b.get(0))
                .is_some_and(|b| b.get("uri").is_some())
        {
            return Err("a buffer of another file is not read".to_owned());
        }
        let one = size * width;
        let stride = whole(view.get("byteStride"), one as u64)?;
        let offset = whole(view.get("byteOffset"), 0)?;
        let length = whole(view.get("byteLength"), 0)?;
        let inner = whole(a.get("byteOffset"), 0)?;
        let need = match count.checked_sub(1) {
            None => Some(0),
            Some(steps) => steps
                .checked_mul(stride)
                .and_then(|n| n.checked_add(one))
                .and_then(|n| n.checked_add(inner)),
        };
        if stride < one || need.is_none_or(|n| n > length) {
            return Err("a buffer view is shorter than its accessor needs".to_owned());
        }
        let data = offset
            .checked_add(length)
            .and_then(|end| self.bin.get(offset..end))
            .and_then(|d| d.get(inner.min(d.len())..))
            .ok_or("a buffer view reaches past the binary chunk")?;
        Ok(Elements {
            count,
            component,
            data,
            stride,
        })
    }
}

/// The solids of a GLB file, in the order the nodes are met, with what was left out.
pub fn read(bytes: &[u8], max_triangles: usize) -> Result<(Vec<Body>, Vec<ReadWarning>), String> {
    let (json, bin) = chunks(bytes).map_err(|e| e.to_string())?;
    let root: Value = serde_json::from_str(json.trim_end_matches(' '))
        .map_err(|e| format!("the JSON is not valid: {e}"))?;
    if root
        .get("extensionsRequired")
        .and_then(Value::as_array)
        .is_some_and(|a| !a.is_empty())
    {
        return Err("the file requires an extension of glTF that is not read".to_owned());
    }
    let file = File { root, bin };
    let empty = Vec::new();
    let nodes = file
        .root
        .get("nodes")
        .and_then(Value::as_array)
        .unwrap_or(&empty);
    let scene = file.root.get("scene").and_then(Value::as_u64).unwrap_or(0);
    let top = file
        .root
        .get("scenes")
        .and_then(|s| s.get(usize::try_from(scene).ok()?))
        .and_then(|s| s.get("nodes"))
        .and_then(Value::as_array)
        .ok_or("the file has no scene with nodes")?;
    let mut pending: Vec<(&Value, Place, usize)> =
        top.iter().rev().map(|n| (n, Place::ID, 0)).collect();
    let mut visited = 0usize;
    let mut total = 0usize;
    let mut bodies = Vec::new();
    let mut ignored = false;
    while let Some((at, outer, depth)) = pending.pop() {
        visited += 1;
        if depth > MAX_DEPTH || visited > nodes.len() {
            return Err("the nodes of the file do not make a tree".to_owned());
        }
        let node = file.item("nodes", at)?;
        let place = outer.then(&placement(node)?);
        if let Some(children) = node.get("children").and_then(Value::as_array) {
            pending.extend(children.iter().rev().map(|c| (c, place, depth + 1)));
        }
        let Some(mesh_at) = node.get("mesh") else {
            continue;
        };
        let mesh = file.item("meshes", mesh_at)?;
        let primitives = mesh
            .get("primitives")
            .and_then(Value::as_array)
            .ok_or("a mesh has no primitives")?;
        let mut triangles: Vec<[f64; 9]> = Vec::new();
        for primitive in primitives {
            if primitive.get("mode").is_some_and(|m| m.as_u64() != Some(4)) {
                ignored = true;
                continue;
            }
            let position = primitive
                .get("attributes")
                .and_then(|a| a.get("POSITION"))
                .ok_or("a primitive has no positions")?;
            let points = file.elements(position, "VEC3", 3)?;
            if points.component != 5126 {
                return Err("positions that are not single precision are not read".to_owned());
            }
            let indices = match primitive.get("indices") {
                Some(at) => Some(file.elements(at, "SCALAR", 1)?),
                None => None,
            };
            let corners = indices.as_ref().map_or(points.count, |i| i.count);
            if !corners.is_multiple_of(3) {
                return Err("the indices do not make triangles".to_owned());
            }
            total = total.saturating_add(corners / 3);
            if total > max_triangles {
                return Err(format!(
                    "the file has more than the {max_triangles} triangles allowed"
                ));
            }
            let point = |i: usize| -> Result<[f64; 3], String> {
                if i >= points.count {
                    return Err("an index points past the last vertex".to_owned());
                }
                let at = i * points.stride;
                let mut p = [0.0f64; 3];
                for (axis, slot) in p.iter_mut().enumerate() {
                    let o = at + axis * 4;
                    let b = &points.data[o..o + 4];
                    *slot = f64::from(f32::from_le_bytes([b[0], b[1], b[2], b[3]]));
                }
                let [x, y, z] = place.apply(p);
                // metres with y up to nanometres with z up
                let out = [x, -z, y].map(|v| (v * 1.0e9).round());
                if out
                    .iter()
                    .any(|v| v.is_nan() || v.abs() >= (1u64 << 52) as f64)
                {
                    return Err("a position is not a number or is out of range".to_owned());
                }
                Ok(out)
            };
            let index = |k: usize| -> usize {
                let Some(i) = &indices else {
                    return k;
                };
                let at = k * i.stride;
                match i.component {
                    5121 => usize::from(i.data[at]),
                    5123 => usize::from(u16::from_le_bytes([i.data[at], i.data[at + 1]])),
                    _ => u32::from_le_bytes([
                        i.data[at],
                        i.data[at + 1],
                        i.data[at + 2],
                        i.data[at + 3],
                    ]) as usize,
                }
            };
            if indices.as_ref().is_some_and(|i| i.component == 5126) {
                return Err("indices that are not whole numbers".to_owned());
            }
            for t in 0..corners / 3 {
                let mut p = [
                    point(index(3 * t))?,
                    point(index(3 * t + 1))?,
                    point(index(3 * t + 2))?,
                ];
                if place.reverses() {
                    p.swap(1, 2);
                }
                let mut nine = [0.0; 9];
                for (slot, v) in nine.iter_mut().zip(p.iter().flatten()) {
                    *slot = *v;
                }
                triangles.push(nine);
            }
        }
        if triangles.is_empty() {
            continue;
        }
        let name = node
            .get("name")
            .or_else(|| mesh.get("name"))
            .and_then(Value::as_str)
            .filter(|n| !n.trim().is_empty())
            .unwrap_or("solid");
        let name: String = name.chars().filter(|c| !c.is_control()).take(64).collect();
        bodies.push(Body::new(name, merge_by(&triangles)));
    }
    if bodies.is_empty() {
        return Err("the file has no triangles".to_owned());
    }
    let warnings = if ignored {
        vec![ReadWarning::Ignored(
            "strips, fans, lines, points".to_owned(),
        )]
    } else {
        Vec::new()
    };
    Ok((bodies, warnings))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::glbscene::{scene_to_glb, SceneBody};
    use crate::mesh::Mesh;

    /// A tetrahedron with legs of 10, 20 and 30 mm.
    fn solid() -> Mesh {
        let mm = 1.0e6;
        Mesh {
            vertices: vec![
                [0.0, 0.0, 0.0],
                [10.0 * mm, 0.0, 0.0],
                [0.0, 20.0 * mm, 0.0],
                [0.0, 0.0, 30.0 * mm],
            ],
            triangles: vec![[0, 2, 1], [0, 1, 3], [0, 3, 2], [1, 2, 3]],
        }
    }

    fn box_of(mesh: &Mesh) -> ([f64; 3], [f64; 3]) {
        let mut low = [f64::MAX; 3];
        let mut high = [f64::MIN; 3];
        for v in &mesh.vertices {
            for k in 0..3 {
                low[k] = low[k].min(v[k]);
                high[k] = high[k].max(v[k]);
            }
        }
        (low, high)
    }

    fn close(a: &Mesh, b: &Mesh) {
        assert_eq!(a.vertices.len(), b.vertices.len());
        assert_eq!(a.triangles.len(), b.triangles.len());
        let ((al, ah), (bl, bh)) = (box_of(a), box_of(b));
        for k in 0..3 {
            assert!((al[k] - bl[k]).abs() < 10.0 && (ah[k] - bh[k]).abs() < 10.0);
        }
        assert!((a.volume_nm3() / b.volume_nm3() - 1.0).abs() < 1e-6);
    }

    fn written() -> Vec<u8> {
        let mesh = solid();
        let body = SceneBody {
            name: "wedge",
            material: "",
            mesh: &mesh,
        };
        scene_to_glb(&[body], 40, 100).unwrap()
    }

    #[test]
    fn a_scene_of_this_program_comes_back_in_its_own_coordinates() {
        let (bodies, warnings) = read(&written(), 100).unwrap();
        assert!(warnings.is_empty());
        assert_eq!(bodies.len(), 1);
        assert_eq!(bodies[0].name, "wedge");
        close(&bodies[0].mesh, &solid());
        // and again, so a second turn of the format changes nothing
        let body = SceneBody {
            name: "wedge",
            material: "",
            mesh: &bodies[0].mesh,
        };
        let again = scene_to_glb(&[body], 40, 100).unwrap();
        close(&read(&again, 100).unwrap().0[0].mesh, &solid());
    }

    /// A file with one triangle strip of indices of two bytes under a node that mirrors and moves.
    fn other(mode: u32, scale: &str) -> Vec<u8> {
        let mut bin: Vec<u8> = Vec::new();
        for p in [[0.0f32, 0.0, 0.0], [0.001, 0.0, 0.0], [0.0, 0.001, 0.0]] {
            for v in p {
                bin.extend_from_slice(&v.to_le_bytes());
            }
            bin.extend_from_slice(&[0; 4]);
        }
        for i in [0u16, 1, 2] {
            bin.extend_from_slice(&i.to_le_bytes());
        }
        bin.extend_from_slice(&[0; 2]);
        let mut json = format!(
            r#"{{"asset":{{"version":"2.0"}},"scenes":[{{"nodes":[0]}}],
"nodes":[{{"translation":[0.002,0,0],"children":[1]}},{{"mesh":0,"scale":[{scale},1,1]}}],
"meshes":[{{"name":"tri","primitives":[{{"attributes":{{"POSITION":0}},"indices":1,"mode":{mode}}}]}}],
"accessors":[{{"bufferView":0,"componentType":5126,"count":3,"type":"VEC3"}},
{{"bufferView":1,"componentType":5123,"count":3,"type":"SCALAR"}}],
"bufferViews":[{{"buffer":0,"byteLength":48,"byteStride":16}},
{{"buffer":0,"byteOffset":48,"byteLength":6}}],
"buffers":[{{"byteLength":56}}]}}"#
        )
        .into_bytes();
        while !json.len().is_multiple_of(4) {
            json.push(b' ');
        }
        let total = 12 + 8 + json.len() + 8 + bin.len();
        let mut out = Vec::new();
        for word in [
            0x4654_6C67u32,
            2,
            total as u32,
            json.len() as u32,
            0x4E4F_534A,
        ] {
            out.extend_from_slice(&word.to_le_bytes());
        }
        out.extend_from_slice(&json);
        for word in [bin.len() as u32, 0x004E_4942] {
            out.extend_from_slice(&word.to_le_bytes());
        }
        out.extend_from_slice(&bin);
        out
    }

    #[test]
    fn strides_short_indices_parents_and_mirrors_are_followed() {
        let (bodies, _) = read(&other(4, "1"), 10).unwrap();
        assert_eq!(bodies[0].name, "tri");
        let mesh = &bodies[0].mesh;
        // y up in the file is z up in the model
        assert_eq!(
            mesh.vertices,
            [[2.0e6, 0.0, 0.0], [3.0e6, 0.0, 0.0], [2.0e6, 0.0, 1.0e6]]
        );
        assert_eq!(mesh.triangles, [[0, 1, 2]]);
        // a mirrored node keeps the triangle facing the same way of its surface
        let (bodies, _) = read(&other(4, "-1"), 10).unwrap();
        assert_eq!(bodies[0].mesh.vertices[1], [2.0e6, 0.0, 1.0e6]);
        assert_eq!(bodies[0].mesh.vertices[2], [1.0e6, 0.0, 0.0]);
    }

    #[test]
    fn what_is_not_read_is_told_or_refused() {
        assert!(read(&other(1, "1"), 10)
            .unwrap_err()
            .contains("no triangles"));
        assert!(read(&other(4, "1"), 0).unwrap_err().contains("triangles"));
        let good = written();
        for end in [0, 11, 19, good.len() - 1] {
            assert!(read(&good[..end], 100).is_err(), "{end}");
        }
        for at in 0..good.len() {
            let mut bad = good.clone();
            bad[at] ^= 0x55;
            let _ = read(&bad, 100);
        }
    }
}
