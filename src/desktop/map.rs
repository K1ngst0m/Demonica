//! The lower LCD accepts stylus drags and taps. Keep them in guest coordinates
//! so a controller, a keyboard and the displayed buttons use the same map.
use super::{InputState, Pad};

const DIRECTIONS: Pad = Pad::LEFT.union(Pad::RIGHT).union(Pad::UP).union(Pad::DOWN);
const KEYS: Pad = DIRECTIONS
    .union(Pad::L)
    .union(Pad::R)
    .union(Pad::A)
    .union(Pad::SELECT);

#[derive(Default)]
pub(super) struct Browse {
    held: Pad,
    stick: bool,
    drag: Option<Drag>,
    lift: u8,
    wait_for_neutral: bool,
    pending: Option<(u16, u16)>,
}

struct Drag {
    dx: f32,
    dy: f32,
    ticks: u8,
    resting: u8,
}

impl Drag {
    // The game polls every other refresh. Anchor for two samples, then
    // move a tile even for a quick tap. Settle before lifting so Redux
    // doesn't interpret a released direction as a long inertial flick.
    fn start(x: f32, y: f32) -> Self {
        Self {
            dx: x * 12.,
            dy: y * 12.,
            ticks: 0,
            resting: 0,
        }
    }
    fn next(&mut self, x: f32, y: f32) -> Option<(u16, u16)> {
        self.ticks = self.ticks.saturating_add(1);
        if self.ticks <= 4 {
            return Some((160, 120));
        }
        if self.ticks > 6 {
            let (dx, dy) = (self.dx + x * 3., self.dy + y * 3.);
            // Stay clear of the floor controls and the legend.
            if (x == 0. && y == 0.) || dx.abs() > 112. || dy.abs() > 78. {
                self.resting += 1;
                if self.resting > 2 {
                    return None;
                }
            } else {
                self.resting = 0;
                self.dx = dx;
                self.dy = dy;
            }
        }
        Some(self.point())
    }
    fn point(&self) -> (u16, u16) {
        (
            (160. - self.dx).round() as u16,
            (120. - self.dy).round() as u16,
        )
    }
}

impl Browse {
    pub fn poll(
        &mut self,
        open: bool,
        interactive: bool,
        wheel: i32,
        input: &mut InputState,
    ) -> bool {
        let pressed = input.buttons & KEYS;
        let previous = self.held;
        self.held &= pressed;
        let stick = input.circle_x != 0. || input.circle_y != 0.;
        self.stick &= stick;
        if !open {
            // Finishing a pan must not turn the player, step, or activate
            // a door when the field or another menu takes over.
            input.buttons.remove(self.held);
            if self.stick {
                input.circle_x = 0.;
                input.circle_y = 0.;
            }
            self.stop();
            return false;
        }

        self.held = pressed;
        self.stick = stick;
        input.buttons.remove(KEYS);
        let x = std::mem::take(&mut input.circle_x);
        let y = std::mem::take(&mut input.circle_y);
        if !interactive || !input.buttons.is_empty() {
            self.stop();
            return false;
        }
        let edge = pressed - previous;
        let tap = if input.touch.is_some() {
            // Legend shortcut. Physical pointer clicks take priority
            // above and always cancel a virtual stroke.
            input.touch.take()
        } else if edge.contains(Pad::SELECT) {
            Some((281, 8))
        } else if edge.contains(Pad::A) {
            Some((304, 117))
        } else if edge.contains(Pad::L) || wheel > 0 {
            Some((304, 85))
        } else if edge.contains(Pad::R) || wheel < 0 {
            Some((304, 151))
        } else {
            None
        };
        let moving = pressed.intersects(DIRECTIONS) || stick;
        self.wait_for_neutral &= moving;
        if let Some(point) = tap {
            // A held direction must not start another drag over the new floor.
            self.wait_for_neutral = moving;
            self.pending = Some(point);
        }
        if self.pending.is_some() {
            // A tap during a flick is swallowed. Hold the last position
            // still for two guest samples before releasing the stylus.
            if let Some(drag) = &mut self.drag {
                if drag.resting < 4 {
                    drag.resting += 1;
                    input.touch = Some(drag.point());
                    return false;
                }
                self.drag = None;
                self.lift = 4;
            }
        }
        if self.lift > 0 {
            self.lift -= 1;
            return false;
        }
        if let Some(point) = self.pending.take() {
            input.touch = Some(point);
            // MapTap prolongs this press for one tick. Leave a full
            // guest input sample between it and the next stroke.
            self.lift = 3;
            return true;
        }
        if self.wait_for_neutral {
            return false;
        }
        let axis = |pos, neg| (pressed.contains(pos) as i8 - pressed.contains(neg) as i8) as f32;
        let (dx, dy) = if pressed.intersects(DIRECTIONS) {
            (axis(Pad::RIGHT, Pad::LEFT), axis(Pad::DOWN, Pad::UP))
        } else {
            (x, -y)
        };
        if self.drag.is_none() && (dx != 0. || dy != 0.) {
            self.drag = Some(Drag::start(dx, dy));
        }
        if let Some(drag) = self.drag.as_mut() {
            input.touch = drag.next(dx, dy);
            if input.touch.is_none() {
                self.drag = None;
                self.lift = 4;
            }
        }
        false
    }

