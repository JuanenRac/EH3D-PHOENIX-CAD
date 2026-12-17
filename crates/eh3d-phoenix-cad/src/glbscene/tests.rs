// =============================================================================
// EH3D-PHOENIX-CAD - crates/eh3d-phoenix-cad/src/glbscene/tests.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
use super::*;

/// A cube of `side` nanometres with a corner at `at`, as 12 triangles on 8 vertices that face out.
fn cube(at: f64, side: f64) -> Mesh {
    let v = |x: f64, y: f64, z: f64| [at + x * side, at + y * side, at + z * side];
    Mesh {
        vertices: vec![
            v(0.0, 0.0, 0.0),
            v(1.0, 0.0, 0.0),
            v(1.0, 1.0, 0.0),
            v(0.0, 1.0, 0.0),
            v(0.0, 0.0, 1.0),
            v(1.0, 0.0, 1.0),
            v(1.0, 1.0, 1.0),
            v(0.0, 1.0, 1.0),
        ],
        triangles: vec![
            [0, 2, 1],
            [0, 3, 2],
            [4, 5, 6],
            [4, 6, 7],
            [0, 1, 5],
            [0, 5, 4],
            [1, 2, 6],
            [1, 6, 5],
            [2, 3, 7],
            [2, 7, 6],
            [3, 0, 4],
            [3, 4, 7],
        ],
    }
}

/// A prism with `n` sides about the Z axis, of radius `r` and height `h`, as a closed surface.
fn drum(n: usize, r: f64, h: f64) -> Mesh {
    let mut vertices = Vec::new();
    for k in 0..n {
        let a = std::f64::consts::TAU * k as f64 / n as f64;
        vertices.push([r * a.cos(), r * a.sin(), 0.0]);
        vertices.push([r * a.cos(), r * a.sin(), h]);
    }
    vertices.push([0.0, 0.0, 0.0]);
    vertices.push([0.0, 0.0, h]);
    let (bottom, top) = ((2 * n) as u32, (2 * n + 1) as u32);
    let mut triangles = Vec::new();
    for k in 0..n {
        let j = (k + 1) % n;
        let (b0, t0, b1, t1) = (
            (2 * k) as u32,
            (2 * k + 1) as u32,
            (2 * j) as u32,
            (2 * j + 1) as u32,
        );
        triangles.push([b0, b1, t1]);
        triangles.push([b0, t1, t0]);
        triangles.push([bottom, b1, b0]);
        triangles.push([top, t0, t1]);
    }
    Mesh {
        vertices,
        triangles,
    }
}

fn scene(bodies: &[(&str, &str, &Mesh)], crease: u32) -> Vec<u8> {
    let list: Vec<SceneBody> = bodies
        .iter()
        .map(|(name, material, mesh)| SceneBody {
            name,
            material,
            mesh,
        })
        .collect();
    scene_to_glb(&list, crease, 1_000_000).unwrap()
}

#[test]
fn a_scene_has_a_node_for_each_solid_and_a_material_for_each_name() {
    let a = cube(0.0, 10.0e6);
    let b = cube(20.0e6, 5.0e6);
    let c = cube(40.0e6, 2.0e6);
    let bytes = scene(
        &[("box", "", &a), ("lid", "PLA", &b), ("knob", "PLA", &c)],
        40,
    );
    let read = read_scene(&bytes).unwrap();
    assert_eq!(
        read.iter().map(|r| r.name.as_str()).collect::<Vec<_>>(),
        ["box", "lid", "knob"]
    );
    assert_eq!(
        read.iter().map(|r| r.material.as_str()).collect::<Vec<_>>(),
        ["", "PLA", "PLA"]
    );
    // the colour is the one of the OBJ and 3MF files, exactly
    assert_eq!(read[0].srgb, material_colour(""));
    assert_eq!(read[1].srgb, material_colour("PLA"));
    assert_eq!(read[1].srgb, read[2].srgb);
    let json = std::str::from_utf8(&bytes[20..20 + word(&bytes, 12).unwrap() as usize]).unwrap();
    assert_eq!(json.matches("\"pbrMetallicRoughness\"").count(), 2);
    assert!(json.contains("\"name\":\"model\""));
    assert!(json.contains("\"children\":[1,2,3]"));
    assert!(json.contains("\"profile\":\"phoenix-cad-glb/2\""));
}

