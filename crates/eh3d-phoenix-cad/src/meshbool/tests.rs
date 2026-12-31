// =============================================================================
// EH3D-PHOENIX-CAD - crates/eh3d-phoenix-cad/src/meshbool/tests.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
use super::*;

const MM: f64 = 1.0e6;

/// A box with its corners in millimetres, turned outwards.
fn cuboid(lo: [f64; 3], hi: [f64; 3]) -> Mesh {
    let vertices: Vec<P3> = (0..8)
        .map(|i| {
            [
                if i & 1 == 0 { lo[0] } else { hi[0] } * MM,
                if i & 2 == 0 { lo[1] } else { hi[1] } * MM,
                if i & 4 == 0 { lo[2] } else { hi[2] } * MM,
            ]
        })
        .collect();
    let quads = [
        [0u32, 4, 6, 2],
        [1, 3, 7, 5],
        [0, 1, 5, 4],
        [2, 6, 7, 3],
        [0, 2, 3, 1],
        [4, 5, 7, 6],
    ];
    let mut triangles = Vec::new();
    for q in quads {
        triangles.push([q[0], q[1], q[2]]);
        triangles.push([q[0], q[2], q[3]]);
    }
    Mesh {
        vertices,
        triangles,
    }
}

/// A prism along z with a regular polygon of `n` sides as its base.
fn prism(centre: [f64; 2], radius: f64, n: usize, z0: f64, z1: f64) -> Mesh {
    let mut vertices = Vec::new();
    for z in [z0, z1] {
        for i in 0..n {
            let a = std::f64::consts::TAU * i as f64 / n as f64;
            vertices.push([
                (centre[0] + radius * a.cos()) * MM,
                (centre[1] + radius * a.sin()) * MM,
                z * MM,
            ]);
        }
    }
    let mut triangles = Vec::new();
    let top = n as u32;
    for i in 0..n as u32 {
        let j = (i + 1) % n as u32;
        triangles.push([i, j, top + j]);
        triangles.push([i, top + j, top + i]);
    }
    for i in 1..n as u32 - 1 {
        triangles.push([0, i + 1, i]);
        triangles.push([top, top + i, top + i + 1]);
    }
    Mesh {
        vertices,
        triangles,
    }
}

fn turned(mut m: Mesh, degrees: f64, about: [f64; 2]) -> Mesh {
    let (s, c) = degrees.to_radians().sin_cos();
    for v in &mut m.vertices {
        let (x, y) = (v[0] - about[0] * MM, v[1] - about[1] * MM);
        v[0] = about[0] * MM + x * c - y * s;
        v[1] = about[1] * MM + x * s + y * c;
    }
    m
}

fn mm3(m: &Mesh) -> f64 {
    m.volume_nm3() / 1.0e18
}

fn run(a: &Mesh, b: &Mesh, op: Op) -> Outcome {
    boolean(a, b, op, DEFAULT_MAX_TRIANGLES).unwrap()
}

fn near(got: f64, want: f64) {
    assert!(
        (got - want).abs() <= 1.0e-5 * want.abs().max(1.0),
        "{got} is not {want}"
    );
}

#[test]
fn two_overlapping_boxes_give_the_exact_union_difference_and_intersection() {
    let a = cuboid([0.0; 3], [10.0; 3]);
    let b = cuboid([5.0; 3], [15.0; 3]);
    let u = run(&a, &b, Op::Union);
    assert!(u.closed);
    near(mm3(&u.mesh), 1875.0);
    let d = run(&a, &b, Op::Difference);
    assert!(d.closed);
    near(mm3(&d.mesh), 875.0);
    let i = run(&a, &b, Op::Intersection);
    assert!(i.closed);
    near(mm3(&i.mesh), 125.0);
    assert!(u.from_first > 0 && u.from_second > 0);
}

#[test]
fn the_order_of_the_solids_does_not_change_a_union_or_an_intersection() {
    let a = cuboid([0.0; 3], [10.0; 3]);
    let b = cuboid([3.0, 2.0, 1.0], [14.0, 9.0, 7.0]);
    near(
        mm3(&run(&a, &b, Op::Union).mesh),
        mm3(&run(&b, &a, Op::Union).mesh),
    );
    near(
        mm3(&run(&a, &b, Op::Intersection).mesh),
        mm3(&run(&b, &a, Op::Intersection).mesh),
    );
    // inclusion and exclusion: |A| + |B| = |A or B| + |A and B|
    let both = mm3(&run(&a, &b, Op::Union).mesh) + mm3(&run(&a, &b, Op::Intersection).mesh);
    near(both, mm3(&a) + mm3(&b));
}

