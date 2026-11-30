//! `--draw`: a list of edits run once the startup document's first stage
//! build is shown, through the same [`Workspace::apply`] as the tools, so
//! the editor can be checked and screenshotted without a mouse.
//!
//! Operations are separated by `;`; coordinates are stage pixels:
//!
//! ```text
//! rect:x,y,w,h   oval:x,y,w,h   line:x1,y1,x2,y2   pencil:x1,y1,x2,y2,...
//! stroke:rrggbb|none[,weight]   fill:rrggbb|none
//! select:x,y   move:dx,dy   delete   deselect   undo   redo   save:path
//! ```
//!
//! [`Workspace::apply`]: crate::workspace::Workspace::apply

use std::path::PathBuf;

use jazari_xfl::model::{Pt, Rect, Rgba};

use crate::cli::ArgError;

/// The flag the operations come from, for error messages.
const FLAG: &str = "--draw";

/// One operation of `--draw`.
#[derive(Debug, Clone, PartialEq)]
pub enum DrawOp {
    /// The Rectangle tool over this box.
    Rect(Rect),
    /// The Oval tool over this box.
    Oval(Rect),
    /// The Line tool between two points.
    Line(Pt, Pt),
    /// The Pencil tool through these points.
    Pencil(Vec<Pt>),
    /// Sets the stroke colour (`None`: no stroke) and, if given, weight.
    Stroke(Option<Rgba>, Option<f64>),
    /// Sets the fill colour (`None`: no fill).
    Fill(Option<Rgba>),
    /// A Selection-tool click at a point.
    Select(Pt),
    /// Moves the selection.
    Move(f64, f64),
    /// Deletes the selection.
    Delete,
    /// Selects nothing.
    Deselect,
    /// Edit › Undo.
    Undo,
    /// Edit › Redo.
    Redo,
    /// Saves the document to this path (`.fla`, or `.xfl` for a folder).
    Save(PathBuf),
}

/// Parses a `--draw` value.
pub fn parse_list(s: &str) -> Result<Vec<DrawOp>, ArgError> {
    s.split(';')
        .map(str::trim)
        .filter(|op| !op.is_empty())
        .map(parse_op)
        .collect()
}

fn parse_op(op: &str) -> Result<DrawOp, ArgError> {
    let (kind, args) = op.split_once(':').unwrap_or((op, ""));
    let kind = kind.trim().to_ascii_lowercase();
    let bad = || ArgError::BadNumber {
        flag: FLAG.to_owned(),
        value: op.to_owned(),
    };
    let numbers = |count: Option<usize>| -> Result<Vec<f64>, ArgError> {
        let values = args
            .split(',')
            .map(|v| v.trim().parse::<f64>().ok().filter(|n| n.is_finite()))
            .collect::<Option<Vec<f64>>>()
            .ok_or_else(bad)?;
        match count {
            Some(n) if values.len() != n => Err(bad()),
            _ => Ok(values),
        }
    };
    let no_args = |done: DrawOp| {
        if args.trim().is_empty() {
            Ok(done)
        } else {
            Err(bad())
        }
    };
    Ok(match kind.as_str() {
        "rect" | "oval" => {
            let v = numbers(Some(4))?;
            let r = Rect::new(v[0], v[1], v[0] + v[2], v[1] + v[3]);
            if kind == "rect" {
                DrawOp::Rect(r)
            } else {
                DrawOp::Oval(r)
            }
        }
        "line" => {
            let v = numbers(Some(4))?;
            DrawOp::Line(Pt::new(v[0], v[1]), Pt::new(v[2], v[3]))
        }
        "pencil" => {
            let v = numbers(None)?;
            if v.len() < 4 || v.len() % 2 != 0 {
                return Err(bad());
            }
            DrawOp::Pencil(v.chunks(2).map(|c| Pt::new(c[0], c[1])).collect())
        }
        "stroke" => {
            let (color, weight) = match args.split_once(',') {
                Some((c, w)) => {
                    let w = w
                        .trim()
                        .parse::<f64>()
                        .ok()
                        .filter(|w| w.is_finite() && *w > 0.0);
                    (c, Some(w.ok_or_else(bad)?))
                }
                None => (args, None),
            };
            DrawOp::Stroke(color_or_none(color).ok_or_else(bad)?, weight)
        }
        "fill" => DrawOp::Fill(color_or_none(args).ok_or_else(bad)?),
        "select" => {
            let v = numbers(Some(2))?;
            DrawOp::Select(Pt::new(v[0], v[1]))
        }
        "move" => {
            let v = numbers(Some(2))?;
            DrawOp::Move(v[0], v[1])
        }
        "delete" => no_args(DrawOp::Delete)?,
        "deselect" => no_args(DrawOp::Deselect)?,
        "undo" => no_args(DrawOp::Undo)?,
        "redo" => no_args(DrawOp::Redo)?,
        "save" if !args.trim().is_empty() => DrawOp::Save(PathBuf::from(args.trim())),
        "save" => return Err(bad()),
        _ => {
            return Err(ArgError::BadChoice {
                flag: FLAG.to_owned(),
                value: kind,
            });
        }
    })
}

