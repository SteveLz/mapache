use eframe::egui::{Event, Key};

fn scan_code(key: Key) -> Option<u32> {
    use Key::*;
    Some(match key {
        Q => 0x10,
        W => 0x11,
        E => 0x12,
        R => 0x13,
        T => 0x14,
        Y => 0x15,
        U => 0x16,
        I => 0x17,
        O => 0x18,
        P => 0x19,
        OpenBracket => 0x1A,
        CloseBracket => 0x1B,
        A => 0x1E,
        S => 0x1F,
        D => 0x20,
        F => 0x21,
        G => 0x22,
        H => 0x23,
        J => 0x24,
        K => 0x25,
        L => 0x26,
        Semicolon => 0x27,
        Quote => 0x28,
        Z => 0x2C,
        X => 0x2D,
        C => 0x2E,
        V => 0x2F,
        B => 0x30,
        N => 0x31,
        M => 0x32,
        Comma => 0x33,
        Period => 0x34,
        Slash => 0x35,
        _ => return None,
    })
}

fn correct_with(events: &mut [Event], virtual_key: impl Fn(u32) -> u32) {
    for event in events {
        if let Event::Key { key, physical_key: Some(place), modifiers, .. } = event
            && modifiers.ctrl
            && modifiers.alt
            && let Some(code) = scan_code(*place)
            && let Some(letter) = char::from_u32(virtual_key(code)).filter(char::is_ascii_uppercase)
            && let Some(k) = Key::from_name(letter.encode_utf8(&mut [0; 4]))
        {
            *key = k;
        }
    }
}

#[cfg(target_os = "windows")]
pub fn correct(events: &mut [Event]) {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetKeyboardLayout, MapVirtualKeyExW, MAPVK_VSC_TO_VK_EX};
    correct_with(events, |code| {
        unsafe { MapVirtualKeyExW(code, MAPVK_VSC_TO_VK_EX, GetKeyboardLayout(0)) }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::Modifiers;

    fn keyboard(moved: &'static [(u32, char)]) -> impl Fn(u32) -> u32 {
        move |code| {
            let letter = moved.iter().find(|(c, _)| *c == code).map(|(_, l)| *l).or_else(|| {
                let own = |k: &&Key| scan_code(**k) == Some(code);
                Key::ALL.iter().find(own).map(|k| k.name()).filter(|n| n.len() == 1).and_then(|n| n.chars().next())
            });
            letter.filter(char::is_ascii_uppercase).map_or(0xBA, |l| l as u32)
        }
    }

    const CTRL_ALT: Modifiers = Modifiers { alt: true, ctrl: true, shift: false, mac_cmd: false, command: true };

    fn corrected(on: impl Fn(u32) -> u32, key: Key, place: Option<Key>, modifiers: Modifiers) -> Key {
        let mut events = [Event::Key { key, physical_key: place, pressed: true, repeat: false, modifiers }];
        correct_with(&mut events, on);
        let [Event::Key { key, .. }] = events else { unreachable!() };
        key
    }

    #[test]
    fn letters_as_the_keyboard_has_them() {
        let german: &[(u32, char)] = &[(0x15, 'Z'), (0x2C, 'Y')];
        let french: &[(u32, char)] = &[(0x10, 'A'), (0x11, 'Z'), (0x1E, 'Q'), (0x2C, 'W'), (0x27, 'M'), (0x32, ',')];
        for (layout, given, place, letter) in [
            (german, Key::Y, Key::Y, Key::Z),
            (german, Key::Z, Key::Z, Key::Y),
            (german, Key::B, Key::B, Key::B),
            (german, Key::OpenCurlyBracket, Key::B, Key::B),
            (french, Key::W, Key::W, Key::Z),
            (french, Key::Semicolon, Key::Semicolon, Key::M),
            (french, Key::M, Key::M, Key::M),
            (&[], Key::Z, Key::Z, Key::Z),
            (&[], Key::Semicolon, Key::Semicolon, Key::Semicolon),
        ] {
            for modifiers in [CTRL_ALT, CTRL_ALT | Modifiers::SHIFT] {
                assert_eq!(corrected(keyboard(layout), given, Some(place), modifiers), letter, "{given:?} at {place:?}");
            }
        }
    }

    #[test]
    fn only_with_ctrl_and_alt_and_keys_that_have_a_letter() {
        let german = || keyboard(&[(0x15, 'Z'), (0x2C, 'Y')]);
        for modifiers in [Modifiers::NONE, Modifiers::ALT, Modifiers::CTRL | Modifiers::COMMAND] {
            assert_eq!(corrected(german(), Key::Z, Some(Key::Y), modifiers), Key::Z);
        }
        assert_eq!(corrected(german(), Key::Y, None, CTRL_ALT), Key::Y, "its place unknown");
        for key in [Key::Num1, Key::Enter, Key::ArrowDown] {
            assert_eq!(corrected(german(), key, Some(key), CTRL_ALT), key);
        }
    }
}
