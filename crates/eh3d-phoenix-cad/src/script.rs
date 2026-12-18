// =============================================================================
// EH3D-PHOENIX-CAD - crates/eh3d-phoenix-cad/src/script.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
// SPDX-License-Identifier: GPL-3.0-or-later
//! The embedded scripting language of record 0015: a small, optional and sandboxed text that
//! writes nodes of the history.
//!
//! The language is the whole of this file, written for this repository (no outside interpreter,
//! no crate). A script is lines of text:
//!
//! ```text
//! # a comment
//! param wall = 2 mm                          a parameter, as an expression of the language of expressions
//! base = box(0 mm, 0 mm, 0 mm, 40 mm, 30 mm, 10 mm)
//! hole = box(5 mm, 5 mm, -1 mm, 4 mm, 4 mm, 12 mm)
//! body = difference(base, hole)              the nodes it takes come first, then the expression of each parameter
//! repeat 3 as i                              the lines up to `end` run for i = 0, 1 and 2; {i} is the number
//! post{i} = box({i} * 10 mm, 0 mm, 0 mm, wall, wall, 5 mm)
//! end
//! suppress hole                              a feature that is skipped
//! tip body                                   the feature that gives the result
//! ```
//!
//! What a script cannot do is the point of it. It is a function from text to a history and has
//! no operation that reaches outside: no file, no network, no process, no clock, no environment
//! (the code of this file uses none, and a test reads the file to prove it). Every line runs a
//! step that is counted; the size of the text, the number of steps, the depth of the loops and
//! the number of repetitions are settings (`[script]`) and going over one stops the script with
//! `PHOENIX-CAD-075`. A name that is not a name, a word that is not in the language, a node that
//! is not there or an operation with the wrong number of arguments is `PHOENIX-CAD-074`. The same
//! script always gives the same history, node by node, with the same identities.
//!
//! A script only adds nodes. They are checked as any other node when the history is built, so a
//! size that is not positive or a result out of range fails there with its own code. The language
//! is **off** unless the setting `script.enabled` is 1: the programs are fully usable without it.

use std::collections::BTreeMap;

use crate::config::{Config, Settings};
use crate::enclosure::Id;
use crate::featuredag::{FeatureDag, HistorySettings, Op};
use crate::graph::fnv64;
use crate::vars::check_name;
use crate::CadError;

/// The shipped settings of the language live in the file of the settings of the history.
const DEFAULT_CONFIG: &str = crate::featuredag::DEFAULT_HISTORY_CONFIG;

/// The words that are not names of nodes.
const KEYWORDS: [&str; 6] = ["param", "tip", "suppress", "repeat", "end", "as"];

/// The settings of the language, from the section `[script]`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScriptSettings {
    /// Whether scripts run at all. Off in the shipped settings.
    pub enabled: bool,
    /// The most bytes of a script.
    pub max_bytes: usize,
    /// The most lines that run, counting every pass of a loop.
    pub max_steps: u32,
    /// How deep the loops may be nested.
    pub max_depth: u32,
    /// The most passes of one loop.
    pub max_repeat: u32,
}

impl ScriptSettings {
    /// The defaults that ship with the crate (the language is off).
    pub fn defaults() -> ScriptSettings {
        let config = Config::parse(DEFAULT_CONFIG).expect("the shipped settings are valid");
        ScriptSettings::from_config(&config).expect("the shipped settings are complete")
    }

    /// The defaults with the keys of a user file put over them.
    pub fn with_user_config(text: &str) -> Result<ScriptSettings, CadError> {
        let mut config = Config::parse(DEFAULT_CONFIG)?;
        config.overlay(&Config::parse(text)?);
        ScriptSettings::from_config(&config)
    }

    /// Reads the typed settings from a complete configuration.
    pub fn from_config(c: &Config) -> Result<ScriptSettings, CadError> {
        let within = |key: &str, low: u32, high: u32| -> Result<u32, CadError> {
            let value = c.number(key)?;
            if (low..=high).contains(&value) {
                Ok(value)
            } else {
                Err(CadError::Config(format!(
                    "{key} must be from {low} to {high}"
                )))
            }
        };
        Ok(ScriptSettings {
            enabled: within("script.enabled", 0, 1)? == 1,
            max_bytes: within("script.max_bytes", 16, 16 << 20)? as usize,
            max_steps: within("script.max_steps", 1, 10_000_000)?,
            max_depth: within("script.max_depth", 0, 16)?,
            max_repeat: within("script.max_repeat", 1, 1_000_000)?,
        })
    }
}

