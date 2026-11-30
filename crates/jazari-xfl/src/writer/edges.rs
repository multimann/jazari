//! Edge path strings (`Edge@edges`), the inverse of `reader::edges`.
//!
//! Commands: `!x y` (move), `|x y` (line) and `[cx cy x y` (quadratic
//! curve), single spaces between numbers and nothing between commands. A
//! path that does not start with a move gets `!0 0` first, which is where
//! the reader starts such a path anyway. The writer never uses `/`, `S` or
//! `cubics`.
//!
//! Numbers are twips: whole values as decimals, others as `#` signed 24.8
//! fixed point (`#FFFF38.40` is −199.75), rounded to 1/256 twip.

use std::fmt::Write as _;

use crate::model::{PathCmd, Pt};

/// Edge numbers must stay below this many twips in magnitude: the 24.8
/// fixed-point format holds a signed 24-bit integer part.
pub(crate) const LIMIT: f64 = 8_388_608.0; // 2^23

/// Why a number cannot be written.
pub(crate) fn number_problem(v: f64) -> Option<String> {
    if !v.is_finite() {
        Some(format!("an edge coordinate is not a number ({v})"))
    } else if v.abs() >= LIMIT {
        Some(format!(
            "an edge coordinate ({} px) is too far from the origin",
            v / 20.0
        ))
    } else {
        None
    }
}

/// Appends one edge number. The caller has checked it with
/// [`number_problem`].
fn push_number(out: &mut String, v: f64) {
    if v.fract() == 0.0 {
        // |v| < 2^23, so the cast is exact.
        let _ = write!(out, "{}", v as i64);
        return;
    }
    // |v| < 2^23, so |v × 256| < 2^31 fits an i32.
    let f = (v * 256.0).round() as i32;
    let int = ((f >> 8) as u32) & 0xFF_FFFF;
    let _ = write!(out, "#{:06X}.{:02X}", int, f & 0xFF);
}

fn push_point(out: &mut String, p: Pt) {
    push_number(out, p.x);
    out.push(' ');
    push_number(out, p.y);
}

/// The `edges` attribute of a path, or the first number that cannot be
/// written.
pub(crate) fn edge_string(path: &[PathCmd]) -> Result<String, String> {
    for cmd in path {
        let coords = match *cmd {
            PathCmd::MoveTo(p) | PathCmd::LineTo(p) => [p.x, p.y, 0.0, 0.0],
            PathCmd::QuadTo(c, p) => [c.x, c.y, p.x, p.y],
        };
        if let Some(problem) = coords.into_iter().find_map(number_problem) {
            return Err(problem);
        }
    }
    let mut out = String::with_capacity(path.len() * 12);
    if !matches!(path.first(), None | Some(PathCmd::MoveTo(_))) {
        out.push_str("!0 0");
    }
    for cmd in path {
        match *cmd {
            PathCmd::MoveTo(p) => {
                out.push('!');
                push_point(&mut out, p);
            }
            PathCmd::LineTo(p) => {
                out.push('|');
                push_point(&mut out, p);
            }
            PathCmd::QuadTo(c, p) => {
                out.push('[');
                push_point(&mut out, c);
                out.push(' ');
                push_point(&mut out, p);
            }
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reader::edges::{edge_number, parse_edges};

    fn number(v: f64) -> String {
        let mut s = String::new();
        push_number(&mut s, v);
        s
    }

    #[test]
    fn numbers_are_decimal_or_fixed_point() {
        assert_eq!(number(0.0), "0");
        assert_eq!(number(-0.0), "0");
        assert_eq!(number(2000.0), "2000");
        assert_eq!(number(-35.0), "-35");
        assert_eq!(number(-199.75), "#FFFF38.40");
        assert_eq!(number(0.5), "#000000.80");
        assert_eq!(number(-0.5), "#FFFFFF.80");
        assert_eq!(number(1000.5), "#0003E8.80");
        for v in [
            0.0,
            2000.0,
            -199.75,
            0.5,
            -0.5,
            1000.5,
            8_388_607.5,
            -8_388_607.75,
        ] {
            assert_eq!(edge_number(&number(v)), Some(v), "{v}");
        }
        // Other fractions are rounded to 1/256 twip.
        assert_eq!(edge_number(&number(0.3)), Some(77.0 / 256.0));
    }

    #[test]
    fn out_of_range_numbers_are_refused() {
        assert!(number_problem(8_388_607.0).is_none());
        assert!(number_problem(8_388_608.0).is_some());
        assert!(number_problem(-8_388_608.0).is_some());
        assert!(number_problem(f64::NAN).is_some());
        let path = [
            PathCmd::MoveTo(Pt::new(0.0, 0.0)),
            PathCmd::QuadTo(Pt::new(1e9, 0.0), Pt::new(1.0, 1.0)),
        ];
        assert!(edge_string(&path).is_err());
    }

    #[test]
    fn paths_round_trip_through_the_reader() {
        let path = vec![
            PathCmd::MoveTo(Pt::new(0.0, -10.0)),
            PathCmd::LineTo(Pt::new(2000.0, 0.0)),
            PathCmd::LineTo(Pt::new(2000.0, 1000.5)),
            PathCmd::QuadTo(Pt::new(1000.0, 2000.25), Pt::new(-199.75, 1000.0)),
            PathCmd::LineTo(Pt::new(0.0, -10.0)),
            PathCmd::MoveTo(Pt::new(5.0, 5.0)),
            PathCmd::QuadTo(Pt::new(-0.5, 7.0), Pt::new(6.0, 6.0)),
        ];
        let s = edge_string(&path).unwrap();
        assert_eq!(
            s,
            "!0 -10|2000 0|2000 #0003E8.80[1000 #0007D0.40 #FFFF38.40 1000|0 -10!5 5[#FFFFFF.80 7 6 6"
        );
        assert_eq!(parse_edges(&s).unwrap(), path);
        assert_eq!(edge_string(&[]).unwrap(), "");
    }

    #[test]
    fn a_path_without_a_move_starts_at_the_origin() {
        let path = [PathCmd::LineTo(Pt::new(10.0, 0.0))];
        let s = edge_string(&path).unwrap();
        assert_eq!(s, "!0 0|10 0");
        assert_eq!(
            parse_edges(&s).unwrap(),
            vec![
                PathCmd::MoveTo(Pt::ORIGIN),
                PathCmd::LineTo(Pt::new(10.0, 0.0))
            ]
        );
    }
}
