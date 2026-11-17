//! Unit tests of the tween module, with numbers Flash 8 published.

use jazari_xfl::model::{ColorEffect, Matrix, MotionTween, Pt, RotateMode, SymbolInstance};

use super::matrix::{decompose, interpolate, rotation_delta};
use super::{interpolate_color, tweened_state};

fn tween(rotate: RotateMode, times: u32) -> MotionTween {
    MotionTween {
        rotate,
        rotate_times: times,
        ..MotionTween::default()
    }
}

fn fx(v: f64) -> i64 {
    (v * 65536.0).round() as i64
}

fn tw(v: f64) -> i64 {
    (v * 20.0).round() as i64
}

const O: Pt = Pt { x: 0.0, y: 0.0 };

fn instance(matrix: Matrix) -> SymbolInstance {
    SymbolInstance {
        matrix,
        ..SymbolInstance::default()
    }
}

#[test]
fn clockwise_one_turn_matches_the_tweens_fixture() {
    // rotate_cw: (60, 50) -> (260, 50), CW x1 over 23 frames. Flash 8's
    // frame 2: a=63083 b=17555 tx=1374 twips.
    let t = tween(RotateMode::Clockwise, 1);
    let a = Matrix::new(1.0, 0.0, 0.0, 1.0, 60.0, 50.0);
    let b = Matrix::new(1.0, 0.0, 0.0, 1.0, 260.0, 50.0);
    let s = tweened_state(&t, &instance(a), &instance(b), 1, 23, None);
    let m = s.matrix;
    assert_eq!(
        (fx(m.a), fx(m.b), fx(m.c), fx(m.d)),
        (63083, 17555, -17555, 63083)
    );
    assert_eq!((tw(m.tx), tw(m.ty)), (1374, 1000));
}

#[test]
fn rotate_modes_turn_the_right_way() {
    let cw = tween(RotateMode::Clockwise, 1);
    assert_eq!(rotation_delta(&cw, 0.0, 0.0), 360.0);
    let ccw = tween(RotateMode::CounterClockwise, 2);
    assert_eq!(rotation_delta(&ccw, 0.0, 0.0), -720.0);
    let cw0 = tween(RotateMode::Clockwise, 0);
    assert_eq!(rotation_delta(&cw0, 0.0, -90.0), 270.0);
    let ccw0 = tween(RotateMode::CounterClockwise, 0);
    assert_eq!(rotation_delta(&ccw0, 10.0, 20.0), -350.0);
    let auto = tween(RotateMode::Auto, 0);
    assert_eq!(rotation_delta(&auto, 170.0, -170.0), 20.0);
    // Rotate "none" does not turn (tween-probes/matrices, layer none_rot).
    let none = tween(RotateMode::None, 3);
    assert_eq!(rotation_delta(&none, 0.0, 90.0), 0.0);
}

#[test]
fn each_axis_turns_its_own_way() {
    // tween-probes/halfturns, Flash 8's a..d at frame 31 of 61 (q = 0.5).
    let m = |a: f64, b: f64, c: f64, d: f64| Matrix::new(a, b, c, d, 0.0, 0.0);
    let ad = |t: &MotionTween, from: &Matrix, to: &Matrix| {
        let r = interpolate(t, from, to, O, O, 0.5);
        (fx(r.a), fx(r.b), fx(r.c), fx(r.d))
    };
    let (auto, cw) = (tween(RotateMode::Auto, 0), tween(RotateMode::Clockwise, 0));
    let (id, half, mirrored) = (
        Matrix::IDENTITY,
        m(-1.0, 0.0, 0.0, -1.0),
        m(-1.0, 0.0, 0.0, 1.0),
    );
    // p180_0a and p0_180a: an exact half turn keeps its sign in auto mode,
    // so both pass 90° (the short way alone turns 180° to 0° by +180°).
    assert_eq!(ad(&auto, &half, &id), (0, 65536, -65536, 0));
    assert_eq!(ad(&auto, &id, &half), (0, 65536, -65536, 0));
    // msx_a and msx_cw: a mirrored start keyframe's x axis turns by -180°
    // (auto) or 180° (CW); its y axis, at 0° at both keyframes, stays
    // (the turn plus the skew change spun it by 360°).
    assert_eq!(ad(&auto, &mirrored, &id), (0, 65536, 0, 65536));
    assert_eq!(ad(&cw, &mirrored, &id), (0, -65536, 0, 65536));
    // cs_cw_n: clockwise, a y axis turning 3° back turns 357° forward.
    let back = m(1.0, 0.0, 3430.0 / 65536.0, 65446.0 / 65536.0);
    assert_eq!(ad(&cw, &id, &back), (65536, 0, -1716, -65508));
}

