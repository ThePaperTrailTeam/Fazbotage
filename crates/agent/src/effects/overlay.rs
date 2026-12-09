//! The overlay effects: TV static, low battery, and the jumpscare.
//!
//! Each effect adds one layer to the overlay and removes it on revert. The
//! overlay thread moves the time and the noise seed of each layer.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use fazbotage_protocol::effect::EffectId;

use crate::effect::{Ctx, Effect, EffectError, Reject};
use crate::overlay::OverlayCmd;
use crate::overlay::render::{Frame, Layer};

/// Plays a sound file.
pub trait SoundSink: Send {
    fn play(&mut self, path: &Path);
}

fn need_overlay(ctx: &Ctx) -> Result<(), Reject> {
    if ctx.overlay.is_some() {
        Ok(())
    } else {
        Err(Reject::InvalidState("the overlay is not running".into()))
    }
}

fn send(ctx: &mut Ctx, cmd: OverlayCmd) -> Result<(), EffectError> {
    let overlay = ctx
        .overlay
        .as_mut()
        .ok_or_else(|| EffectError("the overlay is not running".into()))?;
    overlay.send(cmd);
    Ok(())
}

/// Full-screen TV static.
pub struct TvStaticEffect {
    key: u64,
    intensity: u8,
}

impl TvStaticEffect {
    /// `key` is a unique number for the layer, such as the request ID.
    pub fn new(key: u64, intensity: u8) -> TvStaticEffect {
        TvStaticEffect { key, intensity }
    }
}

impl Effect for TvStaticEffect {
    fn id(&self) -> EffectId {
        EffectId::TvStatic
    }
    fn check(&self, ctx: &Ctx) -> Result<(), Reject> {
        need_overlay(ctx)
    }
    fn apply(&mut self, ctx: &mut Ctx) -> Result<(), EffectError> {
        send(
            ctx,
            OverlayCmd::Add(
                self.key,
                Layer::Static {
                    intensity: self.intensity,
                    seed: 0,
                },
            ),
        )
    }
    fn revert(&mut self, ctx: &mut Ctx) {
        let _ = send(ctx, OverlayCmd::Remove(self.key));
    }
}

/// A dark flicker with a red battery icon.
pub struct LowBatteryEffect {
    key: u64,
}

impl LowBatteryEffect {
    pub fn new(key: u64) -> LowBatteryEffect {
        LowBatteryEffect { key }
    }
}

impl Effect for LowBatteryEffect {
    fn id(&self) -> EffectId {
        EffectId::LowBattery
    }
    fn check(&self, ctx: &Ctx) -> Result<(), Reject> {
        need_overlay(ctx)
    }
    fn apply(&mut self, ctx: &mut Ctx) -> Result<(), EffectError> {
        send(
            ctx,
            OverlayCmd::Add(self.key, Layer::LowBattery { t_ms: 0 }),
        )
    }
    fn revert(&mut self, ctx: &mut Ctx) {
        let _ = send(ctx, OverlayCmd::Remove(self.key));
    }
}

/// A full-screen image flash with a sound. The files come from the streamer.
pub struct JumpscareEffect {
    key: u64,
    image: Option<Arc<Frame>>,
    image_path: PathBuf,
    sound_path: PathBuf,
}

impl JumpscareEffect {
    /// `image` is `None` if the image file did not load.
    pub fn new(
        key: u64,
        image: Option<Arc<Frame>>,
        image_path: PathBuf,
        sound_path: PathBuf,
    ) -> JumpscareEffect {
        JumpscareEffect {
            key,
            image,
            image_path,
            sound_path,
        }
    }
}

impl Effect for JumpscareEffect {
    fn id(&self) -> EffectId {
        EffectId::Jumpscare
    }
    fn check(&self, ctx: &Ctx) -> Result<(), Reject> {
        need_overlay(ctx)?;
        if self.image.is_none() {
            return Err(Reject::InvalidState(format!(
                "no jumpscare image at {}. Put your own PNG there.",
                self.image_path.display()
            )));
        }
        Ok(())
    }
    fn apply(&mut self, ctx: &mut Ctx) -> Result<(), EffectError> {
        let image = self
            .image
            .clone()
            .ok_or_else(|| EffectError("no jumpscare image".into()))?;
        send(
            ctx,
            OverlayCmd::Add(self.key, Layer::Jumpscare { image, t_ms: 0 }),
        )?;
        if let Some(sound) = ctx.sound.as_mut() {
            sound.play(&self.sound_path);
        }
        Ok(())
    }
    fn revert(&mut self, ctx: &mut Ctx) {
        let _ = send(ctx, OverlayCmd::Remove(self.key));
    }
}

/// Loads a PNG file into a frame. Returns `None` if the file does not load.
pub fn load_image(path: &Path) -> Option<Arc<Frame>> {
    let img = image::open(path).ok()?.to_rgba8();
    let (w, h) = img.dimensions();
    Some(Arc::new(Frame::from_rgba(w, h, img.as_raw())))
}
