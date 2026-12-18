//! The alarms page: the household's alarms, each with a switch, and opened
//! up, its time, days, volume and room.
//!
//! What an alarm plays is still chosen in the Sonos app: an alarm made here
//! plays the Sonos chime, and one changed here keeps what it played.

use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::{StyledExt as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, Context, InteractiveElement as _, IntoElement, ParentElement as _, Role,
    SharedString, StatefulInteractiveElement as _, Styled as _, TestSupportExt as _, div, px,
};

use super::PopoverView;
use super::glass::{self, Glass};
use super::queue::note;
use crate::alarms::{Alarm, DAYS};
use crate::assets::AppIcon;
use crate::model::Member;
use crate::sonos::Command;

/// The days in the order they are offered, Monday first, with the number
/// Sonos knows each by.
const WEEK: [(&str, usize); DAYS] = [
    ("Mon", 1),
    ("Tue", 2),
    ("Wed", 3),
    ("Thu", 4),
    ("Fri", 5),
    ("Sat", 6),
    ("Sun", 0),
];

impl PopoverView {
    /// Changes the alarm that is open, if one is.
    fn edit_alarm(&mut self, cx: &mut Context<Self>, change: impl FnOnce(&mut Alarm)) {
        if let Some(draft) = &mut self.alarm_draft {
            change(draft);
            cx.notify();
        }
    }

