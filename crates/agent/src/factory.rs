//! The real effect factory. It maps each request to its effect.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use fazbotage_protocol::effect::EffectRequest;

use crate::effect::{Effect, EffectFactory};
use crate::effects::input::{InputDelayEffect, LockKeyEffect, ReverseArrowsEffect};
use crate::effects::overlay::{JumpscareEffect, LowBatteryEffect, TvStaticEffect};
use crate::effects::shake::ScreenShakeEffect;
use crate::effects::state;
use crate::overlay::render::Frame;

/// Builds the effects of the allowlist.
pub struct RealFactory {
    jumpscare_image: Option<Arc<Frame>>,
    jumpscare_image_path: PathBuf,
    jumpscare_sound_path: PathBuf,
    next_key: AtomicU64,
}

impl RealFactory {
    /// `jumpscare_image` is `None` if the image file did not load.
    pub fn new(
        jumpscare_image: Option<Arc<Frame>>,
        image_path: PathBuf,
        sound_path: PathBuf,
    ) -> RealFactory {
        RealFactory {
            jumpscare_image,
            jumpscare_image_path: image_path,
            jumpscare_sound_path: sound_path,
            next_key: AtomicU64::new(1),
        }
    }

    fn key(&self) -> u64 {
        self.next_key.fetch_add(1, Ordering::Relaxed)
    }
}

impl EffectFactory for RealFactory {
    fn build(&self, req: &EffectRequest) -> Box<dyn Effect> {
        // Each arm takes values that passed `validate`, so the casts fit.
        match *req {
            EffectRequest::ReverseArrows(_) => Box::new(ReverseArrowsEffect::new()),
            EffectRequest::LockKey(p) => Box::new(LockKeyEffect::new(p.key)),
            EffectRequest::InputDelay(p) => Box::new(InputDelayEffect::new(p.delay_ms)),
            EffectRequest::TvStatic(p) => {
                Box::new(TvStaticEffect::new(self.key(), p.intensity as u8))
            }
            EffectRequest::ScreenShake(p) => {
                Box::new(ScreenShakeEffect::new(p.strength as u8, self.key()))
            }
            EffectRequest::LowBattery(_) => Box::new(LowBatteryEffect::new(self.key())),
            EffectRequest::Jumpscare => Box::new(JumpscareEffect::new(
                self.key(),
                self.jumpscare_image.clone(),
                self.jumpscare_image_path.clone(),
                self.jumpscare_sound_path.clone(),
            )),
            EffectRequest::HealEnemy(p) => Box::new(state::HealEnemy { slot: p.slot }),
            EffectRequest::OneHp(p) => Box::new(state::OneHp { slot: p.slot }),
            EffectRequest::SwapParty(p) => Box::new(state::SwapParty { a: p.a, b: p.b }),
            EffectRequest::UnequipChip(p) => Box::new(state::UnequipChip { slot: p.slot }),
            EffectRequest::RandomizeParty => Box::new(state::RandomizeParty),
            EffectRequest::ForceEncounter => Box::new(state::ForceEncounter),
            EffectRequest::HardMode => Box::new(state::HardMode),
        }
    }
}