/// `rrggbb` (an optional `#` first) or `none`; `None` when it is neither.
fn color_or_none(text: &str) -> Option<Option<Rgba>> {
    let text = text.trim();
    if text.eq_ignore_ascii_case("none") {
        return Some(None);
    }
    let hex = text.strip_prefix('#').unwrap_or(text);
    if hex.len() != 6 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let v = u32::from_str_radix(hex, 16).ok()?;
    let [_, r, g, b] = v.to_be_bytes();
    Some(Some(Rgba::opaque(r, g, b)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_operation_parses() {
        let ops = parse_list(
            "fill:ff0000; stroke:0000FF,4 ;rect:40,40,200,120;oval:300,60,140,90;\
             line:40,300,500,330;pencil:60,200,90,240,130,215;stroke:none;fill:#00aa00;\
             select:100,80;move:30,-30;delete;deselect;undo;redo;save:out/d.fla;",
        )
        .expect("valid");
        assert_eq!(
            ops,
            vec![
                DrawOp::Fill(Some(Rgba::opaque(255, 0, 0))),
                DrawOp::Stroke(Some(Rgba::opaque(0, 0, 255)), Some(4.0)),
                DrawOp::Rect(Rect::new(40.0, 40.0, 240.0, 160.0)),
                DrawOp::Oval(Rect::new(300.0, 60.0, 440.0, 150.0)),
                DrawOp::Line(Pt::new(40.0, 300.0), Pt::new(500.0, 330.0)),
                DrawOp::Pencil(vec![
                    Pt::new(60.0, 200.0),
                    Pt::new(90.0, 240.0),
                    Pt::new(130.0, 215.0)
                ]),
                DrawOp::Stroke(None, None),
                DrawOp::Fill(Some(Rgba::opaque(0, 0xaa, 0))),
                DrawOp::Select(Pt::new(100.0, 80.0)),
                DrawOp::Move(30.0, -30.0),
                DrawOp::Delete,
                DrawOp::Deselect,
                DrawOp::Undo,
                DrawOp::Redo,
                DrawOp::Save(PathBuf::from("out/d.fla")),
            ]
        );
        assert_eq!(parse_list(" ; "), Ok(vec![]));
    }

    #[test]
    fn errors_name_the_operation() {
        assert!(matches!(
            parse_list("star:1,2"),
            Err(ArgError::BadChoice { value, .. }) if value == "star"
        ));
        for bad in [
            "rect:1,2,3",
            "rect:1,2,3,x",
            "line:1,2,3,4,5",
            "pencil:1,2,3",
            "pencil:1,2",
            "stroke:red",
            "stroke:ff0000,0",
            "fill:12345",
            "move:1",
            "select:NaN,1",
            "undo:1",
            "save:",
        ] {
            assert!(
                matches!(parse_list(bad), Err(ArgError::BadNumber { .. })),
                "{bad}"
            );
        }
    }
}
