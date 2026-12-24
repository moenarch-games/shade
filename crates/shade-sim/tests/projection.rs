//! The projection against cases worked out by hand.

use shade_sim::math::{P2, P3, p2, p3};
use shade_sim::shadow::{Light, Shadows, Source, Wall};

/// A wall 12 m wide and 6 m high at z = 0, seen from +z.
fn wall() -> Wall {
    Wall {
        origin: p3(0.0, 0.0, 0.0),
        right: p3(1.0, 0.0, 0.0),
        normal: p3(0.0, 0.0, 1.0),
        from: p2(0.0, 0.0),
        to: p2(12.0, 6.0),
    }
}

fn lamp(x: f64, y: f64, z: f64) -> Light {
    Light {
        source: Source::Point(p3(x, y, z)),
        aperture: None,
    }
}

fn block(from: P3, to: P3) -> Vec<P3> {
    let mut corners = Vec::new();
    for x in [from.x, to.x] {
        for y in [from.y, to.y] {
            corners.extend([from.z, to.z].map(|z| p3(x, y, z)));
        }
    }
    corners
}

fn same(corners: &[P2], expected: &[(f64, f64)]) {
    assert_eq!(corners.len(), expected.len(), "{corners:?}");
    for &(u, v) in expected {
        let near = |p: &&P2| (p.u - u).abs() < 1e-9 && (p.v - v).abs() < 1e-9;
        assert!(
            corners.iter().any(|p| near(&p)),
            "no ({u}, {v}) in {corners:?}"
        );
    }
}

/// A 1 m plate halfway between the lamp and the wall, straight ahead: twice the size.
#[test]
fn a_plate_halfway_casts_twice_its_size() {
    let plate = block(p3(5.0, 0.0, 2.0), p3(6.0, 1.0, 2.0));
    let shadow = lamp(5.5, 0.5, 4.0).cast(&wall(), &plate).unwrap();
    same(
        shadow.corners(),
        &[(4.5, -0.5), (6.5, -0.5), (6.5, 1.5), (4.5, 1.5)],
    );
    // The lamp moved from 4 m to 3 m before the wall: 3 / (3 − 2) instead of 4 / (4 − 2).
    let nearer = lamp(5.5, 0.5, 3.0).cast(&wall(), &plate).unwrap();
    same(
        nearer.corners(),
        &[(4.0, -1.0), (7.0, -1.0), (7.0, 2.0), (4.0, 2.0)],
    );
    assert!((nearer.area() / shadow.area() - (1.5_f64).powi(2)).abs() < 1e-9);
}

/// A 1 m cube on the floor against a lamp above its top: six corners, worked out by hand.
#[test]
fn a_cube_under_a_lamp_casts_a_hexagon() {
    // The near face (z = 2) is carried by 4 / 2, the far one (z = 1) by 4 / 3.
    let cube = block(p3(5.0, 0.0, 1.0), p3(6.0, 1.0, 2.0));
    let shadow = lamp(5.5, 2.0, 4.0).cast(&wall(), &cube).unwrap();
    let third = 1.0 / 3.0;
    same(
        shadow.corners(),
        &[
            // Near face: u = 5.5 ± 0.5·2, v = 2 + (0 − 2)·2 and 2 + (1 − 2)·2.
            (4.5, -2.0),
            (6.5, -2.0),
            (4.5, 0.0),
            (6.5, 0.0),
            // Far face, its top: u = 5.5 ± 0.5·4/3, v = 2 − 4/3.
            (5.5 - 2.0 * third, 2.0 * third),
            (5.5 + 2.0 * third, 2.0 * third),
        ],
    );
}