/// What a script made.
#[derive(Debug, Clone)]
pub struct ScriptRun {
    /// The history the script wrote (not built yet: build it with `rebuild`).
    pub dag: FeatureDag,
    /// The lines that ran, counting every pass of a loop.
    pub steps: u32,
}

/// The refusal of a script when the language is off.
pub fn off() -> CadError {
    CadError::Script("scripts are off: the setting script.enabled is 0".to_owned())
}

fn invalid(line: usize, why: impl std::fmt::Display) -> CadError {
    CadError::Script(format!("line {line}: {why}"))
}

fn too_much(line: usize, why: impl std::fmt::Display) -> CadError {
    CadError::ScriptLimit(format!("line {line}: {why}"))
}

/// One line of the text with its number, or a loop with its body.
#[derive(Debug, Clone)]
enum Stmt {
    Line(usize, String),
    Repeat {
        line: usize,
        count: u32,
        var: String,
        body: Vec<Stmt>,
    },
}

/// Cuts the text into lines and loops. A comment starts at `#`.
fn parse_blocks(text: &str, s: &ScriptSettings) -> Result<Vec<Stmt>, CadError> {
    // the stack holds the loops that are open: (line, count, var, statements so far)
    let mut stack: Vec<(usize, u32, String, Vec<Stmt>)> = Vec::new();
    let mut top: Vec<Stmt> = Vec::new();
    for (i, raw) in text.lines().enumerate() {
        let line = i + 1;
        let code = raw.split('#').next().unwrap_or("").trim();
        if code.is_empty() {
            continue;
        }
        if code.chars().any(char::is_control) {
            return Err(invalid(line, "a control character"));
        }
        let mut words = code.split_whitespace();
        match words.next() {
            Some("repeat") => {
                let count = words.next().and_then(|w| {
                    (!w.is_empty() && w.bytes().all(|b| b.is_ascii_digit()))
                        .then(|| w.parse::<u32>().ok())
                        .flatten()
                });
                let (as_word, var, extra) = (words.next(), words.next(), words.next());
                let (Some(count), Some("as"), Some(var), None) = (count, as_word, var, extra)
                else {
                    return Err(invalid(line, "a loop is written `repeat COUNT as NAME`"));
                };
                check_name(var).map_err(|_| invalid(line, "the name of the loop is not a name"))?;
                if count > s.max_repeat {
                    return Err(too_much(
                        line,
                        format!("a loop of {count} passes, the most is {}", s.max_repeat),
                    ));
                }
                if stack.len() as u32 >= s.max_depth {
                    return Err(too_much(
                        line,
                        format!("loops inside loops go over {}", s.max_depth),
                    ));
                }
                stack.push((line, count, var.to_owned(), std::mem::take(&mut top)));
            }
            Some("end") => {
                if words.next().is_some() {
                    return Err(invalid(line, "`end` stands alone"));
                }
                let Some((open, count, var, outer)) = stack.pop() else {
                    return Err(invalid(line, "`end` with no loop open"));
                };
                let body = std::mem::replace(&mut top, outer);
                top.push(Stmt::Repeat {
                    line: open,
                    count,
                    var,
                    body,
                });
            }
            _ => top.push(Stmt::Line(line, code.to_owned())),
        }
    }
    if let Some((open, ..)) = stack.last() {
        return Err(invalid(*open, "the loop is never closed with `end`"));
    }
    Ok(top)
}

/// Puts the number of every loop in place of `{name}`.
fn substitute(line: usize, text: &str, vars: &[(String, u32)]) -> Result<String, CadError> {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(open) = rest.find('{') {
        out.push_str(&rest[..open]);
        let Some(close) = rest[open..].find('}') else {
            return Err(invalid(line, "a `{` that is never closed"));
        };
        let name = &rest[open + 1..open + close];
        let Some((_, n)) = vars.iter().rev().find(|(v, _)| v == name) else {
            return Err(invalid(line, "a `{}` that names no loop"));
        };
        out.push_str(&n.to_string());
        rest = &rest[open + close + 1..];
    }
    if rest.contains('}') {
        return Err(invalid(line, "a `}` with no `{`"));
    }
    out.push_str(rest);
    Ok(out)
}

