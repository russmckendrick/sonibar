//! The alarms page: the household's alarms, each with a switch.
//!
//! Alarms are set up in the Sonos app. Here they can be seen and switched on
//! and off, which is most of what anyone does with one day to day.

use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::{StyledExt as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, Context, InteractiveElement as _, IntoElement, ParentElement as _, SharedString,
    StatefulInteractiveElement as _, Styled as _, TestSupportExt as _, div, px,
};

use super::PopoverView;
use super::glass::{self, Glass};
use super::queue::note;
use crate::alarms::Alarm;
use crate::sonos::Command;

impl PopoverView {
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

        if alarms.is_empty() {
            return page
                .child(note(
                    glass,
                    "There are no alarms. Set them up in the Sonos app, and they can be \
                     switched on and off here.",
                ))
                .into_any_element();
        }

        let last = alarms.len() - 1;
        let rows: Vec<AnyElement> = alarms
            .iter()
            .enumerate()
            .map(|(index, alarm)| {
                let label = format!("{} alarm in {}", alarm.time(), room_name(alarm));
                h_flex()
                    .items_center()
                    .gap_3()
                    .h(px(58.0))
                    .px_3()
                    .when(index < last, |row| {
                        row.border_b_1().border_color(glass.divider)
                    })
                    .child(
                        div()
                            .w(px(58.0))
                            .flex_none()
                            .text_size(px(19.0))
                            .font_semibold()
                            .text_color(if alarm.enabled {
                                glass.text
                            } else {
                                glass.text_faint
                            })
                            .child(alarm.time().to_owned()),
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
                                    .child(room_name(alarm)),
                            )
                            .child(
                                div()
                                    .truncate()
                                    .text_size(px(11.0))
                                    .text_color(glass.text_dim)
                                    .child(format!("{} · {}", alarm.days(), alarm.plays())),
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
                    )
                    .into_any_element()
            })
            .collect();

        page.child(
            glass::panel(glass)
                .flex()
                .flex_col()
                .overflow_hidden()
                .children(rows),
        )
        .child(note(
            glass,
            "To add an alarm or change its time, use the Sonos app.",
        ))
        .into_any_element()
    }
}
