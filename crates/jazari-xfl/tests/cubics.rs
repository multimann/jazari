//! Shapes with cubic curves (`Edge@cubics` and no `edges`), read through the
//! public API from hand-written documents: one laid out as Animate writes
//! it (style-less editor copies of curves that styled edges draw), and one
//! whose cubic edges carry the styles, which the schema allows.

use std::fs;
use std::path::{Path, PathBuf};

use jazari_xfl::WarningKind;
use jazari_xfl::model::{Element, PathCmd, Pt, Shape};

/// A fresh, empty scratch folder for one test.
fn scratch(test: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join("jazari-xfl-cubics")
        .join(test);
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("scratch folder");
    dir
}

const DOCUMENT: &str = r##"<?xml version="1.0" encoding="UTF-8"?>
<DOMDocument xmlns="http://ns.adobe.com/xfl/2008/" width="550" height="400" xflVersion="2.3">
  <symbols><Include href="Badge.xml" loadImmediate="false"/></symbols>
  <timelines>
    <DOMTimeline name="Scene 1">
      <layers>
        <DOMLayer name="Layer 1">
          <frames>
            <DOMFrame index="0" keyMode="9728">
              <elements>
                <DOMSymbolInstance libraryItemName="Badge"/>
                <DOMShape>
                  <fills><FillStyle index="1"><SolidColor color="#0066CC"/></FillStyle></fills>
                  <edges>
                    <Edge fillStyle1="1" cubics="!0 0(;0,0 2000,0 2000,0q0 0 2000 0);"/>
                    <Edge fillStyle1="1" cubics="!2000 0(;2000,1104 1104,2000 0,2000);"/>
                    <Edge fillStyle1="1" cubics="!0 2000(;0,2000 0,0 0,0q0 2000 0 0);"/>
                  </edges>
                </DOMShape>
              </elements>
            </DOMFrame>
          </frames>
        </DOMLayer>
      </layers>
    </DOMTimeline>
  </timelines>
</DOMDocument>
"##;

/// A rounded square: straight sides in `edges`, corners in `cubics` with
/// Animate's approximation, and one broken corner.
const BADGE: &str = r##"<DOMSymbolItem xmlns="http://ns.adobe.com/xfl/2008/" name="Badge">
  <timeline>
    <DOMTimeline name="Badge">
      <layers>
        <DOMLayer name="Layer 1">
          <frames>
            <DOMFrame index="0" keyMode="9728">
              <elements>
                <DOMShape>
                  <fills><FillStyle index="1"><SolidColor color="#FF9900"/></FillStyle></fills>
                  <strokes><StrokeStyle index="1"><SolidStroke scaleMode="normal" weight="2"><fill><SolidColor/></fill></SolidStroke></StrokeStyle></strokes>
                  <edges>
                    <Edge fillStyle0="1" strokeStyle="1" edges="!200 0|1800 0"/>
                    <Edge fillStyle0="1" strokeStyle="1" cubics="!1800 0(;1910,0 2000,90 2000,200q1800 0Q1859 0q1941 59Q2000 141q2000 200);"/>
                    <Edge fillStyle0="1" strokeStyle="1" edges="!2000 200|2000 1800"/>
                    <Edge fillStyle0="1" strokeStyle="1" cubics="!2000 1800(2000,1800;2000,1910 1910,2000 1800,2000q2000 1800Q2000 1859q1941 1941Q1859 2000q1800 2000)1800,2000;"/>
                    <Edge fillStyle0="1" strokeStyle="1" edges="!1800 2000|200 2000"/>
                    <Edge fillStyle0="1" strokeStyle="1" cubics="!200 2000(;90,2000 0,1910 0,1800q200 2000Q141 2000q59 1941Q0 1859q0 1800);"/>
                    <Edge fillStyle0="1" strokeStyle="1" edges="!0 1800|0 200"/>
                    <Edge fillStyle0="1" strokeStyle="1" cubics="!0 200(;0,90 90,0 200,0q0 200Q0 141q59 59Q141 0q200 0);"/>
                    <Edge strokeStyle="1" cubics="!0 0(;10,10 20,20);"/>
                  </edges>
                </DOMShape>
              </elements>
            </DOMFrame>
          </frames>
        </DOMLayer>
      </layers>
    </DOMTimeline>
  </timeline>
</DOMSymbolItem>
"##;

