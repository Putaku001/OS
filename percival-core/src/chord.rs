use windows::Win32::UI::Input::KeyboardAndMouse::{
    VIRTUAL_KEY, VK_CONTROL, VK_LCONTROL, VK_LMENU, VK_LSHIFT, VK_LWIN, VK_MENU, VK_RCONTROL,
    VK_RMENU, VK_RSHIFT, VK_RWIN, VK_SHIFT,
};

const WIN: u16 = 0b00011;
const CTRL: u16 = 0b11100;
const TARGET: u16 = WIN | CTRL;

// Only modifiers are tracked. Ordinary keys can cancel an ongoing gesture.
fn mask(key: VIRTUAL_KEY) -> u16 {
    match key {
        VK_LWIN => 1,
        VK_RWIN => 1 << 1,
        VK_LCONTROL => 1 << 2,
        VK_RCONTROL => 1 << 3,
        VK_CONTROL => 1 << 4,
        VK_LSHIFT => 1 << 5,
        VK_RSHIFT => 1 << 6,
        VK_SHIFT => 1 << 7,
        VK_LMENU => 1 << 8,
        VK_RMENU => 1 << 9,
        VK_MENU => 1 << 10,
        _ => 0,
    }
}

#[derive(Clone, Copy, Default)]
pub(crate) struct Chord {
    held: u16,
    blocked: bool,
}

impl Chord {
    pub(crate) const fn new() -> Self {
        Self {
            held: 0,
            blocked: false,
        }
    }

    /// Commit on the first release so Win+Ctrl+D and similar shortcuts can
    /// cancel the gesture. A consumed or cancelled gesture must fully unwind.
    pub(crate) fn update(&mut self, vk: u32, down: bool) -> bool {
        let Ok(vk) = u16::try_from(vk) else {
            return false;
        };
        let key = mask(VIRTUAL_KEY(vk));
        if key == 0 {
            if down && self.held & TARGET != 0 {
                self.blocked = true;
            }
            return false;
        }
        if down {
            self.held |= key;
            if self.held & TARGET != 0 && self.held & !TARGET != 0 {
                self.blocked = true;
            }
            return false;
        }

        let fire = !self.blocked
            && self.held & key & TARGET != 0
            && self.held & WIN != 0
            && self.held & CTRL != 0;
        self.held &= !key;
        self.blocked = (self.blocked || fire) && self.held & TARGET != 0;
        fire
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::UI::Input::KeyboardAndMouse::{VK_C, VK_D, VK_LEFT};

    fn event(chord: &mut Chord, key: VIRTUAL_KEY, down: bool) -> bool {
        chord.update(u32::from(key.0), down)
    }

    #[test]
    fn either_order_and_side_fire_once_even_with_repeats() {
        let mut chord = Chord::new();
        for win in [VK_LWIN, VK_RWIN] {
            for ctrl in [VK_LCONTROL, VK_RCONTROL, VK_CONTROL] {
                for (a, b) in [(win, ctrl), (ctrl, win)] {
                    for (first, last) in [(a, b), (b, a)] {
                        for key in [a, a, b, b] {
                            assert!(!event(&mut chord, key, true));
                        }
                        assert!(event(&mut chord, first, false));
                        assert!(!event(&mut chord, first, false));
                        assert!(!event(&mut chord, last, false));
                    }
                }
            }
        }
    }

    #[test]
    fn unrelated_shortcuts_cancel_until_all_target_keys_are_up() {
        let mut chord = Chord::default();
        for extra in [VK_LSHIFT, VK_RMENU, VK_SHIFT, VK_MENU, VK_C, VK_D, VK_LEFT] {
            for order in [[VK_LCONTROL, extra, VK_RWIN], [VK_RWIN, VK_LCONTROL, extra]] {
                for key in order {
                    assert!(!event(&mut chord, key, true));
                }
                for key in [extra, VK_RWIN, VK_LCONTROL] {
                    assert!(!event(&mut chord, key, false));
                }
            }
        }
        for extra in [VK_LSHIFT, VK_RMENU, VK_SHIFT, VK_MENU] {
            for key in [extra, VK_LCONTROL, VK_RWIN] {
                assert!(!event(&mut chord, key, true));
            }
            for key in [extra, VK_RWIN, VK_LCONTROL] {
                assert!(!event(&mut chord, key, false));
            }
        }
        for (key, down) in [
            (VK_CONTROL, true),
            (VK_C, true),
            (VK_C, false),
            (VK_LWIN, true),
            (VK_CONTROL, false),
            (VK_LWIN, false),
        ] {
            assert!(!event(&mut chord, key, down));
        }
        assert!(!event(&mut chord, VK_LWIN, true));
        assert!(!event(&mut chord, VK_RCONTROL, true));
        assert!(event(&mut chord, VK_LWIN, false));
    }

    #[test]
    fn both_sides_share_a_single_gesture() {
        let mut chord = Chord::new();
        for key in [VK_LWIN, VK_RWIN, VK_LCONTROL, VK_RCONTROL] {
            assert!(!event(&mut chord, key, true));
        }
        assert!(!event(&mut chord, VK_CONTROL, false));
        assert!(event(&mut chord, VK_RWIN, false));
        assert!(!event(&mut chord, VK_RWIN, true));
        for key in [VK_LCONTROL, VK_RCONTROL, VK_LWIN, VK_RWIN] {
            assert!(!event(&mut chord, key, false));
        }
    }

    #[test]
    fn lone_modifiers_and_unmatched_releases_do_nothing() {
        let mut chord = Chord::new();
        for key in [VK_CONTROL, VK_LWIN, VK_RCONTROL, VK_RWIN] {
            assert!(!event(&mut chord, key, false));
            assert!(!event(&mut chord, key, true));
            assert!(!event(&mut chord, key, false));
        }
    }
}
