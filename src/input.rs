use std::time::Duration;

pub const LEFT_COMMAND: i64 = 55;
pub const RIGHT_COMMAND: i64 = 54;
pub const JIS_KANA: u16 = 104;
pub const DOUBLE_TAP: Duration = Duration::from_millis(550);

#[derive(Default)]
pub struct KanaKeyTiming {
    last_down_ms: Option<u64>,
    last_selected_tap_ms: Option<u64>,
    native_activation_pending: bool,
}

#[derive(Debug, PartialEq, Eq)]
pub enum NativeKanaAction {
    SendKana,
    Reselect,
    Suppress,
}

impl KanaKeyTiming {
    pub fn observe(&mut self, now_ms: u64) {
        self.last_down_ms = Some(now_ms);
    }

    pub fn reserve(&mut self, now_ms: u64) -> bool {
        // Mozc can reconvert on Kana key-downs less than 500 ms apart.
        // Keep a margin for event delivery and retain this time across clicks.
        const QUIET_PERIOD_MS: u64 = 550;
        if self
            .last_down_ms
            .is_some_and(|last| now_ms.saturating_sub(last) <= QUIET_PERIOD_MS)
        {
            return false;
        }
        self.observe(now_ms);
        true
    }

    pub fn cancel_retry(&mut self) {
        self.last_selected_tap_ms = None;
        self.native_activation_pending = false;
    }

    pub fn observe_native_activation(&mut self, now_ms: u64) {
        self.last_selected_tap_ms = None;
        self.native_activation_pending = true;
        self.observe(now_ms);
    }