#[test]
fn solids_apart_or_touching_or_inside_each_other() {
    let a = cuboid([0.0; 3], [10.0; 3]);
    let far = cuboid([20.0; 3], [30.0; 3]);
    let u = run(&a, &far, Op::Union);
    assert!(u.closed);
    near(mm3(&u.mesh), 2000.0);
    let none = run(&a, &far, Op::Intersection);
    assert!(none.mesh.triangles.is_empty() && none.closed);
    near(mm3(&run(&a, &far, Op::Difference).mesh), 1000.0);

    // two boxes that touch in a whole face: the faces lie in one plane
    let next = cuboid([10.0, 0.0, 0.0], [20.0, 10.0, 10.0]);
    let u = run(&a, &next, Op::Union);
    assert!(u.closed);
    near(mm3(&u.mesh), 2000.0);
    near(mm3(&run(&a, &next, Op::Difference).mesh), 1000.0);
    assert!(mm3(&run(&a, &next, Op::Intersection).mesh).abs() < 1.0e-3);

    // a box inside a box makes a cavity
    let small = cuboid([2.0; 3], [8.0; 3]);
    let hollow = run(&a, &small, Op::Difference);
    assert!(hollow.closed);
    near(mm3(&hollow.mesh), 1000.0 - 216.0);
    near(mm3(&run(&a, &small, Op::Union).mesh), 1000.0);
    near(mm3(&run(&a, &small, Op::Intersection).mesh), 216.0);
}

#[test]
fn the_same_solid_twice_is_itself() {
    let a = cuboid([0.0; 3], [10.0; 3]);
    let u = run(&a, &a, Op::Union);
    assert!(u.closed);
    near(mm3(&u.mesh), 1000.0);
    near(mm3(&run(&a, &a, Op::Intersection).mesh), 1000.0);
    assert!(mm3(&run(&a, &a, Op::Difference).mesh).abs() < 1.0e-3);
}

#[test]
fn a_round_hole_through_a_box() {
    let a = cuboid([0.0; 3], [10.0; 3]);
    let n = 48;
    let pin = prism([5.0, 5.0], 3.0, n, -1.0, 11.0);
    let area = 0.5 * n as f64 * 9.0 * (std::f64::consts::TAU / n as f64).sin();
    let d = run(&a, &pin, Op::Difference);
    assert!(d.closed, "the box with a hole is not closed");
    near(mm3(&d.mesh), 1000.0 - area * 10.0);
    let i = run(&a, &pin, Op::Intersection);
    assert!(i.closed);
    near(mm3(&i.mesh), area * 10.0);
    // a blind hole that stops inside
    let blind = prism([5.0, 5.0], 3.0, n, 4.0, 11.0);
    let d = run(&a, &blind, Op::Difference);
    assert!(d.closed);
    near(mm3(&d.mesh), 1000.0 - area * 6.0);
}

#[test]
fn a_box_turned_by_forty_five_degrees_cuts_an_octagon() {
    let a = cuboid([0.0; 3], [10.0; 3]);
    let b = turned(cuboid([0.0; 3], [10.0; 3]), 45.0, [5.0, 5.0]);
    let i = run(&a, &b, Op::Intersection);
    assert!(i.closed);
    // a regular octagon of inradius 5 mm, 10 mm high
    let octagon = 8.0 * 25.0 * (22.5f64).to_radians().tan();
    near(mm3(&i.mesh), octagon * 10.0);
    let u = run(&a, &b, Op::Union);
    assert!(u.closed);
    near(mm3(&u.mesh), 2000.0 - octagon * 10.0);
}

#[test]
fn two_prisms_that_cross_like_a_plus() {
    let n = 40;
    let a = prism([0.0, 0.0], 4.0, n, -10.0, 10.0);
    let b = turned(
        cuboid([-10.0, -2.0, -2.0], [10.0, 2.0, 2.0]),
        0.0,
        [0.0, 0.0],
    );
    let u = run(&a, &b, Op::Union);
    assert!(u.closed);
    let i = run(&a, &b, Op::Intersection);
    assert!(i.closed);
    near(mm3(&u.mesh) + mm3(&i.mesh), mm3(&a) + mm3(&b));
}

#[test]
fn a_surface_that_is_not_closed_or_is_turned_inside_out_is_refused() {
    let a = cuboid([0.0; 3], [10.0; 3]);
    let mut open = a.clone();
    open.triangles.pop();
    let err = boolean(&open, &a, Op::Union, 1000).unwrap_err();
    assert!(err.contains("not a closed surface"), "{err}");
    let mut inside_out = a.clone();
    for t in &mut inside_out.triangles {
        t.swap(1, 2);
    }
    let err = boolean(&a, &inside_out, Op::Union, 1000).unwrap_err();
    assert!(err.contains("inside out"), "{err}");
    let err = boolean(&Mesh::default(), &a, Op::Union, 1000).unwrap_err();
    assert!(err.contains("no triangles"), "{err}");
    let mut bad = a.clone();
    bad.vertices[0][0] = f64::NAN;
    assert!(boolean(&bad, &a, Op::Union, 1000).is_err());
}