#[test]
fn moving_the_lamp_slides_and_lengthens_the_shadow() {
    let plate = block(p3(5.0, 0.0, 2.0), p3(6.0, 1.0, 2.0));
    let bounds = |x, y| lamp(x, y, 4.0).cast(&wall(), &plate).unwrap().bounds();
    // One metre to the left: with the plate halfway, the shadow slides one metre to the right.
    assert!((bounds(4.5, 0.5).0.u - bounds(5.5, 0.5).0.u - 1.0).abs() < 1e-9);
    // Lower: its top rises by as much.
    assert!((bounds(5.5, 0.2).1.v - bounds(5.5, 0.5).1.v - 0.3).abs() < 1e-9);
}

#[test]
fn an_occluder_hides_what_lies_behind_it() {
    let big = block(p3(4.0, 0.0, 2.0), p3(7.0, 3.0, 2.0));
    let small = block(p3(5.2, 0.0, 1.0), p3(5.8, 1.0, 1.5));
    let light = [lamp(5.5, 1.0, 4.0)];
    let both = Shadows::new(&wall(), &light, &[big.clone(), small]);
    let alone = Shadows::new(&wall(), &light, &[big]);
    for i in 0..120 {
        for j in 0..60 {
            let at = p2(f64::from(i) * 0.1 + 0.05, f64::from(j) * 0.1 + 0.05);
            assert_eq!(both.is_solid(at), alone.is_solid(at), "{at:?}");
        }
    }
}

#[test]
fn what_stands_behind_the_lamp_casts_nothing_and_what_straddles_it_is_cut() {
    let light = lamp(5.5, 1.0, 4.0);
    assert!(
        light
            .cast(&wall(), &block(p3(5.0, 0.0, 4.5), p3(6.0, 1.0, 5.0)))
            .is_none()
    );
    // A beam from the wall past the lamp, 1 m above it: its shadow runs from its own foot up.
    let beam = block(p3(5.0, 2.0, 0.0), p3(6.0, 2.2, 6.0));
    let shadow = light.cast(&wall(), &beam).unwrap();
    let (low, high) = shadow.bounds();
    assert!((low.v - 2.0).abs() < 1e-9, "{low:?}");
    assert!(high.v > 100.0, "{high:?}");
}

#[test]
fn two_lights_make_two_shadows() {
    let plate = block(p3(5.5, 0.0, 1.0), p3(6.5, 1.0, 1.0));
    let light = [lamp(3.0, 0.5, 4.0), lamp(9.0, 0.5, 4.0)];
    let shadows = Shadows::new(&wall(), &light, &[plate]);
    // Carried by 4/3: from 3 the plate's 5.5..6.5 lands on 6.33..7.67, from 9 on 4.33..5.67.
    for (u, solid) in [
        (4.2, false),
        (4.5, true),
        (6.0, false),
        (7.0, true),
        (7.8, false),
    ] {
        assert_eq!(shadows.is_solid(p2(u, 0.5)), solid, "{u}");
    }
}

#[test]
fn beyond_a_window_s_light_the_wall_is_dark_and_solid() {
    // The sun, falling 45° down and straight at the wall, through a window 2 m before it.
    let window = Light {
        source: Source::Far(p3(0.0, -1.0, -1.0)),
        aperture: Some(vec![
            p3(5.0, 4.0, 2.0),
            p3(7.0, 4.0, 2.0),
            p3(7.0, 5.0, 2.0),
            p3(5.0, 5.0, 2.0),
        ]),
    };
    let shadows = Shadows::new(&wall(), std::slice::from_ref(&window), &[]);
    assert!(!shadows.is_solid(p2(6.0, 2.5)));
    for (u, v) in [(4.9, 2.5), (7.1, 2.5), (6.0, 1.9), (6.0, 3.1)] {
        assert!(shadows.is_solid(p2(u, v)), "{u} {v}");
    }
    // With a lamp in the room nothing is dark, and the window's patch is not solid either.
    let shadows = Shadows::new(&wall(), &[window, lamp(5.0, 1.0, 5.0)], &[]);
    assert!(shadows.dark.is_empty());
}
