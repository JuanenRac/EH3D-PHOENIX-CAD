// =============================================================================
// EH3D-PHOENIX-CAD - crates/eh3d-phoenix-cad/src/window/scalars.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
// SPDX-License-Identifier: GPL-3.0-or-later
//! The variables that hold a number or an angle: how the sheet of variables writes them, reads
//! what is typed for them and adds them. A variable keeps what it holds (a length, a number or an
//! angle) when it is changed; the sheet and the button that adds a variable choose it.

use super::*;

/// A number or an angle as text, with the decimals that matter: `2.5`, `-0.5`, `45 deg`. A length
/// is written in nanometres (the window writes lengths in the unit of the settings instead). The
/// text reads back to the same value.
pub(super) fn scalar_text(value: VarValue) -> String {
    let (raw, suffix) = match value {
        VarValue::Length(length) => return format!("{} nm", length.get()),
        VarValue::Number(n) => (n, ""),
        VarValue::Angle(angle) => (angle.get(), " deg"),
    };
    let sign = if raw < 0 { "-" } else { "" };
    let magnitude = raw.unsigned_abs();
    let (whole, fraction) = (magnitude / 1_000_000_000, magnitude % 1_000_000_000);
    let mut text = format!("{sign}{whole}");
    if fraction != 0 {
        let digits = format!("{fraction:09}");
        text.push('.');
        text.push_str(digits.trim_end_matches('0'));
    }
    text.push_str(suffix);
    text
}

impl Window {
    /// What a variable holds, as the sheet shows it: a length in the unit of the settings, a
    /// number or an angle with the decimals that matter.
    pub(super) fn variable_text(&self, value: VarValue) -> String {
        match value {
            VarValue::Length(length) => self.unit_text(length),
            other => scalar_text(other),
        }
    }

    /// What a text typed for a variable of a kind calculates to. A length is read as before (with or
    /// without its unit, or a formula). A number is a number or a formula that ends in one. An
    /// angle is an angle with its unit, a bare number that is degrees, or a formula that ends in an
    /// angle. A result of another kind is refused with `PHOENIX-CAD-024`.
    pub fn variable_value_of(&self, text: &str, kind: VarKind) -> Result<VarValue, CadError> {
        let t = text.trim();
        if kind == VarKind::Length {
            return self.variable_value(t).map(VarValue::Length);
        }
        let formula = if kind == VarKind::Angle && !t.chars().any(char::is_alphabetic) {
            format!("({t}) * 1 deg")
        } else {
            t.to_string()
        };
        let names = VariableNames {
            vars: &self.mech.vars,
            constants: &self.settings.constants,
        };
        let value = parse(&formula, &self.settings.expr)?.eval(&names, &self.settings.expr)?;
        let held = VarValue::from_value(value, 0)?;
        if held.kind() == kind {
            Ok(held)
        } else {
            Err(CadError::ExprEval {
                pos: 0,
                why: format!(
                    "a {} was expected but the result is a {}",
                    kind.name(),
                    held.kind().name()
                ),
            })
        }
    }