#[test]
fn mirrored_keyframes_keep_positive_scales() {
    // tween-probes/matrices, layer mirror: (-1, 0, 0, 1) -> 90 degrees.
    let p = decompose(&Matrix::new(-1.0, 0.0, 0.0, 1.0, 0.0, 0.0));
    assert_eq!(
        (p.sx, p.sy, p.rx, p.ry),
        (65536.0, 65536.0, 0.0, 180.0 * 65536.0)
    );
    let t = tween(RotateMode::Auto, 0);
    let a = Matrix::new(-1.0, 0.0, 0.0, 1.0, 0.0, 0.0);
    let b = Matrix::new(0.0, 1.0, -1.0, 0.0, 0.0, 0.0);
    let m = interpolate(&t, &a, &b, O, O, 0.5);
    // Both axes meet at 135 and 45 degrees: a = cos 135, d = cos 45.
    assert_eq!(
        (fx(m.a), fx(m.b), fx(m.c), fx(m.d)),
        (-46341, 46341, -46341, 46341)
    );
}

#[test]
fn the_transformation_point_moves_in_a_straight_line() {
    // tween-probes/tpoint, layer tp_corner_rot: Corner (transformation
    // point (35, 10)) at (25, 150) -> rotated 90 degrees at (220, 185) over
    // 30 frames. Flash 8's frame 16: tx=2347 ty=3163 twips.
    let t = tween(RotateMode::Auto, 0);
    let tp = Pt { x: 35.0, y: 10.0 };
    let a = Matrix::new(1.0, 0.0, 0.0, 1.0, 25.0, 150.0);
    let b = Matrix::new(0.0, 1.0, -1.0, 0.0, 220.0, 185.0);
    let q = (15.0f64 * 65536.0 / 30.0).round() / 65536.0;
    let m = interpolate(&t, &a, &b, tp, tp, q);
    assert_eq!((tw(m.tx), tw(m.ty)), (2347, 3163));
    // With the point at the registration point, tx and ty simply lerp.
    let m = interpolate(&t, &a, &b, O, O, 0.5);
    assert_eq!((tw(m.tx), tw(m.ty)), (2450, 3350));
}

#[test]
fn products_are_rounded_one_by_one() {
    // tween-probes/tpoint, layer tp_corner_scale: Corner at (25, 250)
    // scaled to (2, 0.5) at (140, 315). The exact ty of frame 2 is 5043.34
    // twips; Flash 8 wrote 5044, because d·5200 and d·5000 (the start
    // keyframe's transformation point and registration point) are each
    // rounded to a whole twip.
    let t = tween(RotateMode::Auto, 0);
    let tp = Pt { x: 35.0, y: 10.0 };
    let a = Matrix::new(1.0, 0.0, 0.0, 1.0, 25.0, 250.0);
    let b = Matrix::new(2.0, 0.0, 0.0, 0.5, 140.0, 315.0);
    let q = 2185.0 / 65536.0;
    let m = interpolate(&t, &a, &b, tp, tp, q);
    assert_eq!(
        (fx(m.a), fx(m.b), fx(m.c), fx(m.d), tw(m.tx), tw(m.ty)),
        (67721, 0, 0, 64444, 577, 5044)
    );
    // tween-probes/ease, layer ease_all: (60, 210) -> turned 90 degrees and
    // doubled at (460, 210), the transformation point at the registration
    // point, ease 60 (frame 10's eased progress is 39223/65536). Scaling
    // and turning are two steps, so even here ty leaves 4200 on some frames
    // (frame 10: 4199).
    let t = tween(RotateMode::Auto, 0);
    let a = Matrix::new(1.0, 0.0, 0.0, 1.0, 60.0, 210.0);
    let b = Matrix::new(0.0, 2.0, -2.0, 0.0, 460.0, 210.0);
    let m = interpolate(&t, &a, &b, O, O, 39223.0 / 65536.0);
    assert_eq!(
        (fx(m.a), fx(m.b), fx(m.c), fx(m.d), tw(m.tx), tw(m.ty)),
        (61625, 84512, -84512, 61625, 5988, 4199)
    );
}