#[test]
fn a_result_larger_than_the_limit_is_refused() {
    let a = cuboid([0.0; 3], [10.0; 3]);
    let b = cuboid([5.0; 3], [15.0; 3]);
    let err = boolean(&a, &b, Op::Union, 10).unwrap_err();
    assert!(err.contains("more than 10 triangles"), "{err}");
}

#[test]
fn the_operations_are_named_in_words() {
    assert_eq!(Op::parse("Union"), Some(Op::Union));
    assert_eq!(Op::parse("subtract"), Some(Op::Difference));
    assert_eq!(Op::parse("intersect"), Some(Op::Intersection));
    assert_eq!(Op::parse("xor"), None);
}

#[test]
fn the_same_inputs_give_the_same_bytes() {
    let a = cuboid([0.0; 3], [10.0; 3]);
    let pin = prism([5.0, 5.0], 3.0, 24, -1.0, 11.0);
    let first = run(&a, &pin, Op::Difference);
    let second = run(&a, &pin, Op::Difference);
    assert_eq!(first, second);
}

/// How many pieces that share no point the surface has.
fn shells(m: &Mesh) -> usize {
    let mut root: Vec<usize> = (0..m.vertices.len()).collect();
    fn find(root: &mut [usize], mut i: usize) -> usize {
        while root[i] != i {
            root[i] = root[root[i]];
            i = root[i];
        }
        i
    }
    for t in &m.triangles {
        let a = find(&mut root, t[0] as usize);
        for &v in &t[1..] {
            let b = find(&mut root, v as usize);
            root[b] = a;
        }
    }
    let mut seen: Vec<usize> = m
        .triangles
        .iter()
        .map(|t| find(&mut root, t[0] as usize))
        .collect();
    seen.sort_unstable();
    seen.dedup();
    seen.len()
}

#[test]
fn a_union_joins_two_boxes_that_touch_along_a_face_on_any_side() {
    let a = cuboid([0.0; 3], [10.0; 3]);
    for (lo, hi) in [
        ([10.0, 0.0, 0.0], [20.0, 10.0, 10.0]),
        ([-10.0, 0.0, 0.0], [0.0, 10.0, 10.0]),
        ([0.0, 10.0, 0.0], [10.0, 20.0, 10.0]),
        ([0.0, -10.0, 0.0], [10.0, 0.0, 10.0]),
        ([0.0, 0.0, 10.0], [10.0, 10.0, 20.0]),
        ([0.0, 0.0, -10.0], [10.0, 10.0, 0.0]),
        // a smaller face on a larger one
        ([2.0, 3.0, 10.0], [6.0, 7.0, 14.0]),
    ] {
        let b = cuboid(lo, hi);
        let u = run(&a, &b, Op::Union);
        assert!(u.closed, "{lo:?}");
        assert_eq!(shells(&u.mesh), 1, "{lo:?}");
        near(mm3(&u.mesh), mm3(&a) + mm3(&b));
    }
}

#[test]
fn a_union_keeps_apart_what_only_touches_along_an_edge() {
    let a = cuboid([0.0; 3], [10.0; 3]);
    let edge = cuboid([10.0, 10.0, 0.0], [20.0, 20.0, 10.0]);
    let u = run(&a, &edge, Op::Union);
    assert!(u.closed);
    near(mm3(&u.mesh), 2000.0);
}

#[test]
fn a_cut_right_through_leaves_no_skin_over_the_opening() {
    let block = cuboid([0.0; 3], [10.0; 3]);
    let core = cuboid([3.0, 3.0, 0.0], [7.0, 7.0, 10.0]);
    let out = run(&block, &core, Op::Difference);
    assert!(out.closed);
    for t in &out.mesh.triangles {
        let [a, b, c] = out.mesh.corners(t);
        let n = out.mesh.normal(t);
        let len = n.iter().map(|x| x * x).sum::<f64>().sqrt();
        if len == 0.0 || (n[2] / len).abs() < 0.5 {
            continue;
        }
        let x = (a[0] + b[0] + c[0]) / 3.0 / MM;
        let y = (a[1] + b[1] + c[1]) / 3.0 / MM;
        assert!(
            !(3.01..6.99).contains(&x) || !(3.01..6.99).contains(&y),
            "a face at {x} {y} closes the opening"
        );
    }
}

#[test]
fn two_points_that_lie_on_each_others_sides_do_not_split_for_ever() {
    // the second and the last point are a seventh of a nanometre apart
    let points = [
        [8_184_867.172_008_673, 8_184_867.172_008_673, 0.0],
        [8_543_788.099_290_634, 7_820_625.125_903_239, 0.0],
        [13_733_355.314_478_733, 2_554_120.559_866_843_7, 0.0],
        [8_543_788.202_901_21, 7_820_625.020_756_594, 0.0],
    ];
    let done = split_sides(&points, vec![[0, 1, 2], [3, 2, 0]]).unwrap();
    assert!(done.iter().all(|t| !t.contains(&1)), "{done:?}");
    assert_eq!(done.len(), 2);
}