    pub(super) fn render_alarms(&self, glass: &Glass, cx: &mut Context<Self>) -> AnyElement {
        let page = v_flex()
            .id("alarms-page")
            .test_support()
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .gap_2()
            .px_3()
            .pb_3();

        let household = self.household.read(cx);
        let Some(alarms) = household.alarms().map(<[Alarm]>::to_vec) else {
            return page
                .child(
                    h_flex()
                        .justify_center()
                        .py_6()
                        .child(Spinner::new().color(glass.text_dim)),
                )
                .into_any_element();
        };
        let speakers = household.speakers();
        let room_name = |alarm: &Alarm| {
            speakers
                .iter()
                .find(|speaker| speaker.id == alarm.room)
                .map_or_else(|| "Unknown room".to_owned(), |speaker| speaker.name.clone())
        };
        let draft = self.alarm_draft.clone();
        let adding = draft.as_ref().filter(|draft| draft.is_new()).cloned();

        let last = alarms.len().saturating_sub(1);
        let rows: Vec<AnyElement> = alarms
            .iter()
            .enumerate()
            .map(|(index, alarm)| {
                let open = draft.as_ref().filter(|draft| draft.id == alarm.id);
                // While it is open, the row shows the alarm as it will be.
                let shown = open.unwrap_or(alarm);
                let label = format!("{} alarm in {}", alarm.time(), room_name(alarm));
                let hover = glass.control;
                let row = h_flex()
                    .items_center()
                    .gap_3()
                    .h(px(58.0))
                    .px_3()
                    .child(
                        h_flex()
                            .id(SharedString::from(format!("alarm-open-{}", alarm.id)))
                            .role(Role::Button)
                            .aria_label(format!("Change the {label}"))
                            .test_support()
                            .flex_1()
                            .min_w_0()
                            .items_center()
                            .gap_3()
                            .h(px(46.0))
                            .mx(px(-6.0))
                            .px(px(6.0))
                            .rounded(glass.radius(9.0))
                            .cursor_pointer()
                            .hover(move |style| style.bg(hover))
                            .on_click(cx.listener({
                                let alarm = alarm.clone();
                                move |this, _, _, cx| {
                                    let open = this
                                        .alarm_draft
                                        .as_ref()
                                        .is_some_and(|draft| draft.id == alarm.id);
                                    this.alarm_draft = (!open).then(|| alarm.clone());
                                    cx.notify();
                                }
                            }))
                            .child(
                                div()
                                    .w(px(58.0))
                                    .flex_none()
                                    .text_size(px(19.0))
                                    .font_semibold()
                                    .text_color(if shown.enabled {
                                        glass.text
                                    } else {
                                        glass.text_faint
                                    })
                                    .child(shown.time().to_owned()),
                            )
                            .child(
                                v_flex()
                                    .flex_1()
                                    .min_w_0()
                                    .child(
                                        div()
                                            .truncate()
                                            .text_size(px(13.0))
                                            .text_color(glass.text)
                                            .child(room_name(shown)),
                                    )
                                    .child(
                                        div()
                                            .truncate()
                                            .text_size(px(11.0))
                                            .text_color(glass.text_dim)
                                            .child(format!("{} · {}", shown.days(), shown.plays())),
                                    ),
                            ),
                    )
                    .child(
                        glass::toggle(
                            SharedString::from(format!("alarm-{}", alarm.id)),
                            label,
                            alarm.enabled,
                            glass,
                        )
                        .on_click(cx.listener({
                            let alarm = Box::new(alarm.clone());
                            move |this, _, _, cx| {
                                let enabled = !alarm.enabled;
                                this.send(Command::SetAlarmEnabled(alarm.clone(), enabled), cx);
                            }
                        })),
                    );
                v_flex()
                    .when(index < last, |row| {
                        row.border_b_1().border_color(glass.divider)
                    })
                    .child(row)
                    .when_some(open, |card, draft| {
                        card.child(self.render_alarm_editor(draft, &speakers, glass, cx))
                    })
                    .into_any_element()
            })
            .collect();

        page.when_some(adding.as_ref(), |page, draft| {
            page.child(
                glass::panel(glass)
                    .flex()
                    .flex_col()
                    .overflow_hidden()
                    .child(
                        div()
                            .px_3()
                            .pt_3()
                            .text_size(px(19.0))
                            .font_semibold()
                            .text_color(glass.text)
                            .child(draft.time().to_owned()),
                    )
                    .child(self.render_alarm_editor(draft, &speakers, glass, cx)),
            )
        })
        .when(!rows.is_empty(), |page| {
            page.child(
                glass::panel(glass)
                    .flex()
                    .flex_col()
                    .overflow_hidden()
                    .children(rows),
            )
        })
        .when(alarms.is_empty() && adding.is_none(), |page| {
            page.child(note(glass, "There are no alarms yet."))
        })
        .when(adding.is_none() && !speakers.is_empty(), |page| {
            page.child(
                h_flex().child(glass::chip("alarm-add", "Add an alarm", glass).on_click(
                    cx.listener({
                        let room = speakers[0].id.clone();
                        move |this, _, _, cx| {
                            this.alarm_draft = Some(Alarm::new(room.clone()));
                            cx.notify();
                        }
                    }),
                )),
            )
        })
        .child(note(
            glass,
            "Click an alarm to change its time, days, volume or room. An alarm added here \
             plays the Sonos chime; choose music for it in the Sonos app.",
        ))
        .into_any_element()
    }