#[test]
fn a_turned_start_keyframe_is_undone_first() {
    // tween-probes/matrices, layer r42_48: 42 -> 48 degrees (matrices set
    // through JSFL, so truncated to 16.16), the transformation point staying
    // at (160, 50). Flash 8's frame 61 is exactly 45 degrees, but with
    // 46339 rather than the table's 46341: undoing the start keyframe's
    // rotation in 16.16 shrinks the in-betweens.
    let t = tween(RotateMode::Auto, 0);
    let a = Matrix::new(
        48702.0 / 65536.0,
        43852.0 / 65536.0,
        -43852.0 / 65536.0,
        48702.0 / 65536.0,
        160.0,
        50.0,
    );
    let b = Matrix::new(
        43852.0 / 65536.0,
        48702.0 / 65536.0,
        -48702.0 / 65536.0,
        43852.0 / 65536.0,
        180.0,
        60.0,
    );
    let tp1 = Pt {
        x: -20.81431373981075,
        y: 8.17154765475379,
    };
    let m = interpolate(&t, &a, &b, O, tp1, 0.5);
    assert_eq!(
        (fx(m.a), fx(m.b), fx(m.c), fx(m.d), tw(m.tx), tw(m.ty)),
        (46339, 46339, -46339, 46339, 3200, 1000)
    );
    // Frame 2: just past 42.05 degrees.
    let m = interpolate(&t, &a, &b, O, tp1, 546.0 / 65536.0);
    assert_eq!(
        (fx(m.a), fx(m.b), tw(m.tx), tw(m.ty)),
        (48547, 43861, 3200, 1000)
    );
}

#[test]
fn angles_come_from_a_16_16_ratio() {
    // A 6 degree rotation truncated to 16.16 (65176, 6850): atan2 gives
    // 5.99976 degrees, Flash 8 5.99990 (atan of 6850/65176 rounded to
    // 16.16), in 1/65536 degree 393210. tween-probes/matrices, layer r0_6,
    // frame 21 (1/6 of the way) lands on the 1 degree table entry in Flash
    // 8: b = 1144, not 929; frame 36 lands on the 1.75 degree entry only
    // because the turn is scaled in 1/65536 degree: a = 65505, not 65498.
    let (c, s) = (65176.0 / 65536.0, 6850.0 / 65536.0);
    let six = Matrix::new(c, s, -s, c, 0.0, 0.0);
    let p = decompose(&six);
    assert_eq!(p.ry, 393210.0);
    let t = tween(RotateMode::Auto, 0);
    let m = interpolate(&t, &Matrix::IDENTITY, &six, O, O, 10923.0 / 65536.0);
    assert_eq!((fx(m.a), fx(m.b)), (65522, 1144));
    let m = interpolate(&t, &Matrix::IDENTITY, &six, O, O, 19115.0 / 65536.0);
    assert_eq!((fx(m.a), fx(m.b)), (65505, 2001));
    // A ratio above 1 is taken the other way round: (37589, 53683) is
    // 90 degrees less atan(37589/53683) with 53683/37589 rounded first and
    // its reciprocal rounded again: 55.00047 degrees, where the smaller
    // over the larger gives 54.99988 and atan2 55.00017
    // (tween-probes/decompose, layer d55).
    let p = decompose(&Matrix::new(
        37589.0 / 65536.0,
        53683.0 / 65536.0,
        0.0,
        1.0,
        0.0,
        0.0,
    ));
    assert_eq!(p.ry, 3604511.0);
    // Every quadrant.
    for (x, y, deg) in [
        (-1.0, 0.0, 180.0),
        (0.0, -1.0, -90.0),
        (-1.0, -1.0, -135.0),
        (1.0, -2.0, -63.434949),
        (-1.0, 2.0, 116.565051),
    ] {
        let p = decompose(&Matrix::new(x, y, 0.0, 1.0, 0.0, 0.0));
        assert!((p.ry / 65536.0 - deg).abs() < 1e-5, "({x}, {y}): {}", p.ry);
    }
}