/// The arguments of a call, cut at the commas that are not inside parentheses.
fn split_args(line: usize, text: &str) -> Result<Vec<String>, CadError> {
    let mut parts = Vec::new();
    let (mut depth, mut start) = (0i32, 0usize);
    for (i, c) in text.char_indices() {
        match c {
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth < 0 {
                    return Err(invalid(line, "a `)` with no `(`"));
                }
            }
            ',' if depth == 0 => {
                parts.push(text[start..i].trim().to_owned());
                start = i + 1;
            }
            _ => {}
        }
    }
    if depth != 0 {
        return Err(invalid(line, "a `(` that is never closed"));
    }
    let last = text[start..].trim();
    if !(last.is_empty() && parts.is_empty()) {
        parts.push(last.to_owned());
    }
    if parts.iter().any(String::is_empty) {
        return Err(invalid(line, "an empty argument"));
    }
    Ok(parts)
}

/// The identity of a node: it follows from the name alone, so the same script gives the same ids.
fn id_of(name: &str, number: usize) -> Id {
    let mut parts = vec![name.len() as u64];
    for chunk in name.as_bytes().chunks(8) {
        let mut b = [0u8; 8];
        b[..chunk.len()].copy_from_slice(chunk);
        parts.push(u64::from_le_bytes(b));
    }
    Id::from_parts(1_700_000_000_000, (number & 0xfff) as u16, fnv64(&parts))
        .expect("a fixed time is in range")
}

struct Machine<'a> {
    settings: &'a ScriptSettings,
    cfg: &'a Settings,
    dag: FeatureDag,
    ids: BTreeMap<String, (Id, bool)>,
    tip: Option<Id>,
    steps: u32,
}

impl Machine<'_> {
    fn define(&mut self, line: usize, name: &str) -> Result<Id, CadError> {
        check_name(name).map_err(|_| invalid(line, "that is not a name"))?;
        if KEYWORDS.contains(&name) {
            return Err(invalid(line, "that word belongs to the language"));
        }
        if self.ids.contains_key(name) {
            return Err(invalid(line, "that name is already taken"));
        }
        Ok(id_of(name, self.ids.len()))
    }

    fn feature_named(&self, line: usize, name: &str) -> Result<Id, CadError> {
        match self.ids.get(name) {
            Some((id, true)) => Ok(*id),
            Some((_, false)) => Err(invalid(line, "that is a parameter, not a feature")),
            None => Err(invalid(line, "that node is not there yet")),
        }
    }

    fn run_line(&mut self, line: usize, text: &str) -> Result<(), CadError> {
        self.steps += 1;
        if self.steps > self.settings.max_steps {
            return Err(too_much(
                line,
                format!("more than {} steps", self.settings.max_steps),
            ));
        }
        let (head, rest) = match text.split_once(char::is_whitespace) {
            Some((h, r)) => (h, r.trim()),
            None => (text, ""),
        };
        match head {
            "param" => {
                let (name, expr) = rest.split_once('=').ok_or_else(|| {
                    invalid(line, "a parameter is written `param NAME = EXPRESSION`")
                })?;
                let name = name.trim();
                let id = self.define(line, name)?;
                self.dag
                    .add_parameter(id, name, expr.trim(), self.cfg)
                    .map_err(|e| invalid(line, e))?;
                self.ids.insert(name.to_owned(), (id, false));
            }
            "tip" => {
                let id = self.feature_named(line, rest)?;
                self.tip = Some(id);
            }
            "suppress" => {
                let id = self.feature_named(line, rest)?;
                self.dag
                    .set_suppressed(id, true, self.cfg)
                    .map_err(|e| invalid(line, e))?;
            }
            _ => {
                let (name, call) = text
                    .split_once('=')
                    .ok_or_else(|| invalid(line, "a word that is not in the language"))?;
                let name = name.trim();
                let call = call.trim();
                let (op_name, args) = call
                    .split_once('(')
                    .and_then(|(o, a)| a.strip_suffix(')').map(|a| (o.trim(), a)))
                    .ok_or_else(|| {
                        invalid(
                            line,
                            "an operation is written `NAME = operation(arguments)`",
                        )
                    })?;
                let op = Op::from_name(op_name)
                    .ok_or_else(|| invalid(line, "that operation does not exist"))?;
                let args = split_args(line, args)?;
                let (takes, keys) = (op.inputs(), op.keys());
                if args.len() != takes + keys.len() {
                    return Err(invalid(
                        line,
                        format!(
                            "{op_name} takes {takes} node(s) and {} value(s), {} given",
                            keys.len(),
                            args.len()
                        ),
                    ));
                }
                let mut inputs = Vec::with_capacity(takes);
                for a in &args[..takes] {
                    inputs.push(self.feature_named(line, a)?);
                }
                let params: Vec<(&str, &str)> = keys
                    .iter()
                    .zip(&args[takes..])
                    .map(|(k, v)| (*k, v.as_str()))
                    .collect();
                let id = self.define(line, name)?;
                self.dag
                    .add_feature(id, name, op, &inputs, &params, self.cfg)
                    .map_err(|e| invalid(line, e))?;
                self.ids.insert(name.to_owned(), (id, true));
            }
        }
        Ok(())
    }

    fn run(&mut self, block: &[Stmt], vars: &mut Vec<(String, u32)>) -> Result<(), CadError> {
        for stmt in block {
            match stmt {
                Stmt::Line(line, text) => {
                    let text = substitute(*line, text, vars)?;
                    self.run_line(*line, &text)?;
                }
                Stmt::Repeat {
                    line,
                    count,
                    var,
                    body,
                } => {
                    for n in 0..*count {
                        self.steps += 1;
                        if self.steps > self.settings.max_steps {
                            return Err(too_much(
                                *line,
                                format!("more than {} steps", self.settings.max_steps),
                            ));
                        }
                        vars.push((var.clone(), n));
                        let result = self.run(body, vars);
                        vars.pop();
                        result?;
                    }
                }
            }
        }
        Ok(())
    }
}