#[test]
fn the_solids_come_back_with_their_volume_and_their_box() {
    let a = cube(0.0, 10.0e6);
    let d = drum(48, 5.0e6, 12.0e6);
    let read = read_scene(&scene(&[("cube", "steel", &a), ("drum", "PLA", &d)], 40)).unwrap();
    for (got, want) in read.iter().zip([&a, &d]) {
        let (v, w) = (got.mesh.volume_nm3(), want.volume_nm3());
        assert!((v - w).abs() < 1.0e-6 * w, "{v} {w}");
        let (lo, hi) = got.mesh.bounds().unwrap();
        let (wlo, whi) = want.bounds().unwrap();
        for axis in 0..3 {
            assert!((lo[axis] - wlo[axis]).abs() < 10.0, "{lo:?} {wlo:?}");
            assert!((hi[axis] - whi[axis]).abs() < 10.0, "{hi:?} {whi:?}");
        }
    }
}

#[test]
fn a_curved_surface_shares_its_vertices_and_the_corners_of_a_box_stay_sharp() {
    let a = cube(0.0, 10.0e6);
    let d = drum(48, 5.0e6, 12.0e6);
    let smooth_cube = read_scene(&scene(&[("c", "", &a)], 40)).unwrap();
    // 6 faces with 4 vertices each: every corner has three normals
    assert_eq!(smooth_cube[0].vertices, 24);
    let curved = read_scene(&scene(&[("d", "", &d)], 40)).unwrap();
    // the wall: 2 vertices for each of the 48 steps shared by their two triangles; the two caps:
    // a centre and 48 corners each (they make a sharp edge with the wall)
    assert_eq!(curved[0].vertices, 2 * 48 + 2 * 48 + 2);
    // with every edge sharp the wall is not shared
    let flat = read_scene(&scene(&[("d", "", &d)], 0)).unwrap();
    assert!(flat[0].vertices > curved[0].vertices);
    // a crease of 180 degrees blends everything: one vertex for each vertex of the mesh
    let all = read_scene(&scene(&[("d", "", &d)], 180)).unwrap();
    assert_eq!(all[0].vertices, d.vertices.len());
}

#[test]
fn the_normals_of_a_curved_wall_look_out_of_the_axis() {
    let d = drum(48, 5.0e6, 12.0e6);
    let bytes = scene(&[("d", "", &d)], 40);
    let (json, bin) = chunks(&bytes).unwrap();
    let root: Value = serde_json::from_str(json.trim_end_matches(' ')).unwrap();
    let (n, pos) = accessor(&root, bin, 0, 5126, "VEC3", 12).unwrap();
    let (_, nor) = accessor(&root, bin, 1, 5126, "VEC3", 12).unwrap();
    let f = |raw: &[u8], i: usize| f32::from_le_bytes(raw[i * 4..i * 4 + 4].try_into().unwrap());
    let mut round = 0;
    for v in 0..n {
        let p = [f(pos, v * 3), f(pos, v * 3 + 1), f(pos, v * 3 + 2)];
        let q = [f(nor, v * 3), f(nor, v * 3 + 1), f(nor, v * 3 + 2)];
        let len = (q[0] * q[0] + q[1] * q[1] + q[2] * q[2]).sqrt();
        assert!((len - 1.0).abs() < 1.0e-4, "{q:?}");
        if q[2].abs() < 1.0e-4 {
            // a vertex of the wall: its normal is the direction of the radius, give or take the
            // two unequal triangles that the sides of a step have on its two sides
            let r = (p[0] * p[0] + p[1] * p[1]).sqrt();
            let along = (p[0] * q[0] + p[1] * q[1]) / r;
            assert!(along > 0.999, "{p:?} {q:?}");
            round += 1;
        }
    }
    assert_eq!(round, 96);
}

#[test]
fn the_same_solids_give_the_same_bytes_and_the_file_has_no_date_or_host() {
    let a = cube(0.0, 10.0e6);
    let first = scene(&[("a", "PLA", &a)], 40);
    assert_eq!(first, scene(&[("a", "PLA", &a)], 40));
    let text = String::from_utf8_lossy(&first);
    for word in ["date", "host", "user", "version\":\"0"] {
        assert!(!text.contains(word), "{word}");
    }
    assert_eq!(&first[0..4], b"glTF");
    assert_eq!(word(&first, 8).unwrap() as usize, first.len());
}