/// The first point and the end point of a path.
fn ends(path: &[PathCmd]) -> (Pt, Pt) {
    let first = match path.first() {
        Some(PathCmd::MoveTo(p)) => *p,
        other => panic!("path starts with {other:?}"),
    };
    let last = match path.last() {
        Some(PathCmd::MoveTo(p) | PathCmd::LineTo(p) | PathCmd::QuadTo(_, p)) => *p,
        None => panic!("empty path"),
    };
    (first, last)
}

fn shape_of(element: &Element) -> &Shape {
    match element {
        Element::Shape(s) => s,
        other => panic!("a shape was expected, not {other:?}"),
    }
}

#[test]
fn styled_cubic_edges_are_drawn_and_join_their_neighbours() {
    let dir = scratch("styled");
    fs::create_dir_all(dir.join("LIBRARY")).expect("mkdir");
    fs::write(dir.join("DOMDocument.xml"), DOCUMENT).expect("write");
    fs::write(dir.join("LIBRARY/Badge.xml"), BADGE).expect("write");

    let (doc, report) = jazari_xfl::open(&dir).expect("opens");
    let warnings: Vec<String> = report.iter().map(ToString::to_string).collect();
    assert!(
        !warnings.iter().any(|w| w.contains("only cubic curves")),
        "{warnings:#?}"
    );

    // The badge: eight edges form one closed contour, each starting where
    // the one before it ends, with the styles of the edges path.
    let badge = shape_of(&doc.library.symbols["Badge"].timeline.layers[0].frames[0].elements[0]);
    assert_eq!(badge.edges.len(), 9);
    for (i, pair) in badge.edges[..8].windows(2).enumerate() {
        assert_eq!(ends(&pair[0].path).1, ends(&pair[1].path).0, "edge {i}");
    }
    assert_eq!(
        ends(&badge.edges[7].path).1,
        ends(&badge.edges[0].path).0,
        "closed"
    );
    for e in &badge.edges[..8] {
        assert_eq!((e.fill0, e.fill1, e.stroke), (1, 0, 1));
    }
    assert_eq!(
        badge.edges[1].path,
        [
            PathCmd::MoveTo(Pt::new(1800.0, 0.0)),
            PathCmd::QuadTo(Pt::new(1859.0, 0.0), Pt::new(1941.0, 59.0)),
            PathCmd::QuadTo(Pt::new(2000.0, 141.0), Pt::new(2000.0, 200.0)),
        ]
    );
    // The broken corner keeps its moveto and is reported where it is.
    assert_eq!(badge.edges[8].path, [PathCmd::MoveTo(Pt::ORIGIN)]);
    let broken: Vec<_> = report
        .iter()
        .filter(|w| w.message.starts_with("<Edge> cubics:"))
        .collect();
    assert_eq!(broken.len(), 1, "{warnings:#?}");
    assert_eq!(broken[0].kind, WarningKind::BadValue);
    assert_eq!(
        broken[0].location.file.as_deref(),
        Some("LIBRARY/Badge.xml")
    );
    assert_eq!(broken[0].location.element, [0]);

    // The stage shape: a cubic without Animate's approximation is
    // approximated by us, reported once for the shape.
    let stage = shape_of(&doc.scenes[0].layers[0].frames[0].elements[1]);
    assert_eq!(stage.edges.len(), 3);
    assert_eq!(
        ends(&stage.edges[1].path),
        (Pt::new(2000.0, 0.0), Pt::new(0.0, 2000.0))
    );
    assert!(stage.edges[1].path.len() > 2, "{:?}", stage.edges[1].path);
    let ours: Vec<_> = report
        .iter()
        .filter(|w| w.message.contains("approximated within 0.5 twip"))
        .collect();
    assert_eq!(ours.len(), 1, "{warnings:#?}");
    assert!(ours[0].message.starts_with("1 cubic curve group(s)"));
    assert_eq!(ours[0].kind, WarningKind::Info);
    assert_eq!(ours[0].location.element, [1]);
    // Besides those two, only the note about the XFL version.
    assert_eq!(report.len(), 3, "{warnings:#?}");
    assert!(warnings[0].contains("xflVersion 2.3"), "{warnings:#?}");
}