#[test]
fn lengths_come_from_a_table() {
    // tween-probes/decompose, undo and heldout2: Flash 8's lengths of
    // truncated and rounded 6, 10 and 45 degree vectors, a doubled 20
    // degree one, axis-aligned ones and vectors just under a table entry,
    // in 1/65536 (|v| in the comments). tpoint's tp_corner_cw and the
    // guides fixture's combo_orient end on (69512, 69512, -69511, 69512),
    // a y axis as long as the diagonal x axis: r = 65535, 1 under the last
    // entry, so the root is that entry's. heldout2's nf3 is 8 under an
    // entry and takes it too, nf4 (12 under) and two vectors 50 under do
    // not.
    let length =
        |x: f64, y: f64| decompose(&Matrix::new(x / 65536.0, y / 65536.0, 0.0, 1.0, 0.0, 0.0)).sx;
    for (x, y, len) in [
        (65176.0, 6850.0, 65536.0),    // 65534.98
        (65177.0, 6850.0, 65537.0),    // 65535.97
        (64540.0, 11380.0, 65537.0),   // 65535.61
        (46340.0, 46340.0, 65534.0),   // 65534.66
        (46341.0, 46341.0, 65535.0),   // 65536.07
        (123167.0, 44829.0, 131074.0), // 131071.54
        (69512.0, 69511.0, 98304.0),   // 98304.11
        (65536.0, 14328.0, 67084.0),   // 67083.97, 8 under
        (65536.0, 55284.0, 85739.0),   // 85739.65, 12 under
        (65536.0, 54222.0, 85058.0),   // 85058.76, 50 under
        (65536.0, 14286.0, 67075.0),   // 67075.01, 50 under
        (65535.0, 0.0, 65535.0),
        (0.0, -98304.0, 98304.0),
    ] {
        assert_eq!(length(x, y), len, "({x}, {y})");
    }
    // Known misses (residuals of src/tween/matrix.rs), pinned: 50 under an
    // entry, Flash 8 takes these from the entry down (decompose d30's end
    // keyframe, 65536, and heldout2's nf13, 70719); the table gives one
    // unit less.
    assert_eq!(length(56755.0, 32768.0), 65535.0); // 65535.27
    assert_eq!(length(65536.0, 26574.0), 70718.0); // 70718.77
    // r0_6 again: the end keyframe's length is 1, so the in-betweens keep
    // the table's cosine to the last frame (frame 120: 65178, not 65177).
    let (c, s) = (65176.0 / 65536.0, 6850.0 / 65536.0);
    let six = Matrix::new(c, s, -s, c, 0.0, 0.0);
    let t = tween(RotateMode::Auto, 0);
    let m = interpolate(&t, &Matrix::IDENTITY, &six, O, O, 64990.0 / 65536.0);
    assert_eq!((fx(m.a), fx(m.b)), (65178, 6623));
}

#[test]
fn axis_aligned_start_keyframes_are_undone_by_rounded_reciprocals() {
    // tween-probes/undo, layer us2_05: (2, 0.5) at (754, 465) back to the
    // identity at (774, 475) over 60 frames, the transformation point
    // (-0.025, -0.1) px. 1/0.5 and 1/2 are exact; Flash 8's frame 2 is at
    // tx 15079 twips (15081 with T(-P0) rounded as a product: the point's
    // -7539.5 rounds away from zero).
    let t = tween(RotateMode::Auto, 0);
    let a = Matrix::new(2.0, 0.0, 0.0, 0.5, 754.0, 465.0);
    let b = Matrix::new(1.0, 0.0, 0.0, 1.0, 774.0, 475.0);
    let tp0 = Pt { x: -0.025, y: -0.1 };
    let tp1 = Pt {
        x: -20.05,
        y: -10.05,
    };
    let m = interpolate(&t, &a, &b, tp0, tp1, 1092.0 / 65536.0);
    assert_eq!(
        (fx(m.a), fx(m.b), fx(m.c), fx(m.d), tw(m.tx), tw(m.ty)),
        (129980, 0, 0, 33314, 15079, 9300)
    );
    // Layer us15: 1.5 at (402, 465) back to the identity at (422, 475), the
    // transformation point (0, -0.0333) px. 1/1.5 is 43690.67/65536: the
    // rounded reciprocal, 43691, gives Flash 8's frames 2 and 15; the
    // truncated one, 43690, gives 97757 and 90657.
    let a = Matrix::new(1.5, 0.0, 0.0, 1.5, 402.0, 465.0);
    let b = Matrix::new(1.0, 0.0, 0.0, 1.0, 422.0, 475.0);
    let tp0 = Pt {
        x: 0.0,
        y: -0.03333333333334091,
    };
    let tp1 = Pt {
        x: -20.0,
        y: -10.050000000000011,
    };
    for (k, scale, ty) in [(1.0, 97758, 9300), (14.0, 90659, 9301)] {
        let m = interpolate(&t, &a, &b, tp0, tp1, k / 60.0);
        assert_eq!(
            (fx(m.a), fx(m.b), fx(m.c), fx(m.d), tw(m.tx), tw(m.ty)),
            (scale, 0, 0, scale, 8040, ty),
            "frame {}",
            k + 1.0
        );
    }
}