    /// Adds a variable that does not exist yet and holds a length, a number or an angle. The text
    /// is a value or a formula of that kind.
    pub fn add_variable_kind(&mut self, name: &str, text: &str, kind: VarKind) {
        if self.read_only_refusal() {
            return;
        }
        let result = self.variable_change(name.trim(), text, true, kind);
        self.finish(result);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fresh() -> Window {
        Window::new(Lang::En, Settings::defaults(), UiSettings::defaults()).unwrap()
    }

    fn mm(v: i64) -> Length {
        Length::from_mm(v).unwrap()
    }

    fn number(raw: i64) -> VarValue {
        VarValue::number(raw).unwrap()
    }

    fn angle(raw: i64) -> VarValue {
        VarValue::angle(raw).unwrap()
    }

    fn row(w: &Window, name: &str) -> SheetRow {
        w.sheet().into_iter().find(|r| r.name == name).unwrap()
    }

    /// A folder for one test, removed when the test is over.
    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Folder {
            let dir = std::env::temp_dir()
                .join(format!("phoenix-cad-scalars-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            Folder(dir)
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn numbers_and_angles_are_written_with_the_decimals_that_matter_and_read_back() {
        assert_eq!(scalar_text(number(0)), "0");
        assert_eq!(scalar_text(number(2_500_000_000)), "2.5");
        assert_eq!(scalar_text(number(-500_000_000)), "-0.5");
        assert_eq!(scalar_text(number(1)), "0.000000001");
        assert_eq!(scalar_text(number(123_456_789_000)), "123.456789");
        assert_eq!(scalar_text(angle(45_000_000_000)), "45 deg");
        assert_eq!(scalar_text(angle(-22_500_000_000)), "-22.5 deg");
        assert_eq!(
            scalar_text(VarValue::Length(Length::new(5).unwrap())),
            "5 nm"
        );
        let w = fresh();
        for value in [
            number(0),
            number(1),
            number(-1),
            number(2_500_000_000),
            number(999_999_999_999_999),
            number(-999_999_999_999_999),
            angle(0),
            angle(1),
            angle(-1),
            angle(45_000_000_000),
            angle(999_999_999_999_999),
            angle(-999_999_999_999_999),
        ] {
            let text = scalar_text(value);
            let kind = value.kind();
            assert_eq!(w.variable_value_of(&text, kind).unwrap(), value, "{text}");
        }
    }

    #[test]
    fn a_number_and_an_angle_are_added_shown_and_changed_in_the_sheet() {
        let mut w = fresh();
        w.add_variable("depth", "5 mm");
        w.add_variable_kind("turns", "2.5", VarKind::Number);
        w.add_variable_kind("slope", "45", VarKind::Angle);
        assert!(!w.status.is_problem(), "{:?}", w.status);
        assert_eq!(w.mech.version(), 7);
        assert_eq!(row(&w, "depth").kind, VarKind::Length);
        assert_eq!(row(&w, "depth").value, mm(5));
        assert_eq!(row(&w, "turns").kind, VarKind::Number);
        assert_eq!(row(&w, "turns").text, "2.5");
        assert_eq!(row(&w, "turns").value, Length::ZERO);
        assert_eq!(row(&w, "slope").kind, VarKind::Angle);
        assert_eq!(row(&w, "slope").text, "45 deg");
        assert_eq!(w.mech.vars.get_value("slope"), Some(angle(45_000_000_000)));
        // a variable keeps its kind: the text is read as that kind
        w.set_variable("slope", "90 deg");
        assert_eq!(row(&w, "slope").text, "90 deg");
        w.set_variable("slope", "slope / 2");
        assert_eq!(row(&w, "slope").text, "45 deg");
        w.set_variable("slope", "30");
        assert_eq!(row(&w, "slope").text, "30 deg");
        w.set_variable("turns", "turns * 2");
        assert_eq!(row(&w, "turns").text, "5");
        w.set_variable("turns", "depth / 2 mm");
        assert_eq!(row(&w, "turns").text, "2.5");
        assert_eq!(
            w.status,
            Status::Done(
                Msg::VariableChanged,
                vec!["turns".to_string(), "2.5".to_string()]
            )
        );
        // each change is one entry of the history of the window
        w.undo();
        assert_eq!(row(&w, "turns").text, "5");
        // the length still takes lengths
        w.set_variable("depth", "7 mm");
        assert_eq!(row(&w, "depth").value, mm(7));
    }

    #[test]
    fn a_result_of_another_kind_is_refused_and_nothing_changes() {
        let mut w = fresh();
        w.add_variable("depth", "5 mm");
        w.add_variable_kind("turns", "2", VarKind::Number);
        w.add_variable_kind("slope", "45 deg", VarKind::Angle);
        let before = w.mech.clone();
        for text in ["3 mm", "45 deg", "true", "nothing + 1", "turns +", "depth"] {
            w.set_variable("turns", text);
            assert!(w.status.is_problem(), "{text}");
            assert_eq!(w.mech, before, "{text}");
        }
        for text in ["3 mm", "turns", "true", "nothing + 1", "depth"] {
            w.set_variable("slope", text);
            assert!(w.status.is_problem(), "{text}");
            assert_eq!(w.mech, before, "{text}");
        }
        // a length is not a number either
        w.set_variable("depth", "turns");
        assert!(w.status.is_problem());
        w.set_variable("depth", "slope");
        assert!(w.status.is_problem());
        assert_eq!(w.mech, before);
        // a number out of range, a name that is taken and a name that is not a word
        w.add_variable_kind("big", "2000000", VarKind::Number);
        assert!(w.status.is_problem());
        w.add_variable_kind("turns", "3", VarKind::Number);
        assert!(w.status.is_problem());
        w.add_variable_kind("2fast", "3", VarKind::Angle);
        assert!(w.status.is_problem());
        assert_eq!(w.mech, before);
    }

    #[test]
    fn the_box_follows_a_number_and_an_angle_variable() {
        let mut w = fresh();
        w.add_variable_kind("turns", "3", VarKind::Number);
        w.add_variable_kind("slope", "60", VarKind::Angle);
        let mut next = w.mech.clone();
        next.model
            .set_expr(Param::Wall, "1 mm * turns", &w.settings.expr)
            .unwrap();
        next.model
            .set_expr(Param::Lid, "1 mm * (slope / 30 deg)", &w.settings.expr)
            .unwrap();
        w.mech = next;
        w.built = w.rebuild(&w.mech).unwrap();
        w.refresh();
        assert_eq!(w.params().wall, mm(3));
        assert_eq!(w.params().lid, mm(2));
        assert_eq!(
            w.sheet()
                .iter()
                .find(|r| r.name == "turns")
                .unwrap()
                .used_by,
            [Param::Wall]
        );
        w.set_variable("turns", "4");
        assert_eq!(w.params().wall, mm(4));
        w.set_variable("slope", "90");
        assert_eq!(w.params().lid, mm(3));
        w.undo();
        assert_eq!(w.params().lid, mm(2));
        // a variable that a parameter uses is not taken away
        w.remove_variable("turns");
        assert!(w.status.is_problem());
        assert_eq!(w.params().wall, mm(4));
    }

    #[test]
    fn a_project_with_a_number_or_an_angle_is_version_seven_and_goes_back_when_they_go() {
        let dir = Folder::new("file");
        let mut w = fresh();
        w.add_variable("depth", "5 mm");
        w.add_variable_kind("turns", "2.5", VarKind::Number);
        w.add_variable_kind("slope", "45", VarKind::Angle);
        let path = dir.0.join("scalars.phoenixproj");
        assert!(w.save_to(&path), "{:?}", w.status);
        let bytes = std::fs::read(&path).unwrap();
        let doc = Document::from_bytes(&bytes, 1 << 24).unwrap();
        assert_eq!(doc.mechanical_version().unwrap(), Some(7));
        // a program that does not know the domain, or only older versions of it, opens it read-only
        assert!(Document::open(&bytes, 1 << 24, &[]).unwrap().read_only);
        // another window reads it as it was saved
        let mut other = fresh();
        assert!(other.open(&path), "{:?}", other.status);
        assert!(!other.read_only);
        assert_eq!(other.mech.vars, w.mech.vars);
        assert_eq!(row(&other, "turns").text, "2.5");
        assert_eq!(row(&other, "slope").text, "45 deg");
        // taking them away writes the project in the version it had before
        other.remove_variable("turns");
        other.remove_variable("slope");
        assert!(!other.status.is_problem(), "{:?}", other.status);
        let again = dir.0.join("lengths.phoenixproj");
        assert!(other.save_to(&again));
        let doc = Document::from_bytes(&std::fs::read(&again).unwrap(), 1 << 24).unwrap();
        assert_eq!(doc.mechanical_version().unwrap(), Some(1));
    }

    #[test]
    fn a_variant_with_a_number_and_an_angle_is_changed_applied_tabled_and_saved() {
        let dir = Folder::new("variants");
        let mut w = fresh();
        w.add_variable_kind("turns", "3", VarKind::Number);
        w.add_variable_kind("slope", "60", VarKind::Angle);
        let mut next = w.mech.clone();
        next.model
            .set_expr(Param::Wall, "1 mm * turns", &w.settings.expr)
            .unwrap();
        next.model
            .set_expr(Param::Lid, "1 mm * (slope / 30 deg)", &w.settings.expr)
            .unwrap();
        w.mech = next;
        w.built = w.rebuild(&w.mech).unwrap();
        w.refresh();
        assert!(w.keep_variant("bold", ""), "{:?}", w.status);
        assert!(w.set_variant_value("bold", "turns", "4"), "{:?}", w.status);
        assert!(w.set_variant_value("bold", "slope", "90"), "{:?}", w.status);
        // a value of another kind than the variable holds is refused
        assert!(!w.set_variant_value("bold", "turns", "3 mm"));
        assert!(w.status.is_problem());
        assert!(!w.set_variant_value("bold", "slope", "turns"));
        assert!(w.status.is_problem());
        let rows = w.variant_rows();
        assert_eq!(rows[0].values, "slope = 90 deg, turns = 4");
        assert!(!rows[0].current && rows[0].missing.is_empty());
        assert!(w.apply_variant("bold"), "{:?}", w.status);
        assert_eq!(w.params().wall, mm(4));
        assert_eq!(w.params().lid, mm(3));
        assert!(w.variant_rows()[0].current);
        // the table writes a number as 4 and an angle as 90 deg, and reads them back
        let table = w.variant_grid_csv();
        assert_eq!(table, "variant,slope,turns\nbold,90 deg,4\n");
        let before = w.mech.clone();
        assert!(w.import_variant_grid(&table), "{:?}", w.status);
        assert_eq!(w.mech, before);
        let edited = "variant,slope,turns\nthick,90,turns + 1\n";
        assert!(w.import_variant_grid(edited), "{:?}", w.status);
        let thick = w.mech.variants.values("thick").unwrap();
        assert_eq!(thick["slope"], angle(90_000_000_000));
        assert_eq!(thick["turns"], number(5_000_000_000));
        // a cell of another kind refuses the whole table
        let before = w.mech.clone();
        for table in [
            "variant,slope\nbad,3 mm\n",
            "variant,turns\nbad,45 deg\n",
            "variant,turns\nbad,true\n",
        ] {
            assert!(!w.import_variant_grid(table), "{table:?}");
            assert_eq!(w.mech, before, "{table:?}");
        }
        // the numbers and angles are saved in a domain of their own, and the text of the lengths
        // is never version 3, so that older programs keep reading and editing it
        let path = dir.0.join("variants.phoenixproj");
        assert!(w.save_to(&path), "{:?}", w.status);
        let doc = Document::from_bytes(&std::fs::read(&path).unwrap(), 1 << 24).unwrap();
        if let Some(first) = doc.get(crate::variants::VARIANTS_DOMAIN) {
            assert!(!first.data.starts_with(b"PHOENIX-CAD-VARIANTS 3"));
            assert!(!first.critical);
        }
        let domain = doc.get(crate::variants::SCALARS_DOMAIN).unwrap();
        assert!(domain.data.starts_with(b"PHOENIX-CAD-VARIANT-SCALARS 1\n"));
        assert!(!domain.critical);
        let mut other = fresh();
        assert!(other.open(&path), "{:?}", other.status);
        assert!(!other.read_only);
        assert_eq!(other.mech.variants, w.mech.variants);
        // an older program that gave a variant of numbers and angles a length of its own is
        // told on opening, and nothing is lost
        let mut older = doc.clone();
        older
            .set(
                crate::variants::VARIANTS_DOMAIN,
                false,
                b"PHOENIX-CAD-VARIANTS 1\nvariant bold\nset depth 1000000\n".to_vec(),
            )
            .unwrap();
        let path = dir.0.join("older.phoenixproj");
        std::fs::write(&path, older.to_bytes()).unwrap();
        let mut told = fresh();
        assert!(told.open(&path), "{:?}", told.status);
        assert_eq!(
            told.status,
            Status::Problem(Msg::VariantsEditedByOlder, Vec::new())
        );
        assert!(!told.read_only);
        assert_eq!(told.mech.variants.values("bold").unwrap().len(), 3);
    }

    #[test]
    fn a_variant_keeps_every_variable_whatever_it_holds() {
        let mut w = fresh();
        w.add_variable("depth", "5 mm");
        w.add_variable_kind("turns", "2", VarKind::Number);
        w.add_variable_kind("slope", "45", VarKind::Angle);
        assert!(w.keep_variant("small", ""));
        let kept = w.mech.variants.values("small").unwrap().clone();
        assert_eq!(kept.len(), 3);
        assert_eq!(kept["depth"], VarValue::Length(mm(5)));
        assert_eq!(kept["turns"], number(2_000_000_000));
        assert_eq!(kept["slope"], angle(45_000_000_000));
        // it can be limited to some of them, and a variable that is not there is refused
        assert!(w.keep_variant("angled", "slope"));
        assert_eq!(w.mech.variants.values("angled").unwrap().len(), 1);
        assert!(!w.keep_variant("bad", "nothing"));
        assert!(w.status.is_problem());
        assert!(w.mech.variants.values("bad").is_err());
    }
}