/// As Animate writes a rounded square: one styled edge draws the contour
/// with `edges`, and style-less edges keep the cubic corners and sides for
/// the editor, each with Animate's quadratic approximation (the last side
/// without one).
const ANIMATE_SHAPE: &str = r##"<?xml version="1.0" encoding="UTF-8"?>
<DOMDocument xmlns="http://ns.adobe.com/xfl/2008/" width="550" height="400" xflVersion="2.3">
  <timelines>
    <DOMTimeline name="Scene 1">
      <layers>
        <DOMLayer name="Layer 1">
          <frames>
            <DOMFrame index="0" keyMode="9728">
              <elements>
                <DOMShape isDrawingObject="true">
                  <fills><FillStyle index="1"><SolidColor color="#336699"/></FillStyle></fills>
                  <edges>
                    <Edge fillStyle1="1" edges="!200 0|1800 0!1800 0[1859 0 1941 59!1941 59[2000 141 2000 200!2000 200|2000 1800!2000 1800[2000 1859 1941 1941!1941 1941[1859 2000 1800 2000!1800 2000|200 2000!200 2000[141 2000 59 1941!59 1941[0 1859 0 1800!0 1800|0 200!0 200[0 141 59 59!59 59[141 0 200 0"/>
                    <Edge cubics="!200 0(;200,0 1800,0 1800,0q200 0 1800 0);"/>
                    <Edge cubics="!1800 0(;1910,0 2000,90 2000,200q1800 0Q1859 0q1941 59Q2000 141q2000 200);"/>
                    <Edge cubics="!2000 200(;2000,200 2000,1800 2000,1800q2000 200 2000 1800);"/>
                    <Edge cubics="!2000 1800(;2000,1910 1910,2000 1800,2000q2000 1800Q2000 1859q1941 1941Q1859 2000q1800 2000);"/>
                    <Edge cubics="!1800 2000(;1800,2000 200,2000 200,2000q1800 2000 200 2000);"/>
                    <Edge cubics="!200 2000(;90,2000 0,1910 0,1800q200 2000Q141 2000q59 1941Q0 1859q0 1800);"/>
                    <Edge cubics="!0 1800(;0,1800 0,200 0,200q0 1800 0 200);"/>
                    <Edge cubics="!0 200(;0,90 90,0 200,0);"/>
                  </edges>
                </DOMShape>
              </elements>
            </DOMFrame>
          </frames>
        </DOMLayer>
      </layers>
    </DOMTimeline>
  </timelines>
</DOMDocument>
"##;

/// The pieces of a path as (start, control, end), a line having no control.
fn pieces(path: &[PathCmd]) -> Vec<(Pt, Option<Pt>, Pt)> {
    let mut pen = Pt::ORIGIN;
    let mut out = Vec::new();
    for cmd in path {
        match *cmd {
            PathCmd::MoveTo(p) => pen = p,
            PathCmd::LineTo(p) => {
                out.push((pen, None, p));
                pen = p;
            }
            PathCmd::QuadTo(c, p) => {
                out.push((pen, Some(c), p));
                pen = p;
            }
        }
    }
    out
}

#[test]
fn animates_editor_copies_match_the_drawn_contour_and_draw_nothing() {
    let dir = scratch("animate");
    fs::write(dir.join("DOMDocument.xml"), ANIMATE_SHAPE).expect("write");
    let (doc, report) = jazari_xfl::open(&dir).expect("opens");
    let warnings: Vec<String> = report.iter().map(ToString::to_string).collect();
    // Only the note about the XFL version: the side approximated by us
    // draws nothing, so it is not reported.
    assert_eq!(report.len(), 1, "{warnings:#?}");

    let shape = shape_of(&doc.scenes[0].layers[0].frames[0].elements[0]);
    assert_eq!(shape.edges.len(), 9);
    let drawn = pieces(&shape.edges[0].path);
    assert_eq!(drawn.len(), 12);
    for (i, e) in shape.edges[1..8].iter().enumerate() {
        assert_eq!((e.fill0, e.fill1, e.stroke), (0, 0, 0), "copy {i}");
        for piece in pieces(&e.path) {
            assert!(drawn.contains(&piece), "copy {i}: {piece:?} is not drawn");
        }
    }
    // The last side came without Animate's approximation: it is ours, a
    // curve from (0, 200) to (200, 0) bulging towards the corner.
    let ours = &shape.edges[8];
    assert_eq!(ends(&ours.path), (Pt::new(0.0, 200.0), Pt::new(200.0, 0.0)));
    assert!(pieces(&ours.path).len() > 1);
}
