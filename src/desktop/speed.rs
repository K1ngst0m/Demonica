//! The right stick controls speed in SJ. RT remains available for the map.
//! Mido paces audio while every guest tick retains its input and HUD history.
use mido::{i18n, pacing};
use toml_edit::DocumentMut;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Rate {
    Moderate = 15,
    #[default]
    Double = 20,
    Triple = 30,
}
impl Rate {
    pub fn label(self) -> &'static str {
        match self {
            Self::Moderate => "1.5×",
            Self::Double => "2×",
            Self::Triple => "3×",
        }
    }
    pub fn step(self, by: i32) -> Self {
        let rates = [Self::Moderate, Self::Double, Self::Triple];
        let current = rates.iter().position(|&r| r == self).unwrap();
        rates[(current as i32 + by).rem_euclid(3) as usize]
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Config {
    pub rate: Rate,
    pub toggle: bool,
}
impl Config {
    pub fn read(doc: &DocumentMut) -> Self {
        Self {
            rate: match doc.get("speed_tenths").and_then(|v| v.as_integer()) {
                Some(15) => Rate::Moderate,
                Some(30) => Rate::Triple,
                _ => Rate::Double,
            },
            toggle: doc
                .get("speed_toggle")
                .and_then(|v| v.as_bool())
                .unwrap_or(false),
        }
    }
    pub fn mode(self) -> &'static str {
        if self.toggle {
            i18n::SPEED_TOGGLE
        } else {
            i18n::SPEED_HOLD
        }
    }
}

#[derive(Default)]
pub(super) struct FastForward {
    pub config: Config,
    active: bool,
    draining: bool,
    stick: bool,
    key: bool,
    blocked: bool,
    phase: u8,
}

impl FastForward {
    pub fn new(config: Config) -> Self {
        Self {
            config,
            ..Default::default()
        }
    }

    pub fn update(&mut self, live: bool, key: bool, up: f32) -> bool {
        let stick = up > if self.stick { 0.5 } else { 0.8 };
        let pressed = (key && !self.key) || (stick && !self.stick);
        self.key = key;
        self.stick = stick;
        let held = key || stick;
        // After a pause or focus loss both devices must return to neutral.
        self.blocked = held && (!live || self.blocked);
        let active = if !live || self.blocked {
            false
        } else if self.config.toggle {
            self.active ^ pressed
        } else {
            held
        };
        let changed = active != self.active;
        self.active = active;
        if changed {
            self.phase = 0;
            self.draining = !active;
        }
        changed
    }

    pub fn ratio(&self) -> f32 {
        if self.active {
            self.config.rate as u8 as f32 / 10.
        } else {
            1.
        }
    }

    // SDL queues guest frames. A healthy queue at 3× can exceed Mido's
    // entire normal-speed buffer. Finish the excess at the old rate without
    // delaying gameplay or dropping a chunk of the returning audio.
    pub fn audio_rate(
        &mut self,
        stream: &sdl3::audio::AudioStreamOwner,
        target: usize,
    ) -> crate::Result<f32> {
        if !self.draining {
            return Ok(self.ratio());
        }
        let queued = stream.queued_bytes()? as usize / pacing::STEREO_BYTES;
        Ok(self.drain(queued, target))
    }
    fn drain(&mut self, queued: usize, target: usize) -> f32 {
        let tick = zakuro_core::AUDIO_SAMPLE_RATE as f32 * pacing::STEP.as_secs_f32();
        let excess = queued.saturating_sub(target) as f32;
        // Each advancing tick adds a fresh block. Allow one tick of jitter
        // around the normal target, then hand the clock back to Mido.
        self.draining = excess > tick;
        if self.draining {
            (1. + excess / tick).min(self.config.rate as u8 as f32 / 10.)
        } else {
            1.
        }
    }

    // Each picture gets one normal display interval. 1.5× alternates
    // between one and two ticks. A required capture never shifts the phase.
    pub fn present(&mut self, required: bool) -> bool {
        if !self.active {
            return true;
        }
        let draw = self.phase < 10 || required;
        self.phase = (self.phase + 10) % self.config.rate as u8;
        draw
    }
}

#[cfg(test)]
mod tests {
    use super::{Config, FastForward, Rate};
    use mido::pacing::{MAX_BUFFER, PREBUFFER};

    #[test]
    fn toggle_crosses_devices_and_requires_a_new_press_after_focus_loss() {
        let mut f = FastForward::new(Config {
            rate: Rate::Moderate,
            toggle: true,
        });
        assert!(f.update(true, true, 0.));
        assert!(!f.update(true, true, 0.));
        assert!(!f.update(true, false, 0.));
        assert_eq!(f.ratio(), 1.5);
        assert!(f.update(true, false, 0.9));
        assert_eq!(f.ratio(), 1.);
        assert!(!f.update(true, false, 0.62));
        assert!(f.update(true, true, 0.9));
        assert!(f.update(false, false, 0.));
        assert!(!f.update(true, false, 0.));
        assert_eq!(f.ratio(), 1.);
        assert!(f.update(true, true, 0.95));
        assert_eq!(f.ratio(), 1.5);
    }

    #[test]
    fn display_phase_keeps_fractional_speed_and_normal_input_on_release() {
        for (rate, n) in [
            (Rate::Moderate, 90),
            (Rate::Double, 120),
            (Rate::Triple, 180),
        ] {
            let mut f = FastForward::new(Config {
                rate,
                toggle: false,
            });
            f.update(true, false, 1.);
            assert_eq!((0..n).filter(|_| f.present(false)).count(), 60);
            f.update(true, false, 0.);
            assert!(f.present(false));
            assert_eq!(f.ratio(), 1.);
        }
    }

    #[test]
    fn triple_speed_tail_never_fills_normal_queue_or_speeds_up_later_samples() {
        let mut f = FastForward::new(Config {
            rate: Rate::Triple,
            toggle: false,
        });
        f.update(true, true, 0.);
        f.update(true, false, 0.);
        let mut queued = 3 * PREBUFFER;
        assert!(queued > MAX_BUFFER);
        for _ in 0..10 {
            let ratio = f.drain(queued, PREBUFFER);
            assert!(queued as f32 / ratio < MAX_BUFFER as f32);
            queued -= ((ratio - 1.) * 540.) as usize;
            if !f.draining {
                break;
            }
        }
        assert!(!f.draining);
        assert!(queued >= PREBUFFER && queued < MAX_BUFFER);
    }

    #[test]
    fn fast_forward_keeps_capture_ticks_and_releases_at_normal_speed() {
        let mut f = FastForward::default();
        assert!(f.update(true, true, 0.));
        assert!(f.present(false));
        assert!(!f.present(false));
        assert!(f.present(false));
        assert!(f.present(true));
        assert!(f.present(false));
        assert!(f.update(true, false, 0.));
        assert!(f.present(false));
        assert!(f.present(false));
    }

    #[test]
    fn held_speed_controls_must_rearm_after_a_break() {
        let mut f = FastForward::default();
        assert!(!f.update(true, false, 0.7));
        assert!(f.update(true, false, 0.85));
        assert!(!f.update(true, false, 0.65));
        assert!(f.update(false, false, 0.95));
        assert!(!f.update(true, true, 0.95));
        assert!(!f.update(true, true, 0.));
        assert!(!f.active);
        assert!(!f.update(true, false, 0.));
        assert!(f.update(true, true, 0.));
        assert!(f.update(true, false, 0.6));
        assert!(!f.active);
    }
}
