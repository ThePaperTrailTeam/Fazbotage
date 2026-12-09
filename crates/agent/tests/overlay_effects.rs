use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, mpsc};

use fazbotage_agent::effect::{Ctx, Effect};
use fazbotage_agent::effects::overlay::{
    JumpscareEffect, LowBatteryEffect, SoundSink, TvStaticEffect,
};
use fazbotage_agent::overlay::OverlayCmd;
use fazbotage_agent::overlay::render::{Frame, Layer};

#[derive(Clone, Default)]
struct RecordSound(Arc<Mutex<Vec<PathBuf>>>);

impl SoundSink for RecordSound {
    fn play(&mut self, path: &Path) {
        self.0.lock().unwrap().push(path.to_path_buf());
    }
}

fn ctx() -> (Ctx, mpsc::Receiver<OverlayCmd>, RecordSound) {
    let (tx, rx) = mpsc::channel();
    let sound = RecordSound::default();
    let ctx = Ctx {
        overlay: Some(Box::new(tx)),
        sound: Some(Box::new(sound.clone())),
        ..Ctx::default()
    };
    (ctx, rx, sound)
}

#[test]
fn overlay_effect_without_overlay_is_invalid_state() {
    assert!(TvStaticEffect::new(7, 2).check(&Ctx::default()).is_err());
}

#[test]
fn tv_static_adds_and_removes_its_layer() {
    let (mut ctx, rx, _) = ctx();
    let mut e = TvStaticEffect::new(7, 3);
    e.check(&ctx).unwrap();
    e.apply(&mut ctx).unwrap();
    match rx.try_recv().unwrap() {
        OverlayCmd::Add(7, Layer::Static { intensity: 3, .. }) => {}
        other => panic!("unexpected {other:?}"),
    }
    e.revert(&mut ctx);
    assert!(matches!(rx.try_recv().unwrap(), OverlayCmd::Remove(7)));
}

#[test]
fn low_battery_adds_and_removes_its_layer() {
    let (mut ctx, rx, _) = ctx();
    let mut e = LowBatteryEffect::new(9);
    e.apply(&mut ctx).unwrap();
    assert!(matches!(
        rx.try_recv().unwrap(),
        OverlayCmd::Add(9, Layer::LowBattery { .. })
    ));
    e.revert(&mut ctx);
    assert!(matches!(rx.try_recv().unwrap(), OverlayCmd::Remove(9)));
}

#[test]
fn jumpscare_without_image_is_invalid_state_with_path() {
    let (ctx, _rx, _) = ctx();
    let e = JumpscareEffect::new(
        1,
        None,
        PathBuf::from("assets/missing.png"),
        PathBuf::from("assets/x.wav"),
    );
    let err = e.check(&ctx).unwrap_err();
    assert!(err.to_string().contains("assets/missing.png"));
}

#[test]
fn jumpscare_shows_image_and_plays_sound() {
    let (mut ctx, rx, sound) = ctx();
    let img = Arc::new(Frame::transparent(2, 2));
    let mut e = JumpscareEffect::new(
        4,
        Some(img),
        PathBuf::from("a.png"),
        PathBuf::from("assets/s.wav"),
    );
    e.check(&ctx).unwrap();
    e.apply(&mut ctx).unwrap();
    assert!(matches!(
        rx.try_recv().unwrap(),
        OverlayCmd::Add(4, Layer::Jumpscare { .. })
    ));
    assert_eq!(
        sound.0.lock().unwrap().as_slice(),
        &[PathBuf::from("assets/s.wav")]
    );
}