/// Runs a script and returns the history it wrote. Nothing is built: the nodes are only added
/// (each one checked as the history checks every edit), so a node that cannot be built fails when
/// the history is built, with its own code.
///
/// The language is off unless `settings.enabled`; then nothing runs (`PHOENIX-CAD-074`).
pub fn run_script(
    text: &str,
    settings: &ScriptSettings,
    history: HistorySettings,
    cfg: &Settings,
) -> Result<ScriptRun, CadError> {
    if !settings.enabled {
        return Err(off());
    }
    if text.len() > settings.max_bytes {
        return Err(CadError::ScriptLimit(format!(
            "the script has {} bytes, the most is {}",
            text.len(),
            settings.max_bytes
        )));
    }
    let blocks = parse_blocks(text, settings)?;
    let mut machine = Machine {
        settings,
        cfg,
        dag: FeatureDag::new(history),
        ids: BTreeMap::new(),
        tip: None,
        steps: 0,
    };
    machine.run(&blocks, &mut Vec::new())?;
    if let Some(tip) = machine.tip {
        machine
            .dag
            .set_tip(Some(tip), cfg)
            .map_err(|e| invalid(0, e))?;
    }
    Ok(ScriptRun {
        dag: machine.dag,
        steps: machine.steps,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::featuredag::BuildState;

    fn on() -> ScriptSettings {
        ScriptSettings {
            enabled: true,
            ..ScriptSettings::defaults()
        }
    }

    fn run(text: &str) -> Result<ScriptRun, CadError> {
        run_script(
            text,
            &on(),
            HistorySettings::defaults(),
            &Settings::defaults(),
        )
    }

    const BLOCK: &str = "# a block with a hole\n\
        param wall = 2 mm\n\
        base = box(0 mm, 0 mm, 0 mm, 40 mm, 30 mm, 10 mm)\n\
        hole = box(5 mm, 5 mm, -1 mm, 4 mm, 4 mm, 12 mm)\n\
        body = difference(base, hole)\n\
        tip body\n";

    #[test]
    fn the_language_is_off_in_the_shipped_settings() {
        assert!(!ScriptSettings::defaults().enabled);
        let err = run_script(
            BLOCK,
            &ScriptSettings::defaults(),
            HistorySettings::defaults(),
            &Settings::defaults(),
        )
        .unwrap_err();
        assert_eq!(err.code(), "PHOENIX-CAD-074");
        assert!(err.to_string().contains("script.enabled"), "{err}");
        let user = ScriptSettings::with_user_config("[script]\nenabled = 1\n").unwrap();
        assert!(user.enabled);
    }

    #[test]
    fn a_script_writes_a_history_that_builds_to_the_exact_solid() {
        let made = run(BLOCK).unwrap();
        let mut dag = made.dag;
        assert_eq!(dag.len(), 4);
        let rebuild = dag.rebuild(&Settings::defaults()).unwrap();
        assert!(rebuild.is_clean());
        // 40 x 30 x 10 mm less 4 x 4 x 10 mm
        let volume = dag.result().unwrap().volume_nm3() / 1_000_000_000_000_000_000;
        assert_eq!(volume, 12_000 - 160);
        assert_eq!(made.steps, 5);
    }

    #[test]
    fn the_same_script_gives_the_same_history_byte_for_byte() {
        let (a, b) = (run(BLOCK).unwrap().dag, run(BLOCK).unwrap().dag);
        assert_eq!(a.to_bytes(), b.to_bytes());
        // and it is a history that the file reads back
        let back = FeatureDag::from_bytes(
            &a.to_bytes(),
            HistorySettings::defaults(),
            &Settings::defaults(),
        )
        .unwrap();
        assert_eq!(back.to_bytes(), a.to_bytes());
    }

    #[test]
    fn a_loop_repeats_its_lines_with_the_number_in_the_names_and_the_values() {
        let text = "param pitch = 12 mm\n\
            row0 = box(0 mm, 0 mm, 0 mm, 5 mm, 5 mm, 5 mm)\n\
            repeat 3 as i\n\
            post{i} = box({i} * pitch, 10 mm, 0 mm, 5 mm, 5 mm, 5 mm)\n\
            end\n\
            all = union(post0, post1)\n\
            more = union(all, post2)\n\
            tip more\n";
        let mut dag = run(text).unwrap().dag;
        assert!(dag.rebuild(&Settings::defaults()).unwrap().is_clean());
        assert_eq!(
            dag.result().unwrap().volume_nm3() / 1_000_000_000_000_000_000,
            375
        );
        let nested = "repeat 2 as i\n\
            repeat 2 as j\n\
            b{i}{j} = box({i} * 20 mm, {j} * 20 mm, 0 mm, 5 mm, 5 mm, 5 mm)\n\
            end\n\
            end\n";
        let made = run(nested).unwrap();
        assert_eq!(made.dag.len(), 4);
        // the lines of the loops are counted: 2 outer passes, each 1 inner loop of 2 passes with a line
        assert_eq!(made.steps, 2 + 2 * 2 + 4);
    }

    #[test]
    fn a_node_that_cannot_be_built_fails_when_the_history_is_built_with_its_own_code() {
        let mut dag = run("flat = box(0 mm, 0 mm, 0 mm, 0 mm, 5 mm, 5 mm)\n")
            .unwrap()
            .dag;
        let rebuild = dag.rebuild(&Settings::defaults()).unwrap();
        assert_eq!(rebuild.failed(), 1);
        assert_eq!(rebuild.reports[0].state, BuildState::Failed);
        assert_eq!(rebuild.reports[0].code, Some("PHOENIX-CAD-052"));
    }

    #[test]
    fn turn_and_thread_are_in_the_language_like_any_operation() {
        let text = "block = box(0 mm, 0 mm, 0 mm, 20 mm, 20 mm, 20 mm)\n\
            tilted = turn(block, 2, 30 deg, 10 mm, 10 mm, 0 mm)\n\
            rod = thread(2, 0 mm, 0 mm, 0 mm, 6 mm, 1 mm, 5 mm)\n\
            tip tilted\n";
        let mut dag = run(text).unwrap().dag;
        assert!(dag.rebuild(&Settings::defaults()).unwrap().is_clean());
        assert!(dag.skew(dag.result_id().unwrap()).is_some());
    }

    #[test]
    fn what_is_not_in_the_language_is_refused_with_the_line() {
        for (text, needle) in [
            ("open(\"/etc/passwd\")\n", "line 1"),
            ("x = read_file(1)\n", "does not exist"),
            ("x = box(1 mm)\n", "takes 0 node(s) and 6 value(s), 1 given"),
            ("x = union(a, b)\n", "not there yet"),
            ("param tip = 3 mm\n", "belongs to the language"),
            ("param a = 1 mm\nparam a = 2 mm\n", "already taken"),
            (
                "param a = 1 mm\nx = move(a, 0 mm, 0 mm, 0 mm)\n",
                "a parameter, not a feature",
            ),
            ("import os\n", "not in the language"),
            (
                "x = box(0 mm, 0 mm, 0 mm, 1 mm, 1 mm, 1 mm\n",
                "an operation is written",
            ),
            (
                "repeat 2 as i\nx{i} = box(0 mm, 0 mm, 0 mm, 1 mm, 1 mm, 1 mm)\n",
                "never closed",
            ),
            ("end\n", "no loop open"),
            ("repeat 2 i\nend\n", "repeat COUNT as NAME"),
            ("repeat two as i\nend\n", "repeat COUNT as NAME"),
            (
                "x{k} = box(0 mm, 0 mm, 0 mm, 1 mm, 1 mm, 1 mm)\n",
                "names no loop",
            ),
            (
                "x = box(0 mm, , 0 mm, 1 mm, 1 mm, 1 mm)\n",
                "an empty argument",
            ),
            ("tip nothing\n", "not there yet"),
            (
                "1x = box(0 mm, 0 mm, 0 mm, 1 mm, 1 mm, 1 mm)\n",
                "not a name",
            ),
            ("param a = 1 +\n", "line 1"),
        ] {
            let err = run(text).unwrap_err();
            assert_eq!(err.code(), "PHOENIX-CAD-074", "{text}: {err}");
            assert!(err.to_string().contains(needle), "{text}: {err}");
        }
    }

    #[test]
    fn the_limits_stop_a_script_that_asks_for_too_much() {
        let tight = |f: &dyn Fn(&mut ScriptSettings)| {
            let mut s = on();
            f(&mut s);
            s
        };
        let go = |text: &str, s: &ScriptSettings| {
            run_script(text, s, HistorySettings::defaults(), &Settings::defaults())
        };
        let body = "x{i} = box(0 mm, 0 mm, 0 mm, 1 mm, 1 mm, 1 mm)\n";
        // too many passes in one loop
        let err = go(
            &format!("repeat 11 as i\n{body}end\n"),
            &tight(&|s| s.max_repeat = 10),
        )
        .unwrap_err();
        assert_eq!(err.code(), "PHOENIX-CAD-075");
        // too many steps in all
        let err = go(
            &format!("repeat 10 as i\n{body}end\n"),
            &tight(&|s| s.max_steps = 8),
        )
        .unwrap_err();
        assert_eq!(err.code(), "PHOENIX-CAD-075");
        assert!(err.to_string().contains("more than 8 steps"), "{err}");
        // loops too deep
        let deep = "repeat 1 as i\nrepeat 1 as j\nrepeat 1 as k\nend\nend\nend\n";
        assert_eq!(
            go(deep, &tight(&|s| s.max_depth = 2)).unwrap_err().code(),
            "PHOENIX-CAD-075"
        );
        assert!(go(deep, &tight(&|s| s.max_depth = 3)).is_ok());
        // a text that is too large
        let err = go(&"# padding\n".repeat(100), &tight(&|s| s.max_bytes = 100)).unwrap_err();
        assert_eq!(err.code(), "PHOENIX-CAD-075");
        // the loop that asks for a million boxes is stopped by the steps, not by the memory
        let err = go(&format!("repeat 1000000 as i\n{body}end\n"), &on()).unwrap_err();
        assert_eq!(err.code(), "PHOENIX-CAD-075");
    }

    #[test]
    fn the_settings_are_read_and_checked() {
        let s = ScriptSettings::with_user_config(
            "[script]\nenabled = 1\nmax_steps = 50\nmax_depth = 1\nmax_repeat = 7\nmax_bytes = 4096\n",
        )
        .unwrap();
        assert_eq!(
            s,
            ScriptSettings {
                enabled: true,
                max_bytes: 4096,
                max_steps: 50,
                max_depth: 1,
                max_repeat: 7
            }
        );
        for bad in [
            "enabled = 2",
            "max_steps = 0",
            "max_depth = 17",
            "max_bytes = 3",
        ] {
            assert!(
                ScriptSettings::with_user_config(&format!("[script]\n{bad}\n")).is_err(),
                "{bad}"
            );
        }
    }

    #[test]
    fn the_code_of_the_language_reaches_nothing_outside() {
        // the part of this file that is not a test must not use the file system, the network,
        // processes, the environment or the clock
        let source = include_str!("script.rs");
        let code = source.split("#[cfg(test)]").next().unwrap();
        for word in [
            "std::fs",
            "std::net",
            "std::process",
            "std::env",
            "std::time",
            "SystemTime",
            "Instant",
            "std::thread",
            "unsafe",
            "include_bytes",
        ] {
            assert!(!code.contains(word), "{word}");
        }
    }
}
