//! The sound page: one speaker's tone and home theatre settings, the sleep
//! timer and crossfade of whatever it is playing with, and the loudest
//! Sonibar will set it.

use gpui_kit::component::slider::{Slider, SliderEvent, SliderState};
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, AppContext as _, Context, Entity, InteractiveElement as _, IntoElement,
    ParentElement as _, SharedString, StatefulInteractiveElement as _, Styled as _, Subscription,
    TestSupportExt as _, Window, div, px, rgb,
};

use super::glass::{self, Glass};
use super::{Page, PopoverView, single};
use crate::model::SpeakerId;
use crate::settings::{Appearance, LOWEST_VOLUME_LIMIT};
use crate::sonos::Command;
use crate::sound::{SLEEP_CHOICES, SoundChange, SoundSettings};

/// The sliders on the sound page, and the speaker they are for.
pub(super) struct SoundControls {
    pub(super) speaker: SpeakerId,
    bass: Dial,
    treble: Dial,
    sub: Dial,
    limit: Dial,
}

/// A slider that reports whole numbers.
struct Dial {
    state: Entity<SliderState>,
    _subscription: Subscription,
}

impl Dial {
    fn new(
        (min, max): (i32, i32),
        value: i32,
        cx: &mut Context<PopoverView>,
        changed: impl Fn(&mut PopoverView, i32, &mut Context<PopoverView>) + 'static,
    ) -> Self {
        let state = cx.new(|_| {
            SliderState::new()
                .min(min as f32)
                .max(max as f32)
                .step(1.0)
                .default_value(value as f32)
        });
        let subscription = cx.subscribe(&state, move |this, _, event: &SliderEvent, cx| {
            let (SliderEvent::Change(value) | SliderEvent::Release(value)) = event;
            changed(this, single(*value).round() as i32, cx);
        });
        Self {
            state,
            _subscription: subscription,
        }
    }

    /// Moves the thumb to a value that came from somewhere else.
    fn show(&self, value: i32, window: &mut Window, cx: &mut Context<PopoverView>) {
        if single(self.state.read(cx).value()).round() as i32 != value {
            self.state
                .update(cx, |state, cx| state.set_value(value as f32, window, cx));
        }
    }
}

impl PopoverView {
    pub(super) fn open_sound(
        &mut self,
        speaker: &SpeakerId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.choose_sound_speaker(speaker, cx);
        self.show(Page::Sound, window, cx);
    }

    /// Points the sound page at a speaker, and asks it how it is set.
    fn choose_sound_speaker(&mut self, speaker: &SpeakerId, cx: &mut Context<Self>) {
        let settings = self
            .household
            .read(cx)
            .sound(speaker)
            .cloned()
            .unwrap_or_default();
        let limit = Appearance::settings(cx).volume_limit(speaker);

        // Each dial sends only a value the speaker does not already have, so
        // that being moved to match the speaker does not echo back to it.
        let tone = |read: fn(&SoundSettings) -> i32, change: fn(i8) -> SoundChange| {
            move |this: &mut Self, value: i32, cx: &mut Context<Self>| {
                let Some(speaker) = this.sound.as_ref().map(|sound| sound.speaker.clone()) else {
                    return;
                };
                let current = this.household.read(cx).sound(&speaker).map(read);
                if current.is_some_and(|current| current != value) {
                    this.send(Command::SetSound(speaker, change(value as i8)), cx);
                }
            }
        };

        self.sound = Some(SoundControls {
            speaker: speaker.clone(),
            bass: Dial::new(
                (-10, 10),
                i32::from(settings.bass),
                cx,
                tone(|settings| i32::from(settings.bass), SoundChange::Bass),
            ),
            treble: Dial::new(
                (-10, 10),
                i32::from(settings.treble),
                cx,
                tone(|settings| i32::from(settings.treble), SoundChange::Treble),
            ),
            sub: Dial::new(
                (-15, 15),
                i32::from(settings.sub_level.unwrap_or(0)),
                cx,
                tone(
                    |settings| i32::from(settings.sub_level.unwrap_or(0)),
                    SoundChange::SubLevel,
                ),
            ),
            limit: Dial::new(
                (i32::from(LOWEST_VOLUME_LIMIT), 100),
                i32::from(limit),
                cx,
                |this, value, cx| {
                    let Some(speaker) = this.sound.as_ref().map(|sound| sound.speaker.clone())
                    else {
                        return;
                    };
                    let limit = value.clamp(0, 100) as u8;
                    if Appearance::settings(cx).volume_limit(&speaker) != limit {
                        Appearance::update(cx, |settings| {
                            settings.set_volume_limit(&speaker, limit);
                        });
                    }
                },
            ),
        });
        self.send(Command::LoadSound(speaker.clone()), cx);
        cx.notify();
    }