#[test]
fn what_cannot_be_written_is_refused_by_name() {
    let a = cube(0.0, 10.0e6);
    let list = [SceneBody {
        name: "a",
        material: "",
        mesh: &a,
    }];
    assert_eq!(
        scene_to_glb(&[], 40, 100).unwrap_err().code(),
        "PHOENIX-CAD-018"
    );
    assert_eq!(
        scene_to_glb(&list, 40, 11).unwrap_err().code(),
        "PHOENIX-CAD-050"
    );
    let empty = Mesh {
        vertices: Vec::new(),
        triangles: Vec::new(),
    };
    let none = [SceneBody {
        name: "a",
        material: "",
        mesh: &empty,
    }];
    assert_eq!(
        scene_to_glb(&none, 40, 100).unwrap_err().code(),
        "PHOENIX-CAD-018"
    );
    // a name that is not plain is written plain
    let odd = [SceneBody {
        name: "a\"b\\c\n",
        material: "x\"y",
        mesh: &a,
    }];
    let read = read_scene(&scene_to_glb(&odd, 40, 100).unwrap()).unwrap();
    assert_eq!(read[0].name, "a_b_c_");
    assert_eq!(read[0].material, "x_y");
}

#[test]
fn bytes_that_are_not_a_file_of_the_profile_are_refused_and_never_panic() {
    let a = cube(0.0, 10.0e6);
    let good = scene(&[("a", "PLA", &a)], 40);
    assert!(read_scene(&good).is_ok());
    assert!(read_scene(&[]).is_err());
    assert!(read_scene(b"glTF").is_err());
    // the file of the first profile is not one of this one
    let first = crate::glb::solid_to_glb(
        &crate::prism::Solid::from_prisms(
            &[crate::prism::Prism::new(
                [crate::Length::ZERO; 3],
                [crate::Length::from_mm(5).unwrap(); 3],
            )
            .unwrap()],
            &crate::prism::Limits::default(),
        )
        .unwrap(),
        "c",
        1000,
    )
    .unwrap();
    assert!(read_scene(&first).is_err());
    // every cut of the file, and every byte turned into another, is an answer and not a panic
    for end in 0..good.len() {
        assert!(read_scene(&good[..end]).is_err(), "{end}");
    }
    for at in 0..good.len() {
        let mut broken = good.clone();
        broken[at] ^= 0xA5;
        let _ = read_scene(&broken);
    }
    // an index past the last vertex
    let mut broken = good.clone();
    let end = broken.len();
    broken[end - 4..].copy_from_slice(&u32::MAX.to_le_bytes());
    assert!(read_scene(&broken).is_err());
}

#[test]
fn a_box_with_a_rounded_lid_and_a_chamfered_floor_comes_back_from_the_file_with_its_volume() {
    use crate::enclosure::{Edging, Enclosure, EnclosureParams, Operation, Treatment};
    let mm = |v: i64| crate::Length::from_mm(v).unwrap();
    let mut e = Enclosure::new(EnclosureParams {
        inner_length: mm(100),
        inner_width: mm(60),
        inner_height: mm(30),
        wall: mm(2),
        floor: mm(2),
        lid: mm(3),
        edge_margin: mm(3),
        min_web: mm(2),
    })
    .unwrap();
    e.apply(Operation::SetEdging(Edging {
        top: Treatment::Round(mm(2)),
        bottom: Treatment::Chamfer(mm(1)),
        ..Edging::default()
    }))
    .unwrap();
    let settings = crate::config::Settings::defaults().mesh;
    let bodies = crate::solid::bodies(&e, &settings).unwrap();
    let list: Vec<SceneBody> = bodies
        .iter()
        .map(|b| SceneBody {
            name: &b.name,
            material: &b.material,
            mesh: &b.mesh,
        })
        .collect();
    let read = read_scene(&scene_to_glb(&list, 40, 10_000_000).unwrap()).unwrap();
    assert_eq!(read.len(), 1);
    let want = bodies[0].mesh.volume_nm3();
    let got = read[0].mesh.volume_nm3();
    // the positions are single precision metres
    assert!((got - want).abs() < 1.0e-4 * want, "{got} {want}");
    // the curved strips share their normals and the corners of the box stay sharp, so the file
    // holds more vertices than the surface has
    assert!(read[0].vertices > bodies[0].mesh.vertices.len());
}
