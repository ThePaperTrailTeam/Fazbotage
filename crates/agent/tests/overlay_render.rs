use std::sync::Arc;

use fazbotage_agent::overlay::render::{Frame, Layer, mean_alpha, render};

fn image(w: u32, h: u32) -> Arc<Frame> {
    let mut f = Frame::transparent(w, h);
    for px in f.bgra.as_chunks_mut::<4>().0 {
        px.copy_from_slice(&[0, 0, 200, 255]);
    }
    Arc::new(f)
}

#[test]
fn render_size_matches_request() {
    let f = render(64, 32, &[]);
    assert_eq!((f.w, f.h), (64, 32));
    assert_eq!(f.bgra.len(), 64 * 32 * 4);
}

#[test]
fn empty_layers_are_fully_transparent() {
    let f = render(16, 16, &[]);
    assert!(f.bgra.iter().all(|&b| b == 0));
}

#[test]
fn static_alpha_grows_with_intensity() {
    let low = render(
        64,
        64,
        &[Layer::Static {
            intensity: 1,
            seed: 9,
        }],
    );
    let high = render(
        64,
        64,
        &[Layer::Static {
            intensity: 3,
            seed: 9,
        }],
    );
    assert!(mean_alpha(&high) > mean_alpha(&low));
    assert!(mean_alpha(&low) > 0.0);
}

#[test]
fn static_differs_by_seed() {
    let a = render(
        32,
        32,
        &[Layer::Static {
            intensity: 2,
            seed: 1,
        }],
    );
    let b = render(
        32,
        32,
        &[Layer::Static {
            intensity: 2,
            seed: 2,
        }],
    );
    assert_ne!(a.bgra, b.bgra);
}

#[test]
fn low_battery_flickers() {
    let a = render(64, 64, &[Layer::LowBattery { t_ms: 0 }]);
    let b = render(64, 64, &[Layer::LowBattery { t_ms: 150 }]);
    assert_ne!(mean_alpha(&a), mean_alpha(&b));
}

#[test]
fn jumpscare_fills_screen_then_fades() {
    let img = image(8, 8);
    let start = render(
        64,
        64,
        &[Layer::Jumpscare {
            image: img.clone(),
            t_ms: 0,
        }],
    );
    let late = render(
        64,
        64,
        &[Layer::Jumpscare {
            image: img.clone(),
            t_ms: 1100,
        }],
    );
    let done = render(
        64,
        64,
        &[Layer::Jumpscare {
            image: img,
            t_ms: 1200,
        }],
    );
    assert_eq!(mean_alpha(&start), 255.0);
    assert!(mean_alpha(&late) < mean_alpha(&start));
    assert_eq!(mean_alpha(&done), 0.0);
}

#[test]
fn alpha_is_premultiplied() {
    let f = render(
        32,
        32,
        &[Layer::Static {
            intensity: 1,
            seed: 3,
        }],
    );
    for px in f.bgra.as_chunks::<4>().0 {
        assert!(px[0] <= px[3] && px[1] <= px[3] && px[2] <= px[3]);
    }
}

#[test]
fn zero_size_does_not_panic() {
    let f = render(0, 0, &[Layer::LowBattery { t_ms: 5 }]);
    assert!(f.bgra.is_empty());
}
