//! Keyboard (minifb) and gamepad (gilrs) -> player 1's control mask; the gamepads themselves are
//! `basket_app::pads` (one port, `Ports::Assigned`).
//!
//! [`NEO_BUTTONS`] describes the twelve controls to the generic input code in durian-core's bit
//! order (`durian_core::input`: UP DOWN LEFT RIGHT A B C D START SELECT COIN SERVICE, bit 0 to
//! 11). COIN and SERVICE are the cabinet's (MVS): the coin slot and the service button; an AES
//! ignores them. The live layouts are `ui::input::KeyMap` and `ui::input::PadMap`; the tables
//! here are their defaults.

use crate::ui::input::{ButtonSet, KeyMap, MenuRoles, PadMap};
use durian_core::input as neo;
use gilrs::Button;
use minifb::Key;

pub const UP: u16 = neo::UP as u16;
pub const DOWN: u16 = neo::DOWN as u16;
pub const LEFT: u16 = neo::LEFT as u16;
pub const RIGHT: u16 = neo::RIGHT as u16;
pub const A: u16 = neo::A as u16;
pub const B: u16 = neo::B as u16;
pub const C: u16 = neo::C as u16;
pub const D: u16 = neo::D as u16;
pub const START: u16 = neo::START as u16;
pub const SELECT: u16 = neo::SELECT as u16;
pub const COIN: u16 = neo::COIN as u16;
pub const SERVICE: u16 = neo::SERVICE as u16;

/// Every control bit.
pub const ALL: u16 = 0x0FFF;

/// The names durian-test's input scripts use (`durian_core::input::bit`), in bit order.
pub const NAMES: [&str; 12] = neo::NAMES;

/// The controls, ordered as the mask's bits, and the ones the menus use: A confirms (the Neo
/// Geo's own), B backs out, C and D turn pages, START starts.
pub const NEO_BUTTONS: ButtonSet = ButtonSet {
    names: &NAMES,
    bits: &[UP, DOWN, LEFT, RIGHT, A, B, C, D, START, SELECT, COIN, SERVICE],
    roles: MenuRoles { up: UP, down: DOWN, left: LEFT, right: RIGHT, confirm: A, back: B, prev_page: C, next_page: D, start: START },
};

/// The bit of a control name, as the generic code wants it.
pub fn bit(name: &str) -> u16 {
    NAMES.iter().position(|n| n.eq_ignore_ascii_case(name)).map(|i| NEO_BUTTONS.bits[i]).unwrap_or(0)
}

pub fn default_keymap() -> KeyMap {
    KeyMap::new(NEO_BUTTONS, KEYBOARD_MAP)
}

pub fn default_padmap() -> PadMap {
    PadMap::new(NEO_BUTTONS, GAMEPAD_MAP)
}

/// Default keyboard layout, the buttons by position as on the other fruits: X = A (confirm,
/// where the Fruit Basket's A sits), Z = B (back), S = C, A = D; Enter = START, Right Shift =
/// SELECT; 1 = COIN, 9 = SERVICE; arrows.
pub const KEYBOARD_MAP: &[(Key, u16)] = &[
    (Key::Up, UP),
    (Key::Down, DOWN),
    (Key::Left, LEFT),
    (Key::Right, RIGHT),
    (Key::X, A),
    (Key::Z, B),
    (Key::S, C),
    (Key::A, D),
    (Key::Enter, START),
    (Key::RightShift, SELECT),
    (Key::Key1, COIN),
    (Key::Key9, SERVICE),
];

/// Default gamepad layout by face position (the Neo Geo pad's arc: A at the bottom, B on the
/// right, C on the left, D at the top), the coin on the left bumper, SERVICE on the left stick's
/// click.
pub const GAMEPAD_MAP: &[(Button, u16)] = &[
    (Button::DPadUp, UP),
    (Button::DPadDown, DOWN),
    (Button::DPadLeft, LEFT),
    (Button::DPadRight, RIGHT),
    (Button::South, A),
    (Button::East, B),
    (Button::West, C),
    (Button::North, D),
    (Button::Start, START),
    (Button::Select, SELECT),
    (Button::LeftTrigger, COIN),
    (Button::LeftThumb, SERVICE),
];

/// How long SELECT+START must be held to open the pause menu from a pad.
pub const PAD_PAUSE_HOLD: std::time::Duration = std::time::Duration::from_secs(1);

/// The controller route to the pause menu (the Fruit Basket couch convention): the Guide button,
/// or SELECT+START held for [`PAD_PAUSE_HOLD`]. The hold fires once; both buttons must be
/// released before it can fire again. The game still sees them.
#[derive(Debug, Default)]
pub struct PadPause {
    held_since: Option<std::time::Instant>,
    fired: bool,
}

