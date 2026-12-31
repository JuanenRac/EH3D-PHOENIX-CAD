// =============================================================================
// EH3D-PHOENIX-CAD - crates/eh3d-phoenix-cad/src/tolstack.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
// SPDX-License-Identifier: GPL-3.0-or-later
//! The stack of tolerances of a chain of dimensions: the gap a chain of parts leaves, in the worst
//! case and as a statistical estimate.
//!
//! A chain is a list of links; each link is a dimension with its nominal size, a direction (`+`
//! when it makes the gap larger, `-` when it makes it smaller) and its tolerance, written as one
//! number (symmetric: `+-`), as an upper and a lower deviation, or as a class of ISO 286 (`H7`,
//! `g6`) read from the table of [`crate::iso286`] (which says whether it is verified).
//!
//! * the **worst case** adds every deviation in the direction that hurts: the gap lies between
//!   the nominal plus the sum of the lowest contributions and the nominal plus the sum of the
//!   highest;
//! * the **statistical** estimate takes the middle of each tolerance zone as the mean of its link
//!   and a zone of half width `t` as three times the standard deviation, so the half width of the
//!   gap is the square root of the sum of the squares of the half widths (root sum square). It
//!   holds only when the links vary independently and about their middles, which is a choice of
//!   the designer and not a property of the chain.
//!
//! Each link has a share: its half width over the sum of all of them, which is where the tolerance
//! of the chain comes from.

use crate::iso286::{self, Class, Table};

/// The most links of a chain.
pub const MAX_LINKS: usize = 1000;

/// One dimension of the chain, in millimetres.
#[derive(Debug, Clone, PartialEq)]
pub struct Link {
    /// The name (the text of the link when it has none of its own).
    pub name: String,
    /// `1.0` when the link makes the gap larger and `-1.0` when it makes it smaller.
    pub sign: f64,
    /// The nominal size, above zero.
    pub nominal: f64,
    /// The upper deviation from the nominal size.
    pub upper: f64,
    /// The lower deviation from the nominal size (not above the upper one).
    pub lower: f64,
}

/// What a chain gives.
#[derive(Debug, Clone, PartialEq)]
pub struct Stack {
    /// The gap of the nominal sizes.
    pub nominal: f64,
    /// The smallest gap of the worst case.
    pub worst_min: f64,
    /// The largest gap of the worst case.
    pub worst_max: f64,
    /// The middle of the statistical estimate.
    pub rss_mean: f64,
    /// The half width of the statistical estimate.
    pub rss_half: f64,
    /// The share of each link in the worst case, in percent, in the order of the chain.
    pub shares: Vec<(String, f64)>,
}

/// Reads a link: `[NAME=][+|-]NOMINAL[:TOL | :UPPER:LOWER | :CLASS]`, in millimetres.
pub fn parse_link(text: &str, table: &Table) -> Result<Link, String> {
    let bad = |why: &str| format!("{text}: {why}");
    let (name, body) = match text.split_once('=') {
        Some((n, b)) if !n.trim().is_empty() => (n.trim().to_owned(), b.trim()),
        _ => (text.trim().to_owned(), text.trim()),
    };
    let mut parts = body.split(':');
    let first = parts.next().unwrap_or("");
    let (sign, number) = match first.strip_prefix('-') {
        Some(rest) => (-1.0, rest),
        None => (1.0, first.strip_prefix('+').unwrap_or(first)),
    };
    let nominal: f64 = number
        .trim()
        .parse()
        .map_err(|_| bad("the nominal size is not a number"))?;
    if !(nominal.is_finite() && nominal > 0.0 && nominal < 1.0e6) {
        return Err(bad("the nominal size must be above zero and under 1000 m"));
    }
    let rest: Vec<&str> = parts.collect();
    let number = |s: &str| -> Result<f64, String> {
        let v: f64 = s
            .trim()
            .parse()
            .map_err(|_| bad("a tolerance is not a number"))?;
        if v.is_finite() && v.abs() < 1.0e6 {
            Ok(v)
        } else {
            Err(bad("a tolerance is not valid"))
        }
    };
    let (upper, lower) = match rest.as_slice() {
        [] => (0.0, 0.0),
        [one]
            if one
                .trim()
                .chars()
                .next()
                .is_some_and(|c| c.is_ascii_alphabetic()) =>
        {
            let class = Class::parse(one.trim()).map_err(|e| bad(&e))?;
            let l = iso286::limits(table, nominal, &class).map_err(|e| bad(&e))?;
            (l.upper_dev_nm as f64 / 1.0e6, l.lower_dev_nm as f64 / 1.0e6)
        }
        [one] => {
            if one.trim().starts_with('-') {
                return Err(bad(
                    "one deviation is plus and minus: write it without the sign, or give both",
                ));
            }
            let t = number(one)?.abs();
            (t, -t)
        }
        [up, low] => (number(up)?, number(low)?),
        _ => return Err(bad("a link has at most a nominal size and two deviations")),
    };
    if upper < lower {
        return Err(bad("the upper deviation is below the lower one"));
    }
    Ok(Link {
        name,
        sign,
        nominal,
        upper,
        lower,
    })
}