    pub fn native_action(&mut self, now_ms: u64, already_selected: bool) -> NativeKanaAction {
        if !already_selected {
            // From English, let macOS route Kana to the last Japanese IME.
            // A new English-to-Japanese switch must not wait for the quiet
            // period, but another right tap before TIS catches up must wait.
            self.last_selected_tap_ms = None;
            if self.native_activation_pending && !self.reserve(now_ms) {
                return NativeKanaAction::Suppress;
            }
            self.observe_native_activation(now_ms);
            return NativeKanaAction::SendKana;
        }

        self.native_activation_pending = false;
        // Allow a deliberate retry after the Kana quiet period, as well as
        // a series of faster taps. Never send two recovery Kana keys inside
        // Mozc's double-tap window, even across a source change.
        const RETRY_WINDOW_MS: u64 = 1_500;
        let retry = self
            .last_selected_tap_ms
            .is_some_and(|last| now_ms.saturating_sub(last) <= RETRY_WINDOW_MS);
        self.last_selected_tap_ms = Some(now_ms);
        if !self.reserve(now_ms) {
            return NativeKanaAction::Suppress;
        }
        if retry {
            self.cancel_retry();
            return NativeKanaAction::Reselect;
        }
        NativeKanaAction::SendKana
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Side {
    English,
    Japanese,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RecordedKey {
    pub keycode: u16,
    pub shift: bool,
}

impl RecordedKey {
    fn us_letter(self) -> Option<char> {
        Some(match self.keycode {
            0 => 'a',
            11 => 'b',
            8 => 'c',
            2 => 'd',
            14 => 'e',
            3 => 'f',
            5 => 'g',
            4 => 'h',
            34 => 'i',
            38 => 'j',
            40 => 'k',
            37 => 'l',
            46 => 'm',
            45 => 'n',
            31 => 'o',
            35 => 'p',
            12 => 'q',
            15 => 'r',
            1 => 's',
            17 => 't',
            32 => 'u',
            9 => 'v',
            13 => 'w',
            7 => 'x',
            16 => 'y',
            6 => 'z',
            _ => return None,
        })
    }
}

pub fn roman_text(keys: &[RecordedKey]) -> Option<String> {
    keys.iter()
        .copied()
        .map(|key| {
            let letter = key.us_letter()?;
            Some(if key.shift {
                letter.to_ascii_uppercase()
            } else {
                letter
            })
        })
        .collect()
}

pub fn hiragana_text(mut romaji: &str) -> Option<String> {
    if romaji.is_empty() || !romaji.bytes().all(|byte| byte.is_ascii_lowercase()) {
        // Shift can select ASCII or Katakana according to the IME settings.
        return None;
    }
    // The AX path checks this prediction against the text actually displayed.
    let mut text = String::new();
    while !romaji.is_empty() {
        let bytes = romaji.as_bytes();
        if bytes.starts_with(b"nn")
            && (bytes.len() == 2 || !matches!(bytes[2], b'a' | b'e' | b'i' | b'o' | b'u' | b'y'))
        {
            text.push('ん');
            romaji = &romaji[2..];
            continue;
        }
        if bytes.len() >= 2
            && bytes[0] == bytes[1]
            && !matches!(bytes[0], b'a' | b'e' | b'i' | b'n' | b'o' | b'u')
        {
            text.push('っ');
            romaji = &romaji[1..];
            continue;
        }
        if bytes[0] == b'n'
            && (bytes.len() == 1
                || (bytes[1] != b'y' && !matches!(bytes[1], b'a' | b'e' | b'i' | b'o' | b'u')))
        {
            text.push('ん');
            romaji = &romaji[1..];
            continue;
        }
        if let Some((roman, kana)) = ROMAJI
            .iter()
            .filter(|(roman, _)| romaji.starts_with(roman))
            .max_by_key(|(roman, _)| roman.len())
        {
            text.push_str(kana);
            romaji = &romaji[roman.len()..];
        } else {
            // Convert an unpaired ASCII letter to its full-width form.
            text.push(char::from_u32(u32::from(bytes[0]) + 0xfee0).unwrap());
            romaji = &romaji[1..];
        }
    }
    Some(text)
}

const ROMAJI: &[(&str, &str)] = &[
    ("zh", "←"),
    ("zj", "↓"),
    ("zk", "↑"),
    ("zl", "→"),
    ("xtsu", "っ"),
    ("ltsu", "っ"),
    ("xtu", "っ"),
    ("ltu", "っ"),
    ("xa", "ぁ"),
    ("xi", "ぃ"),
    ("xu", "ぅ"),
    ("xe", "ぇ"),
    ("xo", "ぉ"),
    ("la", "ぁ"),
    ("li", "ぃ"),
    ("lu", "ぅ"),
    ("le", "ぇ"),
    ("lo", "ぉ"),
    ("xya", "ゃ"),
    ("xyu", "ゅ"),
    ("xyo", "ょ"),
    ("lya", "ゃ"),
    ("lyu", "ゅ"),
    ("lyo", "ょ"),
    ("xyi", "ぃ"),
    ("xye", "ぇ"),
    ("lyi", "ぃ"),
    ("lye", "ぇ"),
    ("xwa", "ゎ"),
    ("lwa", "ゎ"),
    ("xka", "ヵ"),
    ("xke", "ヶ"),
    ("lka", "ヵ"),
    ("lke", "ヶ"),
    ("xn", "ん"),
    ("thi", "てぃ"),
    ("tha", "てゃ"),
    ("thu", "てゅ"),
    ("the", "てぇ"),
    ("tho", "てょ"),
    ("dhi", "でぃ"),
    ("dha", "でゃ"),
    ("dhu", "でゅ"),
    ("dhe", "でぇ"),
    ("dho", "でょ"),
    ("dya", "ぢゃ"),
    ("dyi", "ぢぃ"),
    ("dyu", "ぢゅ"),
    ("dye", "ぢぇ"),
    ("dyo", "ぢょ"),
    ("tsa", "つぁ"),
    ("tsi", "つぃ"),
    ("tse", "つぇ"),
    ("tso", "つぉ"),
    ("twa", "とぁ"),
    ("twi", "とぃ"),
    ("twu", "とぅ"),
    ("twe", "とぇ"),
    ("two", "とぉ"),
    ("dwa", "どぁ"),
    ("dwi", "どぃ"),
    ("dwu", "どぅ"),
    ("dwe", "どぇ"),
    ("dwo", "どぉ"),
    ("wi", "うぃ"),
    ("we", "うぇ"),
    ("wyi", "ゐ"),
    ("wye", "ゑ"),
    ("wha", "うぁ"),
    ("whi", "うぃ"),
    ("whu", "う"),
    ("whe", "うぇ"),
    ("who", "うぉ"),
    ("wu", "う"),
    ("ye", "いぇ"),
    ("ca", "か"),
    ("ci", "し"),
    ("cu", "く"),
    ("ce", "せ"),
    ("co", "こ"),
    ("qa", "くぁ"),
    ("qi", "くぃ"),
    ("qu", "く"),
    ("qe", "くぇ"),
    ("qo", "くぉ"),
    ("kwa", "くぁ"),
    ("kwi", "くぃ"),
    ("kwu", "くぅ"),
    ("kwe", "くぇ"),
    ("kwo", "くぉ"),
    ("gwa", "ぐぁ"),
    ("gwi", "ぐぃ"),
    ("gwu", "ぐぅ"),
    ("gwe", "ぐぇ"),
    ("gwo", "ぐぉ"),
    ("swa", "すぁ"),
    ("swi", "すぃ"),
    ("swu", "すぅ"),
    ("swe", "すぇ"),
    ("swo", "すぉ"),
    ("zwa", "ずぁ"),
    ("zwi", "ずぃ"),
    ("zwu", "ずぅ"),
    ("zwe", "ずぇ"),
    ("zwo", "ずぉ"),
    ("fya", "ふゃ"),
    ("fyu", "ふゅ"),
    ("fyo", "ふょ"),
    ("hwa", "ふぁ"),
    ("hwi", "ふぃ"),
    ("hwe", "ふぇ"),
    ("hwo", "ふぉ"),
    ("hwyu", "ふゅ"),
    ("vya", "ゔゃ"),
    ("vyi", "ゔぃ"),
    ("vyu", "ゔゅ"),
    ("vye", "ゔぇ"),
    ("vyo", "ゔょ"),
    ("kyi", "きぃ"),
    ("kye", "きぇ"),
    ("gyi", "ぎぃ"),
    ("gye", "ぎぇ"),
    ("syi", "しぃ"),
    ("sye", "しぇ"),
    ("zya", "じゃ"),
    ("zyi", "じぃ"),
    ("zyu", "じゅ"),
    ("zye", "じぇ"),
    ("zyo", "じょ"),
    ("tyi", "ちぃ"),
    ("tye", "ちぇ"),
    ("cyi", "ちぃ"),
    ("cye", "ちぇ"),
    ("nyi", "にぃ"),
    ("nye", "にぇ"),
    ("hyi", "ひぃ"),
    ("hye", "ひぇ"),
    ("byi", "びぃ"),
    ("bye", "びぇ"),
    ("pyi", "ぴぃ"),
    ("pye", "ぴぇ"),
    ("myi", "みぃ"),
    ("mye", "みぇ"),
    ("ryi", "りぃ"),
    ("rye", "りぇ"),
    ("jyi", "じぃ"),
    ("jye", "じぇ"),
    ("kya", "きゃ"),
    ("kyu", "きゅ"),
    ("kyo", "きょ"),
    ("sha", "しゃ"),
    ("shu", "しゅ"),
    ("sho", "しょ"),
    ("sya", "しゃ"),
    ("syu", "しゅ"),
    ("syo", "しょ"),
    ("cha", "ちゃ"),
    ("chu", "ちゅ"),
    ("cho", "ちょ"),
    ("cya", "ちゃ"),
    ("cyu", "ちゅ"),
    ("cyo", "ちょ"),
    ("tya", "ちゃ"),
    ("tyu", "ちゅ"),
    ("tyo", "ちょ"),
    ("nya", "にゃ"),
    ("nyu", "にゅ"),
    ("nyo", "にょ"),
    ("hya", "ひゃ"),
    ("hyu", "ひゅ"),
    ("hyo", "ひょ"),
    ("mya", "みゃ"),
    ("myu", "みゅ"),
    ("myo", "みょ"),
    ("rya", "りゃ"),
    ("ryu", "りゅ"),
    ("ryo", "りょ"),
    ("gya", "ぎゃ"),
    ("gyu", "ぎゅ"),
    ("gyo", "ぎょ"),
    ("bya", "びゃ"),
    ("byu", "びゅ"),
    ("byo", "びょ"),
    ("pya", "ぴゃ"),
    ("pyu", "ぴゅ"),
    ("pyo", "ぴょ"),
    ("jya", "じゃ"),
    ("jyu", "じゅ"),
    ("jyo", "じょ"),
    ("shi", "し"),
    ("chi", "ち"),
    ("tsu", "つ"),
    ("she", "しぇ"),
    ("che", "ちぇ"),
    ("je", "じぇ"),
    ("ja", "じゃ"),
    ("ju", "じゅ"),
    ("jo", "じょ"),
    ("fa", "ふぁ"),
    ("fi", "ふぃ"),
    ("fe", "ふぇ"),
    ("fo", "ふぉ"),
    ("va", "ゔぁ"),
    ("vi", "ゔぃ"),
    ("vu", "ゔ"),
    ("ve", "ゔぇ"),
    ("vo", "ゔぉ"),
    ("ka", "か"),
    ("ki", "き"),
    ("ku", "く"),
    ("ke", "け"),
    ("ko", "こ"),
    ("sa", "さ"),
    ("si", "し"),
    ("su", "す"),
    ("se", "せ"),
    ("so", "そ"),
    ("ta", "た"),
    ("ti", "ち"),
    ("tu", "つ"),
    ("te", "て"),
    ("to", "と"),
    ("na", "な"),
    ("ni", "に"),
    ("nu", "ぬ"),
    ("ne", "ね"),
    ("no", "の"),
    ("ha", "は"),
    ("hi", "ひ"),
    ("fu", "ふ"),
    ("hu", "ふ"),
    ("he", "へ"),
    ("ho", "ほ"),
    ("ma", "ま"),
    ("mi", "み"),
    ("mu", "む"),
    ("me", "め"),
    ("mo", "も"),
    ("ya", "や"),
    ("yu", "ゆ"),
    ("yo", "よ"),
    ("ra", "ら"),
    ("ri", "り"),
    ("ru", "る"),
    ("re", "れ"),
    ("ro", "ろ"),
    ("wa", "わ"),
    ("wo", "を"),
    ("ga", "が"),
    ("gi", "ぎ"),
    ("gu", "ぐ"),
    ("ge", "げ"),
    ("go", "ご"),
    ("za", "ざ"),
    ("zi", "じ"),
    ("ji", "じ"),
    ("zu", "ず"),
    ("ze", "ぜ"),
    ("zo", "ぞ"),
    ("da", "だ"),
    ("di", "ぢ"),
    ("du", "づ"),
    ("de", "で"),
    ("do", "ど"),
    ("ba", "ば"),
    ("bi", "び"),
    ("bu", "ぶ"),
    ("be", "べ"),
    ("bo", "ぼ"),
    ("pa", "ぱ"),
    ("pi", "ぴ"),
    ("pu", "ぷ"),
    ("pe", "ぺ"),
    ("po", "ぽ"),
    ("a", "あ"),
    ("i", "い"),
    ("u", "う"),
    ("e", "え"),
    ("o", "お"),
];

#[derive(Debug, PartialEq)]
pub enum Action {
    Switch(Side),
    ReplaceWithEnglish(Vec<RecordedKey>),
    NativeEnglishDoubleTap,
}

#[derive(Default)]
pub struct InputState {
    held: u8,
    used_with_other_key: bool,
    last_left_tap_ms: Option<u64>,
    typed: Vec<RecordedKey>,
    recording_blocked: bool,
    english_selected: bool,
    native_english_conversion: bool,
    last_left_tap_native: bool,
}

impl InputState {
    pub fn set_native_english_conversion(&mut self, enabled: bool) {
        self.native_english_conversion = enabled;
    }

    pub fn japanese_source_selected(&mut self, changed: bool) {
        self.english_selected = false;
        // Selecting an already-active source can leave its composition open.
        if changed {
            self.recording_blocked = false;
        }
    }

    pub fn flags_changed(
        &mut self,
        keycode: i64,
        now_ms: u64,
        command: bool,
        other_modifiers: bool,
    ) -> Option<Action> {
        if keycode != LEFT_COMMAND && keycode != RIGHT_COMMAND {
            if command || self.held != 0 {
                self.interrupt_recording();
            }
            return None;
        }
        if other_modifiers {
            self.interrupt_recording();
        }
        let action = self.command_changed(keycode, now_ms);
        if other_modifiers {
            // On key-down, suppress the newly held Command as well.
            self.interrupt_recording();
            None
        } else {
            action
        }
    }

    pub fn command_changed(&mut self, keycode: i64, now_ms: u64) -> Option<Action> {
        let mask = match keycode {
            LEFT_COMMAND => 1,
            RIGHT_COMMAND => 2,
            _ => return None,
        };
        if self.held & mask != 0 {
            self.held &= !mask;
            if self.used_with_other_key {
                self.last_left_tap_ms = None;
                return None;
            }
            if keycode == RIGHT_COMMAND {
                self.interrupt_recording();
                return Some(Action::Switch(Side::Japanese));
            }
            self.english_selected = true;
            let double = self
                .last_left_tap_ms
                .is_some_and(|last| now_ms.saturating_sub(last) <= DOUBLE_TAP.as_millis() as u64);
            if double && self.last_left_tap_native {
                // Google Japanese Input owns the marked text and its raw key
                // history. Let its native Eisu double tap commit that history.
                self.last_left_tap_ms = None;
                self.last_left_tap_native = false;
                self.typed.clear();
                return Some(Action::NativeEnglishDoubleTap);
            }
            if double && !self.typed.is_empty() {
                self.last_left_tap_ms = None;
                return Some(Action::ReplaceWithEnglish(std::mem::take(&mut self.typed)));
            }
            if self.last_left_tap_ms.is_some() {
                // An earlier English switch has expired. Its composition must
                // never become part of a later double-tap replacement.
                self.typed.clear();
            }
            self.last_left_tap_ms = Some(now_ms);
            self.last_left_tap_native = self.native_english_conversion;
            return Some(Action::Switch(Side::English));
        }
        if self.held == 0 {
            self.used_with_other_key = false;
        } else {
            self.interrupt_recording();
        }
        self.held |= mask;
        None
    }

    pub fn key_down(&mut self, keycode: i64, shift: bool, shortcut: bool) {
        // Home, End, Page Up/Down and the arrows can move the caret or select
        // text inside an unfinished IME composition.
        if self.held != 0 || shortcut || matches!(keycode, 115 | 116 | 119 | 121 | 123..=126) {
            self.interrupt_recording();
            return;
        }
        if self.last_left_tap_ms.take().is_some() {
            // Typing after the first left tap cancels its Japanese candidate.
            self.typed.clear();
        }
        match keycode {
            102 | 104 => {
                self.reset_recording();
                self.english_selected = keycode == 102;
            }
            51 | 117 => {
                // IMEs delete rendered characters, not physical keys. Without
                // observing the composition, its remaining extent is unknown.
                self.clear_candidate();
                self.recording_blocked = true;
            }
            36 | 48 | 49 | 53 | 76 => self.reset_recording(),
            0..=127 => {
                let key = RecordedKey {
                    keycode: keycode as u16,
                    shift,
                };
                if key.us_letter().is_none() {
                    self.clear_candidate();
                    return;
                }
                if self.recording_blocked || self.english_selected {
                    return;
                }
                if self.typed.len() == 128 {
                    // A sliding window can cut through a multi-key syllable.
                    self.typed.clear();
                    self.recording_blocked = true;
                    return;
                }
                self.typed.push(key);
            }
            _ => self.clear_candidate(),
        }
    }

    pub fn interrupt_recording(&mut self) {
        // Without a composition boundary, later keys may still edit the same
        // marked text and cannot be used to calculate a replacement range.
        self.recording_blocked |= !self.typed.is_empty();
        self.clear_candidate();
    }

    fn reset_recording(&mut self) {
        self.clear_candidate();
        self.recording_blocked = false;
    }

    fn clear_candidate(&mut self) {
        if self.held != 0 {
            self.used_with_other_key = true;
        }
        self.typed.clear();
        self.last_left_tap_ms = None;
        self.last_left_tap_native = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keycode(character: char) -> u16 {
        match character.to_ascii_lowercase() {
            'a' => 0,
            'b' => 11,
            'c' => 8,
            'd' => 2,
            'e' => 14,
            'f' => 3,
            'g' => 5,
            'h' => 4,
            'i' => 34,
            'j' => 38,
            'k' => 40,
            'l' => 37,
            'm' => 46,
            'n' => 45,
            'o' => 31,
            'p' => 35,
            'q' => 12,
            'r' => 15,
            's' => 1,
            't' => 17,
            'u' => 32,
            'v' => 9,
            'w' => 13,
            'x' => 7,
            'y' => 16,
            'z' => 6,
            _ => panic!("unsupported test character"),
        }
    }

    fn keys(text: &str) -> Vec<RecordedKey> {
        text.chars()
            .map(|character| RecordedKey {
                keycode: keycode(character),
                shift: character.is_ascii_uppercase(),
            })
            .collect()
    }

    fn tap(state: &mut InputState, key: i64, at: u64) -> Option<Action> {
        assert_eq!(state.flags_changed(key, at, true, false), None);
        state.flags_changed(key, at + 1, false, false)
    }

    #[test]
    fn single_commands_always_switch_to_the_expected_side() {
        let mut state = InputState::default();
        assert_eq!(
            tap(&mut state, LEFT_COMMAND, 0),
            Some(Action::Switch(Side::English))
        );
        assert_eq!(
            tap(&mut state, RIGHT_COMMAND, 100),
            Some(Action::Switch(Side::Japanese))
        );
        assert_eq!(
            tap(&mut state, RIGHT_COMMAND, 800),
            Some(Action::Switch(Side::Japanese))
        );
    }

    #[test]
    fn left_double_tap_replays_exact_physical_input() {
        let mut state = InputState::default();
        for keycode in [40, 31, 45, 45, 45, 34, 17, 4, 0] {
            state.key_down(keycode, false, false); // konnnitiha
        }
        assert_eq!(
            tap(&mut state, LEFT_COMMAND, 1000),
            Some(Action::Switch(Side::English))
        );
        assert_eq!(
            tap(&mut state, LEFT_COMMAND, 1200),
            Some(Action::ReplaceWithEnglish(vec![
                RecordedKey {
                    keycode: 40,
                    shift: false
                },
                RecordedKey {
                    keycode: 31,
                    shift: false
                },
                RecordedKey {
                    keycode: 45,
                    shift: false
                },
                RecordedKey {
                    keycode: 45,
                    shift: false
                },
                RecordedKey {
                    keycode: 45,
                    shift: false
                },
                RecordedKey {
                    keycode: 34,
                    shift: false
                },
                RecordedKey {
                    keycode: 17,
                    shift: false
                },
                RecordedKey {
                    keycode: 4,
                    shift: false
                },
                RecordedKey {
                    keycode: 0,
                    shift: false
                },
            ]))
        );
    }

    #[test]
    fn command_shortcuts_never_switch_or_convert() {
        let mut state = InputState::default();
        state.key_down(0, false, false);
        state.command_changed(LEFT_COMMAND, 0);
        state.key_down(0, false, true); // Command-A selects text.
        assert_eq!(state.command_changed(LEFT_COMMAND, 10), None);
        state.key_down(0, false, false);
        assert_eq!(
            tap(&mut state, LEFT_COMMAND, 100),
            Some(Action::Switch(Side::English))
        );
        assert_eq!(
            tap(&mut state, LEFT_COMMAND, 200),
            Some(Action::Switch(Side::English))
        );
    }

    #[test]
    fn rapid_right_taps_request_source_selection_even_after_a_click() {
        let mut state = InputState::default();
        let mut kana_timing = KanaKeyTiming::default();
        assert_eq!(
            tap(&mut state, RIGHT_COMMAND, 0),
            Some(Action::Switch(Side::Japanese))
        );
        assert!(kana_timing.reserve(1));
        assert_eq!(
            tap(&mut state, RIGHT_COMMAND, 100),
            Some(Action::Switch(Side::Japanese))
        );
        assert!(!kana_timing.reserve(101));
        state.interrupt_recording();
        state.key_down(123, true, false); // Shift+Left selects text.
        assert_eq!(
            tap(&mut state, RIGHT_COMMAND, 200),
            Some(Action::Switch(Side::Japanese))
        );
        assert!(!kana_timing.reserve(201));
        assert!(kana_timing.reserve(552));
    }

    #[test]
    fn kana_recovery_waits_after_a_physical_kana_or_monitoring_gap() {
        let mut state = InputState::default();
        let mut kana_timing = KanaKeyTiming::default();
        state.key_down(i64::from(JIS_KANA), false, false);
        kana_timing.observe(1_000);
        for now in [1_001, 1_499, 1_500, 1_550] {
            assert!(!kana_timing.reserve(now));
        }
        assert!(kana_timing.reserve(1_551));

        // Restart monitoring with an unknown last physical key.
        kana_timing.observe(2_000);
        assert!(!kana_timing.reserve(2_001));
        assert!(kana_timing.reserve(2_551));
    }

    #[test]
    fn google_activation_from_english_uses_native_kana_even_after_a_recent_switch() {
        let mut timing = KanaKeyTiming::default();
        timing.observe(1_000);
        assert_eq!(
            timing.native_action(1_010, false),
            NativeKanaAction::SendKana
        );
        assert_eq!(
            timing.native_action(1_100, true),
            NativeKanaAction::Suppress
        );
        timing.cancel_retry(); // A left Command or physical key.
        assert_eq!(
            timing.native_action(1_200, false),
            NativeKanaAction::SendKana
        );
        assert_eq!(
            timing.native_action(1_750, true),
            NativeKanaAction::Suppress
        );
    }

    #[test]
    fn repeated_right_taps_reconnect_an_already_selected_google_source() {
        let mut timing = KanaKeyTiming::default();
        assert_eq!(
            timing.native_action(1_000, true),
            NativeKanaAction::SendKana
        );
        for now in [1_100, 1_300, 1_500, 1_550] {
            assert_eq!(timing.native_action(now, true), NativeKanaAction::Suppress);
        }
        assert_eq!(
            timing.native_action(1_551, true),
            NativeKanaAction::Reselect
        );
        assert_eq!(
            timing.native_action(1_600, true),
            NativeKanaAction::Suppress
        );
        assert_eq!(
            timing.native_action(2_101, true),
            NativeKanaAction::Suppress
        );
    }

    #[test]
    fn google_reconnection_requires_a_retry_without_intervening_input() {
        let mut timing = KanaKeyTiming::default();
        assert_eq!(
            timing.native_action(1_000, true),
            NativeKanaAction::SendKana
        );
        timing.cancel_retry(); // Typing, click, selection or shortcut.
        assert_eq!(
            timing.native_action(1_551, true),
            NativeKanaAction::SendKana
        );
        assert_eq!(
            timing.native_action(3_052, true),
            NativeKanaAction::SendKana
        );
        assert_eq!(
            timing.native_action(3_800, true),
            NativeKanaAction::Reselect
        );
    }

    #[test]
    fn repeated_native_activation_waits_if_the_source_menu_has_not_updated() {
        let mut timing = KanaKeyTiming::default();
        assert_eq!(
            timing.native_action(1_000, false),
            NativeKanaAction::SendKana
        );
        for now in [1_001, 1_200, 1_550] {
            assert_eq!(timing.native_action(now, false), NativeKanaAction::Suppress);
        }
        assert_eq!(
            timing.native_action(1_551, false),
            NativeKanaAction::SendKana
        );
        timing.cancel_retry();
        assert_eq!(
            timing.native_action(1_600, false),
            NativeKanaAction::SendKana
        );
    }

    #[test]
    fn right_switch_discards_the_previous_conversion_history() {
        let mut state = InputState::default();
        for key in keys("aka") {
            state.key_down(key.keycode.into(), key.shift, false);
        }
        assert_eq!(
            tap(&mut state, RIGHT_COMMAND, 0),
            Some(Action::Switch(Side::Japanese))
        );
        assert_eq!(
            tap(&mut state, LEFT_COMMAND, 1_000),
            Some(Action::Switch(Side::English))
        );
        assert_eq!(
            tap(&mut state, LEFT_COMMAND, 1_100),
            Some(Action::Switch(Side::English))
        );
    }

    #[test]
    fn typing_after_an_english_switch_does_not_reinterpret_latin_as_kana() {
        let mut state = InputState::default();
        for key in keys("aka") {
            state.key_down(key.keycode.into(), key.shift, false);
        }
        assert_eq!(
            tap(&mut state, LEFT_COMMAND, 0),
            Some(Action::Switch(Side::English))
        );
        for key in keys("kya") {
            state.key_down(key.keycode.into(), key.shift, false);
        }
        assert_eq!(
            tap(&mut state, LEFT_COMMAND, 1_000),
            Some(Action::Switch(Side::English))
        );
        assert_eq!(
            tap(&mut state, LEFT_COMMAND, 1_100),
            Some(Action::Switch(Side::English))
        );
    }

    #[test]
    fn confirmed_conversion_and_punctuation_discard_history() {
        for boundary in [36, 76, 43, 47] {
            let mut state = InputState::default();
            for key in keys("aka") {
                state.key_down(key.keycode.into(), key.shift, false);
            }
            state.key_down(boundary, false, false);
            assert_eq!(
                tap(&mut state, LEFT_COMMAND, 0),
                Some(Action::Switch(Side::English))
            );
            assert_eq!(
                tap(&mut state, LEFT_COMMAND, 100),
                Some(Action::Switch(Side::English))
            );
        }
    }

    #[test]
    fn boundaries_clear_history_so_unrelated_text_is_never_replayed() {
        let mut state = InputState::default();
        state.key_down(0, false, false);
        state.key_down(49, false, false); // Space
        assert_eq!(
            tap(&mut state, LEFT_COMMAND, 0),
            Some(Action::Switch(Side::English))
        );
        assert_eq!(
            tap(&mut state, LEFT_COMMAND, 100),
            Some(Action::Switch(Side::English))
        );
    }

    #[test]
    fn navigation_during_a_composition_blocks_replacement_of_following_input() {
        for keycode in [115, 116, 119, 121, 123, 124, 125, 126] {
            for (shift, shortcut) in [(false, false), (true, false), (true, true)] {
                let mut state = InputState::default();
                for key in keys("aka") {
                    state.key_down(key.keycode.into(), false, false);
                }
                state.key_down(keycode, shift, shortcut);
                for key in keys("kya") {
                    state.key_down(key.keycode.into(), false, false);
                }
                assert_eq!(
                    tap(&mut state, LEFT_COMMAND, 0),
                    Some(Action::Switch(Side::English))
                );
                assert_eq!(
                    tap(&mut state, LEFT_COMMAND, 100),
                    Some(Action::Switch(Side::English)),
                    "keycode {keycode}, shift {shift}, shortcut {shortcut}"
                );
            }
        }
    }

    #[test]
    fn clicking_during_a_composition_blocks_recording_until_confirmation() {
        let mut state = InputState::default();
        for key in keys("aka") {
            state.key_down(key.keycode.into(), false, false);
        }
        state.interrupt_recording();
        for key in keys("kya") {
            state.key_down(key.keycode.into(), false, false);
        }
        assert!(state.typed.is_empty());

        state.key_down(36, false, false); // Return confirms the current input.
        for key in keys("kya") {
            state.key_down(key.keycode.into(), false, false);
        }
        tap(&mut state, LEFT_COMMAND, 0);
        assert_eq!(
            tap(&mut state, LEFT_COMMAND, 100),
            Some(Action::ReplaceWithEnglish(keys("kya")))
        );
    }

    #[test]
    fn moving_or_selecting_committed_text_allows_recording_fresh_input() {
        let mut state = InputState::default();
        state.interrupt_recording(); // Click in an existing text field.
        state.key_down(123, true, false); // Shift+Left selects committed text.
        for key in keys("kya") {
            state.key_down(key.keycode.into(), false, false);
        }
        tap(&mut state, LEFT_COMMAND, 0);
        assert_eq!(
            tap(&mut state, LEFT_COMMAND, 100),
            Some(Action::ReplaceWithEnglish(keys("kya")))
        );
    }

    #[test]
    fn delete_cancels_replacement_even_with_pending_latin_input() {
        let mut state = InputState::default();
        state.key_down(0, false, false);
        state.key_down(11, true, false);
        state.key_down(51, false, false);
        assert_eq!(
            tap(&mut state, LEFT_COMMAND, 0),
            Some(Action::Switch(Side::English))
        );
        assert_eq!(
            tap(&mut state, LEFT_COMMAND, 100),
            Some(Action::Switch(Side::English))
        );
    }

    #[test]
    fn physical_romaji_has_the_expected_hiragana() {
        let keys = |codes: &[u16]| {
            codes
                .iter()
                .map(|&keycode| RecordedKey {
                    keycode,
                    shift: false,
                })
                .collect::<Vec<_>>()
        };
        for (codes, expected) in [
            (&[0, 40, 0][..], "あか"),
            (&[17, 17, 14][..], "って"),
            (&[40, 31, 45, 45, 34, 17, 34, 4, 0][..], "こんにちは"),
            (&[40, 16, 31, 32][..], "きょう"),
        ] {
            let roman = roman_text(&keys(codes)).unwrap();
            assert_eq!(hiragana_text(&roman).as_deref(), Some(expected));
        }
    }

    #[test]
    fn physical_keys_produce_the_exact_roman_replacement_text() {
        let keys = [
            RecordedKey {
                keycode: 0,
                shift: false,
            },
            RecordedKey {
                keycode: 40,
                shift: true,
            },
            RecordedKey {
                keycode: 0,
                shift: false,
            },
        ];
        assert_eq!(roman_text(&keys).as_deref(), Some("aKa"));
    }

    #[test]
    fn double_tap_boundary_is_inclusive_and_late_taps_are_single() {
        let mut state = InputState::default();
        state.key_down(0, false, false);
        assert_eq!(
            tap(&mut state, LEFT_COMMAND, 0),
            Some(Action::Switch(Side::English))
        );
        assert!(matches!(
            tap(&mut state, LEFT_COMMAND, DOUBLE_TAP.as_millis() as u64),
            Some(Action::ReplaceWithEnglish(_))
        ));

        tap(&mut state, RIGHT_COMMAND, 800);
        state.key_down(0, false, false);
        assert_eq!(
            tap(&mut state, LEFT_COMMAND, 1_000),
            Some(Action::Switch(Side::English))
        );
        assert_eq!(
            tap(
                &mut state,
                LEFT_COMMAND,
                1_000 + DOUBLE_TAP.as_millis() as u64 + 2
            ),
            Some(Action::Switch(Side::English))
        );
    }

    #[test]
    fn empty_history_never_creates_a_replacement() {
        let mut state = InputState::default();
        assert_eq!(
            tap(&mut state, LEFT_COMMAND, 0),
            Some(Action::Switch(Side::English))
        );
        assert_eq!(
            tap(&mut state, LEFT_COMMAND, 100),
            Some(Action::Switch(Side::English))
        );
    }

    #[test]
    fn exactly_128_keys_can_still_be_replaced() {
        let mut state = InputState::default();
        for _ in 0..128 {
            state.key_down(0, false, false);
        }
        assert_eq!(
            tap(&mut state, LEFT_COMMAND, 0),
            Some(Action::Switch(Side::English))
        );
        let Some(Action::ReplaceWithEnglish(keys)) = tap(&mut state, LEFT_COMMAND, 100) else {
            panic!("expected replacement");
        };
        assert_eq!(keys.len(), 128);
    }

    #[test]
    fn simultaneous_commands_do_not_trigger_a_switch() {
        let mut state = InputState::default();
        assert_eq!(state.command_changed(LEFT_COMMAND, 0), None);
        assert_eq!(state.command_changed(RIGHT_COMMAND, 1), None);
        assert_eq!(state.command_changed(RIGHT_COMMAND, 2), None);
        assert_eq!(state.command_changed(LEFT_COMMAND, 3), None);
    }

    #[test]
    fn romaji_text_handles_n_gemination_and_compound_kana() {
        for (roman, kana) in [
            ("kan", "かん"),
            ("nn", "ん"),
            ("konnnitiha", "こんにちは"),
            ("kanna", "かんな"),
            ("tte", "って"),
            ("kitte", "きって"),
            ("gakkou", "がっこう"),
            ("shashin", "しゃしん"),
        ] {
            assert_eq!(hiragana_text(roman).as_deref(), Some(kana), "{roman}");
        }
    }

    #[test]
    fn mixed_latin_and_kana_output_uses_full_width_latin() {
        assert_eq!(hiragana_text("kfa").as_deref(), Some("ｋふぁ"));
        assert_eq!(hiragana_text("q").as_deref(), Some("ｑ"));
    }

    #[test]
    fn small_kana_and_extended_syllables_have_the_correct_length() {
        for (roman, kana) in [
            ("xa", "ぁ"),
            ("la", "ぁ"),
            ("xi", "ぃ"),
            ("li", "ぃ"),
            ("xu", "ぅ"),
            ("lu", "ぅ"),
            ("xe", "ぇ"),
            ("le", "ぇ"),
            ("xo", "ぉ"),
            ("lo", "ぉ"),
            ("xya", "ゃ"),
            ("lya", "ゃ"),
            ("xyu", "ゅ"),
            ("lyu", "ゅ"),
            ("xyo", "ょ"),
            ("lyo", "ょ"),
            ("xtu", "っ"),
            ("ltu", "っ"),
            ("xtsu", "っ"),
            ("ltsu", "っ"),
            ("xwa", "ゎ"),
            ("lwa", "ゎ"),
            ("xka", "ヵ"),
            ("lka", "ヵ"),
            ("xke", "ヶ"),
            ("lke", "ヶ"),
            ("xn", "ん"),
            ("thi", "てぃ"),
            ("dhi", "でぃ"),
            ("dhu", "でゅ"),
            ("tsa", "つぁ"),
            ("tsi", "つぃ"),
            ("tse", "つぇ"),
            ("tso", "つぉ"),
            ("wi", "うぃ"),
            ("we", "うぇ"),
            ("whu", "う"),
            ("qa", "くぁ"),
            ("qi", "くぃ"),
            ("qu", "く"),
            ("gwa", "ぐぁ"),
            ("she", "しぇ"),
            ("che", "ちぇ"),
            ("dya", "ぢゃ"),
            ("dyu", "ぢゅ"),
            ("dyo", "ぢょ"),
            ("fyu", "ふゅ"),
            ("vya", "ゔゃ"),
            ("hwyu", "ふゅ"),
            ("texisuto", "てぃすと"),
            ("maxtucha", "まっちゃ"),
        ] {
            assert_eq!(
                hiragana_text(roman).as_deref(),
                Some(kana),
                "{roman} → {kana}"
            );
        }
    }

    #[test]
    fn delete_discards_composition_instead_of_popping_one_physical_key() {
        for delete in [51, 117] {
            let mut state = InputState::default();
            for key in keys("ka") {
                state.key_down(key.keycode.into(), key.shift, false);
            }
            state.key_down(delete, false, false);
            state.key_down(123, false, false); // Moving again cannot recover the composition.
            state.key_down(0, false, false);
            assert_eq!(
                tap(&mut state, LEFT_COMMAND, 0),
                Some(Action::Switch(Side::English))
            );
            assert_eq!(
                tap(&mut state, LEFT_COMMAND, 100),
                Some(Action::Switch(Side::English))
            );
        }
    }

    #[test]
    fn overlapping_commands_do_not_turn_the_final_release_into_a_new_press() {
        let mut state = InputState::default();
        for (key, time) in [
            (LEFT_COMMAND, 0),
            (RIGHT_COMMAND, 1),
            (LEFT_COMMAND, 2),
            (RIGHT_COMMAND, 3),
        ] {
            assert_eq!(state.command_changed(key, time), None);
        }
        assert_eq!(
            tap(&mut state, RIGHT_COMMAND, 100),
            Some(Action::Switch(Side::Japanese))
        );
        assert_eq!(
            tap(&mut state, LEFT_COMMAND, 200),
            Some(Action::Switch(Side::English))
        );
    }

    #[test]
    fn clicking_while_command_is_held_cancels_the_single_tap() {
        let mut state = InputState::default();
        assert_eq!(state.command_changed(LEFT_COMMAND, 0), None);
        state.interrupt_recording(); // Mouse down, including Command-click.
        assert_eq!(state.command_changed(LEFT_COMMAND, 10), None);
    }

    #[test]
    fn overflowing_a_composition_disables_replacement_until_a_boundary() {
        let mut state = InputState::default();
        for key in keys(&"ka".repeat(65)) {
            state.key_down(key.keycode.into(), key.shift, false);
        }
        assert_eq!(
            tap(&mut state, LEFT_COMMAND, 0),
            Some(Action::Switch(Side::English))
        );
        assert_eq!(
            tap(&mut state, LEFT_COMMAND, 100),
            Some(Action::Switch(Side::English))
        );
    }

    #[test]
    fn unsupported_physical_input_fails_safely() {
        assert_eq!(
            roman_text(&[RecordedKey {
                keycode: 49,
                shift: false
            }]),
            None
        );
    }

    #[test]
    fn consecutive_n_pairs_commit_only_one_character_per_pair() {
        for (roman, kana) in [
            ("nnka", "んか"),
            ("nnn", "んん"),
            ("nnnn", "んん"),
            ("kannpai", "かんぱい"),
            ("konnnitiha", "こんにちは"),
            ("kanna", "かんな"),
            ("konnya", "こんにゃ"),
        ] {
            assert_eq!(hiragana_text(roman).as_deref(), Some(kana), "{roman}");
        }
    }

    #[test]
    fn alphabetic_symbol_shortcuts_use_the_expected_arrows() {
        for (roman, arrow) in [("zh", "←"), ("zj", "↓"), ("zk", "↑"), ("zl", "→")] {
            assert_eq!(hiragana_text(roman).as_deref(), Some(arrow));
        }
        assert_eq!(hiragana_text("kazh").as_deref(), Some("か←"));
    }

    #[test]
    fn all_overlapping_command_orders_recover_for_the_next_single_tap() {
        for (first, second) in [(LEFT_COMMAND, RIGHT_COMMAND), (RIGHT_COMMAND, LEFT_COMMAND)] {
            for release_first in [first, second] {
                let release_second = if release_first == first {
                    second
                } else {
                    first
                };
                let mut state = InputState::default();
                for (time, key) in [first, second, release_first, release_second]
                    .into_iter()
                    .enumerate()
                {
                    assert_eq!(state.command_changed(key, time as u64), None);
                }
                assert_eq!(
                    tap(&mut state, LEFT_COMMAND, 100),
                    Some(Action::Switch(Side::English))
                );
                assert_eq!(
                    tap(&mut state, RIGHT_COMMAND, 200),
                    Some(Action::Switch(Side::Japanese))
                );
            }
        }
    }

    #[test]
    fn repeated_conversions_preserve_text_and_timing_boundaries() {
        // Reuse one state across 5,520 conversions, including left/right
        // switches, successful replacements, and expired double taps.
        let mut state = InputState::default();
        let mut now = 1_000;
        for delay in 1..=552 {
            for (roman, kana) in [
                ("aka", "あか"),
                ("tte", "って"),
                ("konnnitiha", "こんにちは"),
                ("gakkou", "がっこう"),
                ("shashin", "しゃしん"),
                ("maxtucha", "まっちゃ"),
                ("thi", "てぃ"),
                ("kfa", "ｋふぁ"),
                ("nnka", "んか"),
                ("xya", "ゃ"),
            ] {
                assert_eq!(
                    tap(&mut state, RIGHT_COMMAND, now),
                    Some(Action::Switch(Side::Japanese))
                );
                state.japanese_source_selected(true);
                let recorded = keys(roman);
                for key in &recorded {
                    state.key_down(key.keycode.into(), key.shift, false);
                }
                assert_eq!(
                    tap(&mut state, LEFT_COMMAND, now + 10),
                    Some(Action::Switch(Side::English))
                );
                let action = tap(&mut state, LEFT_COMMAND, now + 10 + delay);
                if delay <= 550 {
                    assert_eq!(
                        action,
                        Some(Action::ReplaceWithEnglish(recorded.clone())),
                        "{roman}, {delay}ms"
                    );
                    let replacement = roman_text(&recorded).unwrap();
                    assert_eq!(replacement, roman);
                    assert_eq!(hiragana_text(&replacement).as_deref(), Some(kana));
                } else {
                    assert_eq!(action, Some(Action::Switch(Side::English)));
                }
                now += 2_000;
            }
        }
    }

    #[test]
    fn deletion_and_overflow_stay_blocked_until_a_boundary() {
        for overflow in [false, true] {
            let mut state = InputState::default();
            for _ in 0..if overflow { 129 } else { 1 } {
                state.key_down(0, false, false);
            }
            if !overflow {
                state.key_down(51, false, false);
            }
            for key in keys("kya") {
                state.key_down(key.keycode.into(), key.shift, false);
            }
            assert!(state.typed.is_empty());
            state.key_down(49, false, false);
            for key in keys("aka") {
                state.key_down(key.keycode.into(), key.shift, false);
            }
            tap(&mut state, LEFT_COMMAND, 0);
            assert_eq!(
                tap(&mut state, LEFT_COMMAND, 100),
                Some(Action::ReplaceWithEnglish(keys("aka")))
            );
        }
    }

    #[test]
    fn japanese_switch_resumes_recording_after_english_and_blocked_input() {
        for japanese_key in [RIGHT_COMMAND, 104] {
            let mut state = InputState::default();
            tap(&mut state, LEFT_COMMAND, 0);
            state.key_down(51, false, false);
            if japanese_key == RIGHT_COMMAND {
                tap(&mut state, RIGHT_COMMAND, 100);
                state.japanese_source_selected(true);
            } else {
                state.key_down(japanese_key, false, false);
            }
            for key in keys("aka") {
                state.key_down(key.keycode.into(), key.shift, false);
            }
            tap(&mut state, LEFT_COMMAND, 200);
            assert_eq!(
                tap(&mut state, LEFT_COMMAND, 300),
                Some(Action::ReplaceWithEnglish(keys("aka")))
            );
        }
    }

    #[test]
    fn failed_japanese_source_selection_does_not_record_english_input() {
        let mut state = InputState::default();
        tap(&mut state, LEFT_COMMAND, 0);
        assert_eq!(
            tap(&mut state, RIGHT_COMMAND, 100),
            Some(Action::Switch(Side::Japanese))
        );
        for key in keys("aka") {
            state.key_down(key.keycode.into(), false, false);
        }
        assert!(state.typed.is_empty());
    }

    #[test]
    fn selecting_the_current_japanese_source_does_not_resume_an_interrupted_composition() {
        let mut state = InputState::default();
        for key in keys("aka") {
            state.key_down(key.keycode.into(), false, false);
        }
        tap(&mut state, RIGHT_COMMAND, 0);
        state.japanese_source_selected(false);
        state.key_down(0, false, false);
        assert!(state.typed.is_empty());

        state.key_down(36, false, false); // Return confirms the current composition.
        state.key_down(0, false, false);
        assert_eq!(state.typed, keys("a"));
    }

    #[test]
    fn command_modifier_chords_discard_existing_candidates() {
        for side in [LEFT_COMMAND, RIGHT_COMMAND] {
            for modifier in [56, 59, 58] {
                // Shift, Control, Option.
                for modifier_first in [false, true] {
                    let mut state = InputState::default();
                    for key in keys("aka") {
                        state.key_down(key.keycode.into(), key.shift, false);
                    }
                    if modifier_first {
                        assert_eq!(state.flags_changed(modifier, 0, false, true), None);
                        assert_eq!(state.flags_changed(side, 1, true, true), None);
                    } else {
                        assert_eq!(state.flags_changed(side, 0, true, false), None);
                        assert_eq!(state.flags_changed(modifier, 1, true, true), None);
                    }
                    assert_eq!(state.flags_changed(side, 2, false, true), None);
                    assert_eq!(state.flags_changed(modifier, 3, false, false), None);
                    assert_eq!(
                        tap(&mut state, LEFT_COMMAND, 100),
                        Some(Action::Switch(Side::English))
                    );
                    assert_eq!(
                        tap(&mut state, LEFT_COMMAND, 200),
                        Some(Action::Switch(Side::English))
                    );
                }
            }
        }
    }

    #[test]
    fn google_double_tap_uses_native_conversion_without_a_length_estimate() {
        for roman in ["", "konnnitiha", "nnya", "Kya", "gakkou", "lto"] {
            for delay in [1, 200, 499, 500, 550, 551] {
                let mut state = InputState::default();
                state.set_native_english_conversion(true);
                for key in keys(roman) {
                    state.key_down(key.keycode.into(), key.shift, false);
                }
                assert_eq!(
                    tap(&mut state, LEFT_COMMAND, 0),
                    Some(Action::Switch(Side::English))
                );
                // The first Eisu may select a different input source. Keep the
                // original provider attached to this double-tap candidate.
                state.set_native_english_conversion(false);
                let expected = if delay <= 550 {
                    Action::NativeEnglishDoubleTap
                } else {
                    Action::Switch(Side::English)
                };
                assert_eq!(
                    tap(&mut state, LEFT_COMMAND, delay),
                    Some(expected),
                    "{roman}, {delay}ms"
                );
            }
        }
    }

    #[test]
    fn google_native_conversion_does_not_depend_on_the_recorded_word() {
        let mut state = InputState::default();
        state.set_native_english_conversion(true);
        for _ in 0..129 {
            state.key_down(0, false, false);
        }
        state.key_down(51, false, false);
        assert!(state.typed.is_empty());
        tap(&mut state, LEFT_COMMAND, 0);
        assert_eq!(
            tap(&mut state, LEFT_COMMAND, 100),
            Some(Action::NativeEnglishDoubleTap)
        );
    }

    #[test]
    fn boundaries_cancel_a_pending_google_native_conversion() {
        for boundary in [36, 49, 51, 123] {
            let mut state = InputState::default();
            state.set_native_english_conversion(true);
            tap(&mut state, LEFT_COMMAND, 0);
            state.key_down(boundary, false, false);
            assert_eq!(
                tap(&mut state, LEFT_COMMAND, 100),
                Some(Action::Switch(Side::English))
            );
        }
        let mut state = InputState::default();
        state.set_native_english_conversion(true);
        tap(&mut state, LEFT_COMMAND, 0);
        state.interrupt_recording(); // Focus moved by a click.
        assert_eq!(
            tap(&mut state, LEFT_COMMAND, 100),
            Some(Action::Switch(Side::English))
        );
    }

    #[test]
    fn shifted_input_does_not_predict_kana_for_replacement() {
        for roman in ["Ka", "Kya", "KANJI", "aKa"] {
            assert_eq!(hiragana_text(roman), None);
            assert_eq!(roman_text(&keys(roman)).as_deref(), Some(roman));
        }
    }
}