    fn stop(&mut self) {
        self.drag = None;
        self.pending = None;
        self.wait_for_neutral = false;
        self.lift = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn poll(map: &mut Browse, buttons: Pad) -> Option<(u16, u16)> {
        let mut input = InputState {
            buttons,
            ..Default::default()
        };
        map.poll(true, true, 0, &mut input);
        assert!(input.buttons.is_empty());
        input.touch
    }

    #[test]
    fn quick_tap_starts_and_settles_one_stroke() {
        let mut map = Browse::default();
        assert_eq!(poll(&mut map, Pad::RIGHT), Some((160, 120)));
        for _ in 0..3 {
            assert_eq!(poll(&mut map, Pad::empty()), Some((160, 120)));
        }
        for _ in 0..4 {
            assert_eq!(poll(&mut map, Pad::empty()), Some((148, 120)));
        }
        assert_eq!(poll(&mut map, Pad::empty()), None);
    }

    #[test]
    fn moving_across_floors_releases_the_drag_first() {
        let mut map = Browse::default();
        for _ in 0..20 {
            assert!(poll(&mut map, Pad::UP).is_some());
        }
        let last = poll(&mut map, Pad::R).unwrap();
        for _ in 0..3 {
            assert_eq!(poll(&mut map, Pad::R), Some(last));
        }
        for _ in 0..4 {
            assert_eq!(poll(&mut map, Pad::R), None);
        }
        assert_eq!(poll(&mut map, Pad::R), Some((304, 151)));
        for _ in 0..20 {
            assert_eq!(poll(&mut map, Pad::R), None);
        }
    }

    #[test]
    fn no_held_movement_or_pending_tap_leaks_onto_the_field() {
        let mut map = Browse::default();
        poll(&mut map, Pad::RIGHT);
        poll(&mut map, Pad::RIGHT | Pad::SELECT);
        let held = InputState {
            buttons: Pad::RIGHT,
            circle_x: 0.8,
            ..Default::default()
        };
        let mut input = held;
        map.poll(true, false, 0, &mut input);
        for _ in 0..3 {
            let mut input = held;
            map.poll(false, false, 0, &mut input);
            assert_eq!(input, InputState::default());
        }
        map.poll(false, false, 0, &mut InputState::default());
        let mut input = held;
        map.poll(false, false, 0, &mut input);
        assert_eq!(input, held);
        assert_eq!(poll(&mut map, Pad::empty()), None);
    }
}
