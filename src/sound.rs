//! A speaker's sound settings: tone, and for home theatre the television
//! modes, along with the two things set on whatever it is playing with:
//! crossfade and the sleep timer.

use crate::xml;

/// What a speaker says about how it is set up to sound.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SoundSettings {
    /// −10 to 10.
    pub bass: i8,
    /// −10 to 10.
    pub treble: i8,
    pub loudness: bool,
    /// Quietens loud passages. `None` on speakers that are not home theatre.
    pub night_mode: Option<bool>,
    /// Brings voices forward. `None` on speakers that are not home theatre.
    pub speech_enhancement: Option<bool>,
    /// −15 to 15. `None` when the room has no subwoofer.
    pub sub_level: Option<i8>,
    pub crossfade: bool,
    /// Minutes until the room stops playing, when a sleep timer is running.
    pub sleep_minutes: Option<u32>,
}

/// One change to a speaker's sound.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SoundChange {
    Bass(i8),
    Treble(i8),
    Loudness(bool),
    NightMode(bool),
    SpeechEnhancement(bool),
    SubLevel(i8),
}

impl SoundChange {
    /// Makes the change to a copy of the settings held locally.
    pub fn apply(self, settings: &mut SoundSettings) {
        match self {
            Self::Bass(level) => settings.bass = level,
            Self::Treble(level) => settings.treble = level,
            Self::Loudness(on) => settings.loudness = on,
            Self::NightMode(on) => settings.night_mode = Some(on),
            Self::SpeechEnhancement(on) => settings.speech_enhancement = Some(on),
            Self::SubLevel(level) => settings.sub_level = Some(level),
        }
    }

    /// Whether two changes are to the same setting, so that only the later
    /// one needs sending.
    pub fn same_setting(self, other: Self) -> bool {
        std::mem::discriminant(&self) == std::mem::discriminant(&other)
    }

    /// The name RenderingControl's `SetEQ` knows a home theatre setting by,
    /// and the value to give it. `None` for tone, which has calls of its own.
    pub fn eq(self) -> Option<(&'static str, i32)> {
        match self {
            Self::NightMode(on) => Some((NIGHT_MODE, i32::from(on))),
            Self::SpeechEnhancement(on) => Some((SPEECH_ENHANCEMENT, i32::from(on))),
            Self::SubLevel(level) => Some((SUB_LEVEL, i32::from(level.clamp(-15, 15)))),
            Self::Bass(_) | Self::Treble(_) | Self::Loudness(_) => None,
        }
    }
}

pub const NIGHT_MODE: &str = "NightMode";
pub const SPEECH_ENHANCEMENT: &str = "DialogLevel";
pub const SUB_LEVEL: &str = "SubGain";

/// The lengths a sleep timer is offered in, in minutes.
pub const SLEEP_CHOICES: [u32; 5] = [15, 30, 45, 60, 90];

/// The number in one element of a response, such as `CurrentBass`.
pub fn number(response: &str, element: &str) -> Option<i32> {
    xml::element(response, element)?.trim().parse().ok()
}

/// A flag in one element of a response. Speakers say `1` and `0`.
pub fn flag(response: &str, element: &str) -> Option<bool> {
    match xml::element(response, element)?.trim() {
        "1" | "true" => Some(true),
        "0" | "false" => Some(false),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_are_read_from_responses() {
        let response = "<u:GetBassResponse><CurrentBass>-3</CurrentBass></u:GetBassResponse>";
        assert_eq!(number(response, "CurrentBass"), Some(-3));
        assert_eq!(number(response, "CurrentTreble"), None);
        assert_eq!(
            flag("<CurrentLoudness>1</CurrentLoudness>", "CurrentLoudness"),
            Some(true)
        );
        assert_eq!(
            flag("<CurrentValue>0</CurrentValue>", "CurrentValue"),
            Some(false)
        );
        assert_eq!(
            flag("<CurrentValue>maybe</CurrentValue>", "CurrentValue"),
            None
        );
    }

    #[test]
    fn changes_apply_locally_and_know_their_setting() {
        let mut settings = SoundSettings::default();
        SoundChange::Bass(4).apply(&mut settings);
        SoundChange::NightMode(true).apply(&mut settings);
        assert_eq!(settings.bass, 4);
        assert_eq!(settings.night_mode, Some(true));

        assert!(SoundChange::Bass(1).same_setting(SoundChange::Bass(9)));
        assert!(!SoundChange::Bass(1).same_setting(SoundChange::Treble(1)));
        assert_eq!(SoundChange::SubLevel(40).eq(), Some(("SubGain", 15)));
        assert_eq!(
            SoundChange::SpeechEnhancement(true).eq(),
            Some(("DialogLevel", 1))
        );
        assert_eq!(SoundChange::Loudness(true).eq(), None);
    }
}