    /// The controls for the alarm that is open: its time, days, volume and
    /// room, and the buttons that save or remove it.
    fn render_alarm_editor(
        &self,
        draft: &Alarm,
        speakers: &[Member],
        glass: &Glass,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let line = |name: &'static str| {
            h_flex().items_center().gap_1().min_h(px(30.0)).child(
                div()
                    .w(px(62.0))
                    .flex_none()
                    .text_size(px(12.0))
                    .text_color(glass.text_dim)
                    .child(name),
            )
        };
        // A pair of buttons that move a number down and up.
        let stepper = |slug: &'static str,
                       what: &'static str,
                       down: fn(&mut Alarm),
                       up: fn(&mut Alarm),
                       cx: &mut Context<Self>| {
            let button =
                |direction: &'static str, icon, change: fn(&mut Alarm), cx: &mut Context<Self>| {
                    glass::icon_button(
                        SharedString::from(format!("alarm-{slug}-{direction}")),
                        icon,
                        format!("{what} {direction}"),
                        26.0,
                        glass,
                    )
                    .bg(glass.control)
                    .on_click(cx.listener(move |this, _, _, cx| this.edit_alarm(cx, change)))
                };
            h_flex()
                .gap_1()
                .child(button("down", AppIcon::Down, down, cx))
                .child(button("up", AppIcon::Up, up, cx))
        };
        let value = |text: String| {
            div()
                .w(px(34.0))
                .flex_none()
                .text_size(px(12.0))
                .text_color(glass.text)
                .child(text)
        };

        let days = draft.day_set();
        let day_chips: Vec<AnyElement> = WEEK
            .into_iter()
            .map(|(name, day)| {
                glass::choice(("alarm-day", day), name, days[day], glass)
                    .px_2()
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.edit_alarm(cx, |alarm| {
                            let mut days = alarm.day_set();
                            days[day] = !days[day];
                            alarm.set_days(days);
                        });
                    }))
                    .into_any_element()
            })
            .collect();
        let room_chips: Vec<AnyElement> = speakers
            .iter()
            .enumerate()
            .map(|(index, speaker)| {
                let id = speaker.id.clone();
                let chosen = draft.room == speaker.id;
                glass::choice(("alarm-room", index), speaker.name.clone(), chosen, glass)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let id = id.clone();
                        this.edit_alarm(cx, |alarm| alarm.room = id);
                    }))
                    .into_any_element()
            })
            .collect();
        let (hour, minute) = draft.time().split_once(':').unwrap_or((draft.time(), ""));

        v_flex()
            .gap_1()
            .px_3()
            .pb_3()
            .child(line("Hour").child(value(hour.to_owned())).child(stepper(
                "hour",
                "Hour",
                |alarm| alarm.shift(-60),
                |alarm| alarm.shift(60),
                cx,
            )))
            .child(
                line("Minute")
                    .child(value(minute.to_owned()))
                    .child(stepper(
                        "minute",
                        "Minute",
                        |alarm| alarm.shift(-5),
                        |alarm| alarm.shift(5),
                        cx,
                    )),
            )
            .child(
                line("Volume")
                    .child(value(draft.level().to_string()))
                    .child(stepper(
                        "volume",
                        "Volume",
                        |alarm| alarm.nudge_level(-5),
                        |alarm| alarm.nudge_level(5),
                        cx,
                    )),
            )
            .child(
                div()
                    .pt_1()
                    .text_size(px(12.0))
                    .text_color(glass.text_dim)
                    .child(if days.contains(&true) {
                        "Days"
                    } else {
                        "Days: none, so it goes off once"
                    }),
            )
            .child(h_flex().flex_wrap().gap_1().children(day_chips))
            .child(
                div()
                    .pt_1()
                    .text_size(px(12.0))
                    .text_color(glass.text_dim)
                    .child("Room"),
            )
            .child(h_flex().flex_wrap().gap_1p5().children(room_chips))
            .child(
                h_flex()
                    .gap_1p5()
                    .pt_2()
                    .child(
                        glass::chip(
                            "alarm-save",
                            if draft.is_new() { "Add" } else { "Save" },
                            glass,
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            if let Some(draft) = this.alarm_draft.take() {
                                this.send(Command::SaveAlarm(Box::new(draft)), cx);
                            }
                            cx.notify();
                        })),
                    )
                    .child(
                        glass::chip(
                            "alarm-remove",
                            if draft.is_new() { "Cancel" } else { "Remove" },
                            glass,
                        )
                        .text_color(if draft.is_new() {
                            glass.text
                        } else {
                            glass.danger
                        })
                        .on_click(cx.listener(|this, _, _, cx| {
                            // One that was never saved is only forgotten.
                            if let Some(draft) = this.alarm_draft.take()
                                && !draft.is_new()
                            {
                                this.send(Command::RemoveAlarm(draft.id), cx);
                            }
                            cx.notify();
                        })),
                    ),
            )
            .into_any_element()
    }
}