impl PadPause {
    /// `pad_pressed`: pad buttons that went down this frame; `mask`: the buttons held now. True
    /// when the pause menu should toggle.
    pub fn update(&mut self, pad_pressed: &[Button], mask: u16, now: std::time::Instant) -> bool {
        let combo = SELECT | START;
        let mut toggle = pad_pressed.contains(&Button::Mode);
        if mask & combo == combo {
            let since = *self.held_since.get_or_insert(now);
            if !self.fired && now.duration_since(since) >= PAD_PAUSE_HOLD {
                self.fired = true;
                toggle = true;
            }
        } else {
            self.held_since = None;
            self.fired = false;
        }
        toggle
    }
}

/// Drop simultaneous opposite directions (possible when keyboard and pad disagree); the joystick
/// cannot report them and some games misbehave.
pub fn sanitize(mask: u16) -> u16 {
    let mut m = mask & ALL;
    if m & (LEFT | RIGHT) == (LEFT | RIGHT) {
        m &= !(LEFT | RIGHT);
    }
    if m & (UP | DOWN) == (UP | DOWN) {
        m &= !(UP | DOWN);
    }
    m
}

#[cfg(test)]
mod tests {
    use super::*;
    use basket_app::pads::stick_to_dpad;

    const ROLES: &MenuRoles = &NEO_BUTTONS.roles;

    #[test]
    fn pad_pause_is_guide_or_a_one_second_select_start_hold() {
        use std::time::{Duration, Instant};
        let t0 = Instant::now();
        let at = |ms: u64| t0 + Duration::from_millis(ms);
        let combo = SELECT | START;
        let mut p = PadPause::default();
        assert!(p.update(&[Button::Mode], 0, at(0)), "Guide toggles at once");
        assert!(!p.update(&[], 0, at(16)));
        assert!(!p.update(&[], combo, at(100)));
        assert!(!p.update(&[], combo | A, at(1099)));
        assert!(p.update(&[], combo, at(1100)), "a 1 s hold fires");
        assert!(!p.update(&[], combo, at(3000)), "once per hold");
        assert!(!p.update(&[], START, at(3016)));
        assert!(!p.update(&[], combo, at(3600)));
        assert!(p.update(&[], combo, at(4600)), "release, then hold again");
    }

    #[test]
    fn the_set_is_the_cores_bit_order() {
        assert_eq!(NEO_BUTTONS.names.len(), NEO_BUTTONS.bits.len());
        for (n, b) in NEO_BUTTONS.names.iter().zip(NEO_BUTTONS.bits) {
            assert_eq!(bit(n), *b, "{n}");
            assert_eq!(neo::bit(n), Some(*b as u32), "{n}: as durian-test's input scripts name it");
        }
        assert!(NEO_BUTTONS.bits.iter().enumerate().all(|(i, b)| *b == 1 << i), "the mask's bit order");
        assert_eq!(NEO_BUTTONS.bits.iter().fold(0, |m, b| m | b), ALL);
        assert_eq!(bit("nonsense"), 0);
    }

    #[test]
    fn default_maps_match_the_tables_and_never_take_a_hotkey() {
        let m = default_keymap();
        for (k, b) in [
            (Key::X, A),
            (Key::Z, B),
            (Key::S, C),
            (Key::A, D),
            (Key::Enter, START),
            (Key::RightShift, SELECT),
            (Key::Key1, COIN),
            (Key::Key9, SERVICE),
        ] {
            assert_eq!(m.key_for(b), k);
        }
        assert_eq!(m.mask(|k| matches!(k, Key::X | Key::Left)), A | LEFT);
        for k in &m.keys {
            assert!(!crate::debug_ui::HOTKEYS.iter().any(|(h, _)| h == k), "{k:?} is a hotkey");
        }
        let p = default_padmap();
        assert_eq!(
            (p.button_for(A), p.button_for(B), p.button_for(C), p.button_for(D)),
            (Button::South, Button::East, Button::West, Button::North)
        );
        assert_eq!(p.mask(|b| matches!(b, Button::South | Button::DPadLeft)), A | LEFT);
        // the menus: A confirms, B backs out, C/D page, START starts
        let acts = crate::ui::input::actions(&m, &[Key::X, Key::Z, Key::S, Key::A, Key::Enter], &[Key::Up], 0, 0);
        use crate::ui::input::Action::*;
        assert_eq!(acts, vec![Up, Confirm, Back, PrevPage, NextPage, Start]);
    }

    #[test]
    fn stick_mapping() {
        assert_eq!(stick_to_dpad(0.0, 0.0, 0.5, ROLES), 0);
        assert_eq!(stick_to_dpad(1.0, 0.0, 0.5, ROLES), RIGHT);
        assert_eq!(stick_to_dpad(-0.6, 0.9, 0.5, ROLES), LEFT | UP);
        assert_eq!(stick_to_dpad(0.0, -1.0, 0.5, ROLES), DOWN);
    }

    #[test]
    fn sanitize_opposites() {
        assert_eq!(sanitize(LEFT | RIGHT | A), A);
        assert_eq!(sanitize(UP | DOWN | LEFT), LEFT);
        assert_eq!(sanitize(0xFFFF), ALL & !(LEFT | RIGHT | UP | DOWN));
    }
}