#[test]
fn scale_off_keeps_the_start_scale() {
    // tween-probes/matrices, layer no_scale: 1.5 at 30 degrees -> 0.5 at
    // 120 degrees with "scale" off. Flash 8's frame 61: still 1.5 (shrunk
    // by the 16.16 undo of the start keyframe), turned to 75 degrees.
    let t = MotionTween {
        scale: false,
        ..tween(RotateMode::Auto, 0)
    };
    let a = Matrix::new(
        1.2990264892578125,
        0.7499847412109375,
        -0.7499847412109375,
        1.2990264892578125,
        560.0,
        200.0,
    );
    let b = Matrix::new(
        -0.2499847412109375,
        0.4329986572265625,
        -0.4329986572265625,
        -0.2499847412109375,
        580.0,
        210.0,
    );
    let tp1 = Pt {
        x: 2.6790451024733306,
        y: 44.64281650936249,
    };
    let m = interpolate(&t, &a, &b, O, tp1, 0.5);
    assert_eq!(
        (fx(m.a), fx(m.b), fx(m.c), fx(m.d), tw(m.tx), tw(m.ty)),
        (25443, 94868, -94868, 25443, 11201, 4002)
    );
}

#[test]
fn end_points_reproduce_the_keyframes() {
    let t = tween(RotateMode::Auto, 0);
    let a = Matrix::new(1.0, 0.0, 0.0, 1.0, 330.0, 50.0);
    let b = Matrix::new(0.0, 1.0, -1.0, 0.0, 500.0, 50.0);
    assert!(interpolate(&t, &a, &b, O, O, 0.0).approx_eq(&a, 1e-9));
    assert!(interpolate(&t, &a, &b, O, O, 1.0).approx_eq(&b, 1e-9));
}

#[test]
fn colours_interpolate_in_swf_units() {
    // tween-probes/color, layer c_tint_tint: tint #FF0000 50 % -> #0000FF
    // 80 %; Flash 8's frame 1 is mult 124, add (122, 0, 10).
    let a = ColorEffect {
        mult: [0.5, 0.5, 0.5, 1.0],
        add: [127.5, 0.0, 0.0, 0.0],
    };
    let b = ColorEffect {
        mult: [0.2, 0.2, 0.2, 1.0],
        add: [0.0, 0.0, 204.0, 0.0],
    };
    let q = 3277.0 / 65536.0;
    let c = interpolate_color(&a, &b, q);
    assert_eq!(c.mult[0] * 256.0, 124.0);
    assert_eq!(c.add, [122.0, 0.0, 10.0, 0.0]);
    // c_adv: green offset -50 -> 200 at frame 3 is -13 (rounded half up
    // from -12.5015).
    let a = ColorEffect {
        mult: [1.0; 4],
        add: [0.0, -50.0, 0.0, 0.0],
    };
    let b = ColorEffect {
        mult: [1.0; 4],
        add: [0.0, 200.0, 0.0, 0.0],
    };
    let c = interpolate_color(&a, &b, 9830.0 / 65536.0);
    assert_eq!(c.add[1], -13.0);
}

#[test]
fn hostile_input_does_not_panic() {
    let t = tween(RotateMode::Clockwise, u32::MAX);
    let a = Matrix::new(f64::NAN, 0.0, 0.0, 1.0, 0.0, 0.0);
    let b = Matrix::new(1e308, 1e308, -1e308, 1e308, 1e308, -1e308);
    let s = tweened_state(&t, &instance(a), &instance(b), 1, 2, None);
    assert!(s.matrix.a.is_nan());
    let s = tweened_state(&t, &instance(b), &instance(a), 1, 2, None);
    assert_eq!(s.matrix, b);
    let s = tweened_state(&t, &instance(Matrix::IDENTITY), &instance(b), 1, 3, None);
    assert!(s.matrix.is_finite());
    let s = tweened_state(&t, &instance(Matrix::IDENTITY), &instance(b), 0, 0, None);
    assert_eq!(s.matrix, Matrix::IDENTITY);
}