/// Whether the gap of a chain stays within what is required of it (a side with no requirement is
/// free): in the worst case, and in the statistical estimate.
pub fn meets(s: &Stack, min: Option<f64>, max: Option<f64>) -> (bool, bool) {
    // a micrometre of a millimetre is the rounding of the sums, not a failure
    const SLACK: f64 = 1.0e-9;
    let within = |lo: f64, hi: f64| {
        min.is_none_or(|m| lo >= m - SLACK) && max.is_none_or(|m| hi <= m + SLACK)
    };
    (
        within(s.worst_min, s.worst_max),
        within(s.rss_mean - s.rss_half, s.rss_mean + s.rss_half),
    )
}

/// The gap a chain gives.
pub fn stack(links: &[Link]) -> Result<Stack, String> {
    if links.is_empty() || links.len() > MAX_LINKS {
        return Err(format!("a chain has from 1 to {MAX_LINKS} links"));
    }
    let mut nominal = 0.0;
    let (mut lo, mut hi, mut mean, mut squares) = (0.0, 0.0, 0.0, 0.0);
    let mut halves = Vec::with_capacity(links.len());
    for l in links {
        nominal += l.sign * l.nominal;
        // a link that is taken away turns its deviations round
        let (low, high) = if l.sign > 0.0 {
            (l.lower, l.upper)
        } else {
            (-l.upper, -l.lower)
        };
        lo += low;
        hi += high;
        mean += (low + high) / 2.0;
        let half = (l.upper - l.lower) / 2.0;
        squares += half * half;
        halves.push(half);
    }
    let total: f64 = halves.iter().sum();
    let shares = links
        .iter()
        .zip(&halves)
        .map(|(l, h)| {
            (
                l.name.clone(),
                if total > 0.0 { 100.0 * h / total } else { 0.0 },
            )
        })
        .collect();
    Ok(Stack {
        nominal,
        worst_min: nominal + lo,
        worst_max: nominal + hi,
        rss_mean: nominal + mean,
        rss_half: squares.sqrt(),
        shares,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn link(text: &str) -> Link {
        parse_link(text, &Table::shipped()).unwrap()
    }

    #[test]
    fn a_link_is_read_in_its_three_forms() {
        let a = link("+50:0.1");
        assert_eq!(
            (a.sign, a.nominal, a.upper, a.lower),
            (1.0, 50.0, 0.1, -0.1)
        );
        let b = link("-20:+0.05:-0.02");
        assert_eq!(
            (b.sign, b.nominal, b.upper, b.lower),
            (-1.0, 20.0, 0.05, -0.02)
        );
        let c = link("shaft=+25:g6");
        assert_eq!(c.name, "shaft");
        assert!(c.upper < 0.0 && c.lower < c.upper, "{c:?}");
        let d = link("30");
        assert_eq!((d.upper, d.lower), (0.0, 0.0));
        let h = link("+25:H7");
        assert_eq!(h.lower, 0.0);
        assert!(h.upper > 0.0);
    }

    #[test]
    fn the_worst_case_adds_the_deviations_and_the_estimate_adds_their_squares() {
        // a gap of 100 - 40 - 59 = 1 mm
        let chain = [link("+100:0.1"), link("-40:0.05"), link("-59:0.05")];
        let s = stack(&chain).unwrap();
        assert!((s.nominal - 1.0).abs() < 1.0e-12);
        assert!((s.worst_min - 0.8).abs() < 1.0e-9, "{}", s.worst_min);
        assert!((s.worst_max - 1.2).abs() < 1.0e-9);
        assert!((s.rss_mean - 1.0).abs() < 1.0e-9);
        let want = (0.1f64 * 0.1 + 0.05 * 0.05 + 0.05 * 0.05).sqrt();
        assert!((s.rss_half - want).abs() < 1.0e-12);
        assert!(s.rss_half < 0.2);
        let sum: f64 = s.shares.iter().map(|x| x.1).sum();
        assert!((sum - 100.0).abs() < 1.0e-9);
        assert!((s.shares[0].1 - 50.0).abs() < 1.0e-9);
    }

    #[test]
    fn an_uneven_zone_moves_the_middle_and_a_link_taken_away_turns_it_round() {
        // +10 with +0.3/+0.1 and -4 with +0.1/0
        let chain = [link("+10:+0.3:+0.1"), link("-4:+0.1:0")];
        let s = stack(&chain).unwrap();
        assert!((s.nominal - 6.0).abs() < 1.0e-12);
        // the first adds 0.1..0.3 and the second (taken away) adds -0.1..0
        assert!(
            (s.worst_min - (6.0 + 0.1 - 0.1)).abs() < 1.0e-9,
            "{}",
            s.worst_min
        );
        assert!((s.worst_max - (6.0 + 0.3 + 0.0)).abs() < 1.0e-9);
        assert!((s.rss_mean - (6.0 + 0.2 - 0.05)).abs() < 1.0e-9);
    }

    #[test]
    fn a_requirement_is_met_in_the_worst_case_in_the_estimate_or_not_at_all() {
        let s = stack(&[link("+100:0.1"), link("-40:0.05"), link("-59:0.05")]).unwrap();
        // the worst case runs from 0.8 to 1.2 and the estimate is within 1 +- 0.123
        assert_eq!(meets(&s, None, None), (true, true));
        assert_eq!(meets(&s, Some(0.8), Some(1.2)), (true, true));
        assert_eq!(meets(&s, Some(0.85), None), (false, true));
        assert_eq!(meets(&s, None, Some(1.15)), (false, true));
        assert_eq!(meets(&s, Some(0.95), Some(1.05)), (false, false));
    }

    #[test]
    fn what_is_not_a_link_is_refused() {
        let t = Table::shipped();
        for bad in [
            "",
            "abc",
            "-0",
            "+10:x",
            "+10:0.1:0.2",
            "+10:0.1:-0.1:5",
            "+10:Z9",
            "+inf",
            "+10:nan",
        ] {
            assert!(parse_link(bad, &t).is_err(), "{bad}");
        }
        assert!(stack(&[]).is_err());
        let many = vec![link("5"); MAX_LINKS + 1];
        assert!(stack(&many).is_err());
    }

    #[test]
    fn a_chain_without_tolerance_has_no_shares_and_no_spread() {
        let s = stack(&[link("+10"), link("-4")]).unwrap();
        assert_eq!((s.worst_min, s.worst_max, s.rss_half), (6.0, 6.0, 0.0));
        assert!(s.shares.iter().all(|x| x.1 == 0.0));
    }
}
