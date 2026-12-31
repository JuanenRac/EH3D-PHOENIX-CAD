// =============================================================================
// EH3D-PHOENIX-CAD - crates/eh3d-phoenix-cad/src/step_import/unread_tests.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
// SPDX-License-Identifier: GPL-3.0-or-later
//! What a reading of a STEP file says it left out, and the places of an assembly that is linked
//! through a plain relationship of representations.

use super::names::tests::{file, limits, product, tetra};
use super::{read_step, StepLimits};
use crate::interchange::{read_file_checked, ReadLimits};

/// The rack `R` (definition 1502, representation 1504) with no solid of its own.
fn rack() -> Vec<String> {
    vec![
        "#1500=PRODUCT('R','Rack','',());".to_owned(),
        "#1501=PRODUCT_DEFINITION_FORMATION('','',#1500);".to_owned(),
        "#1502=PRODUCT_DEFINITION('design','',#1501,$);".to_owned(),
        "#1503=PRODUCT_DEFINITION_SHAPE('','',#1502);".to_owned(),
        "#1504=SHAPE_REPRESENTATION('rack shape',(),$);".to_owned(),
        "#1505=SHAPE_DEFINITION_REPRESENTATION(#1503,#1504);".to_owned(),
    ]
}

/// One occurrence of the part (definition 1302, representation 1304) in the rack, `x` mm along x.
fn link(base: usize, x: f64) -> Vec<String> {
    vec![
        format!("#{base}=NEXT_ASSEMBLY_USAGE_OCCURRENCE('{base}','Bolt {base}','',#1502,#1302,$);"),
        format!("#{}=PRODUCT_DEFINITION_SHAPE('','',#{base});", base + 1),
        format!("#{}=CARTESIAN_POINT('',(0.0,0.0,0.0));", base + 2),
        format!("#{}=AXIS2_PLACEMENT_3D('',#{},$,$);", base + 3, base + 2),
        format!("#{}=CARTESIAN_POINT('',({x:?},0.0,0.0));", base + 4),
        format!("#{}=AXIS2_PLACEMENT_3D('',#{},$,$);", base + 5, base + 4),
        format!(
            "#{}=ITEM_DEFINED_TRANSFORMATION('','',#{},#{});",
            base + 6,
            base + 3,
            base + 5
        ),
        format!(
            "#{}=(REPRESENTATION_RELATIONSHIP('','',#1304,#1504) \
             REPRESENTATION_RELATIONSHIP_WITH_TRANSFORMATION(#{}) \
             SHAPE_REPRESENTATION_RELATIONSHIP());",
            base + 7,
            base + 6
        ),
        format!(
            "#{}=CONTEXT_DEPENDENT_SHAPE_REPRESENTATION(#{},#{});",
            base + 8,
            base + 7,
            base + 1
        ),
    ]
}

fn warned(text: &str) -> Vec<(&'static str, String)> {
    read_file_checked("a.step", text.as_bytes(), &ReadLimits::shipped())
        .unwrap()
        .warnings
        .iter()
        .map(|w| {
            (
                w.name(),
                crate::mesh_cli::warning_text(w, crate::lang::Lang::En),
            )
        })
        .collect()
}

#[test]
fn what_is_not_read_beside_a_solid_is_said() {
    let text = file(&[
        tetra(1000, "plate"),
        vec![
            "#5000=SHELL_BASED_SURFACE_MODEL('a',());".to_owned(),
            "#5001=SHELL_BASED_SURFACE_MODEL('b',());".to_owned(),
            "#5002=TESSELLATED_SOLID('c',(),$);".to_owned(),
        ],
    ]);
    let said = warned(&text);
    assert_eq!(said.len(), 1, "{said:?}");
    assert_eq!(said[0].0, "ignored");
    assert!(
        said[0].1.contains("SHELL_BASED_SURFACE_MODEL x2"),
        "{said:?}"
    );
    assert!(said[0].1.contains("TESSELLATED_SOLID x1"), "{said:?}");
}

#[test]
fn a_second_data_section_is_said_to_be_left_out() {
    let mut text = file(&[tetra(1000, "plate")]);
    text = text.replace(
        "END-ISO-10303-21;",
        "DATA;\n#1=CARTESIAN_POINT('DATA;',(0.0,0.0,0.0));\nENDSEC;\nEND-ISO-10303-21;",
    );
    let said = warned(&text);
    assert_eq!(said.len(), 1, "{said:?}");
    assert!(said[0].1.contains("DATA x1"), "{said:?}");
    assert!(warned(&file(&[tetra(1000, "plate")])).is_empty());
}

#[test]
fn places_that_are_not_used_are_counted() {
    let text = file(&[
        tetra(1000, "plate"),
        product(1300, "B-1", "Bolt", 1100),
        rack(),
        link(1600, 100.0),
        link(1700, 200.0),
        link(1800, 300.0),
    ]);
    // shipped settings: the parts are not placed, and the reading says how many are missing
    assert_eq!(read_step(&text, &limits()).unwrap().len(), 1);
    let said = warned(&text);
    assert_eq!(said.len(), 1, "{said:?}");
    assert_eq!(said[0].0, "assembly_not_placed");
    assert!(said[0].1.contains("3 places"), "{said:?}");
    assert!(said[0].1.contains("2 repetitions"), "{said:?}");
}

#[test]
fn a_part_behind_a_plain_relationship_of_representations_is_still_placed() {
    // the product names an empty representation, related to the one that lists the solid
    let bolt = vec![
        "#1300=PRODUCT('B-1','Bolt','',());".to_owned(),
        "#1301=PRODUCT_DEFINITION_FORMATION('','',#1300);".to_owned(),
        "#1302=PRODUCT_DEFINITION('design','',#1301,$);".to_owned(),
        "#1303=PRODUCT_DEFINITION_SHAPE('','',#1302);".to_owned(),
        "#1304=SHAPE_REPRESENTATION('bolt shape',(),$);".to_owned(),
        "#1305=SHAPE_DEFINITION_REPRESENTATION(#1303,#1304);".to_owned(),
        "#1350=ADVANCED_BREP_SHAPE_REPRESENTATION('',(#1100),$);".to_owned(),
        "#1351=SHAPE_REPRESENTATION_RELATIONSHIP('','',#1304,#1350);".to_owned(),
    ];
    let text = file(&[
        tetra(1000, "plate"),
        bolt,
        rack(),
        link(1600, 100.0),
        link(1700, 200.0),
    ]);
    let placed = StepLimits {
        place: true,
        ..limits()
    };
    let bodies = read_step(&text, &placed).unwrap();
    assert_eq!(bodies.len(), 2);
    let mut starts: Vec<i64> = bodies
        .iter()
        .map(|b| {
            b.mesh
                .vertices
                .iter()
                .map(|v| (v[0] / 1.0e6).round() as i64)
                .min()
                .unwrap_or(0)
        })
        .collect();
    starts.sort_unstable();
    assert_eq!(starts, [100, 200]);
}