    /// Brings the dials into line with what the speaker has said.
    pub(super) fn sync_sound(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(controls) = &self.sound else {
            return;
        };
        let Some(settings) = self.household.read(cx).sound(&controls.speaker).cloned() else {
            return;
        };
        controls.bass.show(i32::from(settings.bass), window, cx);
        controls.treble.show(i32::from(settings.treble), window, cx);
        if let Some(level) = settings.sub_level {
            controls.sub.show(i32::from(level), window, cx);
        }
    }

    pub(super) fn render_sound(&self, glass: &Glass, cx: &mut Context<Self>) -> AnyElement {
        let page = v_flex()
            .id("sound-page")
            .test_support()
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .gap_2()
            .px_3()
            .pb_3();
        let Some(controls) = &self.sound else {
            return page.into_any_element();
        };
        let speaker = controls.speaker.clone();
        let household = self.household.read(cx);
        let settings = household.sound(&speaker).cloned();
        // The speakers playing with this one each have a sound of their own.
        let together: Vec<(SpeakerId, String)> = household
            .rooms()
            .iter()
            .find(|room| room.contains(&speaker))
            .filter(|room| room.is_grouped())
            .map(|room| {
                room.members
                    .iter()
                    .map(|member| (member.id.clone(), member.name.clone()))
                    .collect()
            })
            .unwrap_or_default();
        let limit = Appearance::settings(cx).volume_limit(&speaker);

        let chips: Vec<AnyElement> = together
            .into_iter()
            .enumerate()
            .map(|(index, (id, name))| {
                let chip = glass::chip(("sound-speaker", index), name, glass);
                if id == speaker {
                    glass::chosen(chip, glass)
                } else {
                    chip
                }
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.choose_sound_speaker(&id, cx);
                }))
                .into_any_element()
            })
            .collect();
        let page = page.when(!chips.is_empty(), |page| {
            page.child(
                glass::panel(glass)
                    .flex()
                    .flex_wrap()
                    .gap_1p5()
                    .p_2()
                    .children(chips),
            )
        });

        let dial = |name: &'static str, dial: &Dial, value: String| {
            h_flex()
                .items_center()
                .gap_3()
                .h(px(34.0))
                .child(
                    div()
                        .w(px(72.0))
                        .flex_none()
                        .text_size(px(13.0))
                        .text_color(glass.text)
                        .child(name),
                )
                .child(
                    Slider::new(&dial.state)
                        .accessibility_label(name)
                        .bg(glass.accent)
                        .text_color(rgb(0xFFFFFF))
                        .flex_1(),
                )
                .child(
                    div()
                        .w(px(52.0))
                        .flex_none()
                        .text_size(px(11.0))
                        .text_right()
                        .text_color(glass.text_dim)
                        .child(value),
                )
        };
        let signed = |level: i8| match level {
            0 => "0".to_owned(),
            level => format!("{level:+}"),
        };
        let switch = |id: &'static str,
                      title: &'static str,
                      detail: &'static str,
                      on: bool,
                      command: Command,
                      cx: &mut Context<Self>| {
            glass::setting_row(glass, title, detail).child(
                glass::toggle(id, title, on, glass)
                    .on_click(cx.listener(move |this, _, _, cx| this.send(command.clone(), cx))),
            )
        };
        let card = || glass::panel(glass).flex().flex_col().gap_1().px_3().py_2();
        let limit_card = card().child(dial(
            "Loudest",
            &controls.limit,
            if limit >= 100 {
                "No limit".to_owned()
            } else {
                limit.to_string()
            },
        ));

        let Some(settings) = settings else {
            // The limit is Sonibar's own, so it does not wait on the speaker.
            return page
                .child(
                    h_flex()
                        .justify_center()
                        .py_6()
                        .child(Spinner::new().color(glass.text_dim)),
                )
                .child(glass::section_label(glass, "Volume limit").pt_2())
                .child(limit_card)
                .into_any_element();
        };

        let tone = card()
            .child(dial("Bass", &controls.bass, signed(settings.bass)))
            .child(dial("Treble", &controls.treble, signed(settings.treble)))
            .child(switch(
                "loudness",
                "Loudness",
                "Fuller sound at low volume.",
                settings.loudness,
                Command::SetSound(speaker.clone(), SoundChange::Loudness(!settings.loudness)),
                cx,
            ));

        let home_theatre = (settings.night_mode.is_some()
            || settings.speech_enhancement.is_some()
            || settings.sub_level.is_some())
        .then(|| {
            card()
                .when_some(settings.night_mode, |card, on| {
                    card.child(switch(
                        "night-mode",
                        "Night sound",
                        "Quietens loud passages.",
                        on,
                        Command::SetSound(speaker.clone(), SoundChange::NightMode(!on)),
                        cx,
                    ))
                })
                .when_some(settings.speech_enhancement, |card, on| {
                    card.child(switch(
                        "speech-enhancement",
                        "Speech enhancement",
                        "Brings voices forward.",
                        on,
                        Command::SetSound(speaker.clone(), SoundChange::SpeechEnhancement(!on)),
                        cx,
                    ))
                })
                .when_some(settings.sub_level, |card, level| {
                    card.child(dial("Sub level", &controls.sub, signed(level)))
                })
        });

        let sleep_choice = |minutes: u32, label: &'static str, cx: &mut Context<Self>| {
            let chosen = settings.sleep_minutes.unwrap_or(0) == minutes;
            let speaker = speaker.clone();
            glass::segment(
                SharedString::from(format!("sleep-{minutes}")),
                label,
                chosen,
                glass,
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                this.send(Command::SetSleepTimer(speaker.clone(), minutes), cx);
            }))
        };
        const SLEEP_LABELS: [&str; 5] = ["15", "30", "45", "60", "90"];
        let mut sleep_choices = vec![sleep_choice(0, "Off", cx)];
        for (minutes, label) in SLEEP_CHOICES.into_iter().zip(SLEEP_LABELS) {
            sleep_choices.push(sleep_choice(minutes, label, cx));
        }
        let playback = card()
            .child(switch(
                "crossfade",
                "Crossfade",
                "Blends the end of each track into the next.",
                settings.crossfade,
                Command::SetCrossfade(speaker.clone(), !settings.crossfade),
                cx,
            ))
            .child(glass::setting_row(
                glass,
                "Sleep timer",
                match settings.sleep_minutes {
                    Some(1) => "Stops in a minute.".to_owned(),
                    Some(minutes) => format!("Stops in {minutes} minutes."),
                    None => "Stops playing after a while, in minutes.".to_owned(),
                },
            ))
            .child(
                h_flex()
                    .gap_1()
                    .p(px(3.0))
                    .mb_1()
                    .rounded(px(11.0))
                    .bg(glass.control)
                    .children(sleep_choices),
            );

        page.child(glass::section_label(glass, "Tone"))
            .child(tone)
            .when_some(home_theatre, |page, card| {
                page.child(glass::section_label(glass, "Home theatre").pt_2())
                    .child(card)
            })
            .child(glass::section_label(glass, "Playback").pt_2())
            .child(playback)
            .child(glass::section_label(glass, "Volume limit").pt_2())
            .child(limit_card)
            .child(
                div()
                    .px_1()
                    .text_size(px(11.0))
                    .text_color(glass.text_faint)
                    .child(
                        "The limit applies to volume set from Sonibar: its sliders, keys and \
                         shortcuts. The Sonos app and the speaker's own buttons are not held to it.",
                    ),
            )
            .into_any_element()
    }
}
