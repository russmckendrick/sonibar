//! The network page: every speaker, how it is connected, and on a click,
//! everything else it will say about itself.

use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::{Icon, Sizable as _, StyledExt as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, Context, InteractiveElement as _, IntoElement, ParentElement as _, Role,
    SharedString, StatefulInteractiveElement as _, Styled as _, TestSupportExt as _,
    Transformation, Window, div, percentage, px,
};

use super::glass::{self, Glass};
use super::{NetworkView, Page, PopoverView, map, speaker_icon};
use crate::assets::AppIcon;
use crate::household::Device;
use crate::model::{self, SpeakerId};
use crate::network::{DeviceDetails, NetworkNode};

impl PopoverView {
    pub(super) fn render_network(&self, glass: &Glass, cx: &mut Context<Self>) -> AnyElement {
        let nodes = self.household.read(cx).network().to_vec();
        let map = self.network_view == NetworkView::Map;

        let views = h_flex()
            .flex_none()
            .w(px(132.0))
            .gap_1()
            .p(px(3.0))
            .rounded(px(11.0))
            .bg(glass.control)
            .children(
                [
                    (NetworkView::Map, "Map", "map"),
                    (NetworkView::List, "List", "list"),
                ]
                .map(|(view, label, slug)| {
                    glass::segment(
                        SharedString::from(format!("network-view-{slug}")),
                        label,
                        view == self.network_view,
                        glass,
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.network_view = view;
                        this.map_opened = std::time::Instant::now();
                        cx.notify();
                    }))
                }),
            );
        let toolbar = h_flex()
            .flex_none()
            .items_center()
            .justify_between()
            .px_3()
            .pb_2()
            .child(views)
            .when(map && !nodes.is_empty(), |toolbar| {
                toolbar.child(self.render_copy_button(glass, cx))
            });

        let body = if nodes.is_empty() {
            h_flex()
                .justify_center()
                .py_6()
                .child(Spinner::new().color(glass.text_dim))
                .into_any_element()
        } else if map {
            v_flex()
                .gap_3()
                .child(self.render_map(glass, cx))
                .child(self.render_map_legend(glass, map::has_groups(cx, self)))
                .into_any_element()
        } else {
            let wired = nodes.iter().filter(|node| node.wired).count();
            let summary = format!(
                "{} speakers · {wired} on Ethernet · {} wireless",
                nodes.len(),
                nodes.len() - wired
            );
            let cards: Vec<AnyElement> = nodes
                .iter()
                .map(|node| self.render_node(node, glass, cx))
                .collect();
            v_flex()
                .gap_2()
                .child(
                    div()
                        .px_1()
                        .text_size(px(11.0))
                        .text_color(glass.text_faint)
                        .child(summary),
                )
                .children(cards)
                .into_any_element()
        };

        v_flex()
            .flex_1()
            .min_h_0()
            .child(toolbar)
            .child(
                div()
                    .id("network-page")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .px_3()
                    .pb_3()
                    .child(body),
            )
            .into_any_element()
    }

    /// Opens a speaker's own page, asking it for the details it shows.
    pub(super) fn open_speaker(
        &mut self,
        speaker: &SpeakerId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.selected_node = Some(speaker.clone());
        self.household
            .update(cx, |household, cx| household.load_device(speaker, cx));
        self.show(Page::Speaker, window, cx);
    }

    /// The speaker whose page is open, if it is still on the network.
    pub(super) fn open_node(&self, cx: &Context<Self>) -> Option<NetworkNode> {
        let id = self.selected_node.as_ref()?;
        self.household
            .read(cx)
            .network()
            .iter()
            .find(|node| &node.id == id)
            .cloned()
    }

    /// Everything one speaker has to say for itself, on a page of its own.
    pub(super) fn render_speaker(&self, glass: &Glass, cx: &mut Context<Self>) -> AnyElement {
        let page = v_flex()
            .id("speaker-page")
            .test_support()
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .gap_2()
            .px_3()
            .pb_3();
        let Some(node) = self.open_node(cx) else {
            return page
                .child(
                    div()
                        .px_1()
                        .text_size(px(12.0))
                        .text_color(glass.text_dim)
                        .child("This speaker is no longer listed."),
                )
                .into_any_element();
        };

        let device = self.household.read(cx).device(&node.id).cloned();
        let details = match &device {
            Some(Device::Ready(details)) => Some(details),
            _ => None,
        };
        let model = node.model.as_deref().unwrap_or_default();
        let what = [
            node.role.map(|role| role.name().to_owned()),
            (!model.is_empty()).then(|| model.to_owned()),
        ]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" · ");

        let sections: Vec<AnyElement> = fact_sections(&node, details)
            .into_iter()
            .filter(|(_, facts)| !facts.is_empty())
            .map(|(title, facts)| {
                v_flex()
                    .gap_1()
                    .child(glass::section_label(glass, title).pt_1())
                    .child(
                        glass::panel(glass).flex().flex_col().px_3().children(
                            facts
                                .into_iter()
                                .enumerate()
                                .map(|(index, (label, value))| {
                                    h_flex()
                                        .items_center()
                                        .justify_between()
                                        .gap_3()
                                        .h(px(34.0))
                                        .text_size(px(12.0))
                                        .when(index > 0, |row| {
                                            row.border_t_1().border_color(glass.divider)
                                        })
                                        .child(
                                            div()
                                                .flex_none()
                                                .text_color(glass.text_dim)
                                                .child(label),
                                        )
                                        .child(
                                            div()
                                                .min_w_0()
                                                .truncate()
                                                .text_color(glass.text)
                                                .child(value),
                                        )
                                }),
                        ),
                    )
                    .into_any_element()
            })
            .collect();

        page.child(
            h_flex()
                .items_center()
                .gap_3()
                .px_1()
                .pb_1()
                .child(
                    div()
                        .flex()
                        .flex_none()
                        .items_center()
                        .justify_center()
                        .size(px(56.0))
                        .rounded(px(14.0))
                        .border_1()
                        .border_color(glass.panel_edge)
                        .bg(glass.panel)
                        .child(speaker_icon(model, 36.0).text_color(if node.missing {
                            glass.text_faint
                        } else {
                            glass.text
                        })),
                )
                .child(
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .child(
                            div()
                                .truncate()
                                .text_size(px(15.0))
                                .font_semibold()
                                .text_color(glass.text)
                                .child(if node.room.is_empty() {
                                    "Unnamed speaker".to_owned()
                                } else {
                                    node.room.clone()
                                }),
                        )
                        .when(!what.is_empty(), |text| {
                            text.child(
                                div()
                                    .truncate()
                                    .text_size(px(12.0))
                                    .text_color(glass.text_dim)
                                    .child(what),
                            )
                        })
                        .child(
                            div()
                                .truncate()
                                .text_size(px(11.0))
                                .text_color(if node.missing {
                                    glass.danger
                                } else {
                                    glass.text_dim
                                })
                                .child(node.link()),
                        ),
                ),
        )
        .children(sections)
        .map(|page| match device {
            Some(Device::Loading) | None => page.child(
                h_flex()
                    .justify_center()
                    .py_3()
                    .child(Spinner::new().color(glass.text_dim).small()),
            ),
            Some(Device::Unavailable) if !node.missing => page.child(
                div()
                    .px_1()
                    .pt_1()
                    .text_size(px(11.0))
                    .text_color(glass.text_faint)
                    .child("This speaker did not answer when asked for more."),
            ),
            _ => page,
        })
        .into_any_element()
    }

    fn toggle_inspecting(&mut self, speaker: &SpeakerId, cx: &mut Context<Self>) {
        if !self.inspecting.remove(speaker) {
            self.inspecting.insert(speaker.clone());
            // The summary comes with the topology; the rest has to be asked for.
            self.household
                .update(cx, |household, cx| household.load_device(speaker, cx));
        }
        cx.notify();
    }

    fn render_node(&self, node: &NetworkNode, glass: &Glass, cx: &mut Context<Self>) -> AnyElement {
        let model = node.model.as_deref().unwrap_or_default();
        let open = self.inspecting.contains(&node.id);
        let name = if node.room.is_empty() {
            "Unnamed speaker".to_owned()
        } else {
            node.room.clone()
        };
        // Network equipment is hidden from the room list too, but it is not
        // bonded to anything.
        let bonded = node.bonded && model::plays_audio(model);
        let kind = match (model.is_empty(), bonded) {
            (false, true) => format!("{model} · bonded"),
            (false, false) => model.to_owned(),
            (true, true) => "Bonded speaker".to_owned(),
            (true, false) => "Speaker".to_owned(),
        };
        let link = match node.band() {
            _ if node.missing => node.link(),
            Some(band) => format!("{} · {band}", node.connection()),
            None => node.connection().to_owned(),
        };
        let hover = glass.control;
        let id = node.id.clone();

        glass::panel(glass)
            .flex()
            .flex_col()
            .flex_none()
            .child(
                h_flex()
                    .id(SharedString::from(format!("node-{}", node.id)))
                    .role(Role::Button)
                    .aria_label(format!("Details for {name}, {kind}"))
                    .test_support()
                    .items_center()
                    .gap_3()
                    .px_3()
                    .py_2()
                    .rounded(px(13.0))
                    .cursor_pointer()
                    .hover(move |style| style.bg(hover))
                    .on_click(cx.listener(move |this, _, _, cx| this.toggle_inspecting(&id, cx)))
                    .child(speaker_icon(model, 30.0).text_color(if node.bonded {
                        glass.text_faint
                    } else {
                        glass.text_dim
                    }))
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .child(
                                h_flex()
                                    .items_center()
                                    .gap_2()
                                    .child(
                                        div()
                                            .truncate()
                                            .text_size(px(13.0))
                                            .font_medium()
                                            .text_color(glass.text)
                                            .child(name),
                                    )
                                    .child(
                                        div()
                                            .flex_none()
                                            .text_size(px(11.0))
                                            .text_color(glass.text_faint)
                                            .child(kind),
                                    ),
                            )
                            .child(
                                div()
                                    .truncate()
                                    .text_size(px(11.0))
                                    .text_color(glass.text_dim)
                                    .child(link),
                            )
                            .when_some(node.ip.clone(), |summary, ip| {
                                summary.child(
                                    div()
                                        .text_size(px(11.0))
                                        .text_color(glass.text_dim)
                                        .child(ip),
                                )
                            }),
                    )
                    .child(
                        // Wired or wireless at a glance.
                        div()
                            .flex_none()
                            .size(px(7.0))
                            .rounded_full()
                            .bg(if node.wired {
                                glass.accent
                            } else {
                                glass.text_faint
                            }),
                    )
                    .child(
                        Icon::new(AppIcon::Expand)
                            .with_size(px(12.0))
                            .text_color(glass.text_faint)
                            .when(open, |caret| {
                                caret.transform(Transformation::rotate(percentage(0.5)))
                            }),
                    ),
            )
            .when(open, |card| {
                card.child(self.render_details(node, glass, cx))
            })
            .into_any_element()
    }

    /// Everything known about one speaker, as a list of facts.
    fn render_details(
        &self,
        node: &NetworkNode,
        glass: &Glass,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let device = self.household.read(cx).device(&node.id).cloned();
        let details = match &device {
            Some(Device::Ready(details)) => Some(details),
            _ => None,
        };

        let facts = fact_sections(node, details)
            .into_iter()
            .flat_map(|(_, facts)| facts);

        v_flex()
            .id(SharedString::from(format!("details-{}", node.id)))
            .test_support()
            .gap(px(3.0))
            .mx_3()
            .py_2()
            .border_t_1()
            .border_color(glass.divider)
            .children(facts.map(|(label, value)| {
                h_flex()
                    .items_start()
                    .justify_between()
                    .gap_3()
                    .text_size(px(11.0))
                    .child(div().flex_none().text_color(glass.text_faint).child(label))
                    .child(
                        div()
                            .min_w_0()
                            .truncate()
                            .text_color(glass.text)
                            .child(value),
                    )
            }))
            .map(|list| match device {
                Some(Device::Loading) | None => list.child(
                    h_flex()
                        .justify_center()
                        .pt_1()
                        .child(Spinner::new().color(glass.text_dim).xsmall()),
                ),
                Some(Device::Unavailable) => list.child(
                    div()
                        .pt_1()
                        .text_size(px(11.0))
                        .text_color(glass.text_faint)
                        .child("This speaker did not answer when asked for more."),
                ),
                Some(Device::Ready(_)) => list,
            })
    }
}

/// What is known about a speaker, grouped under headings.
///
/// What the topology says is always there; what the speaker itself adds is
/// filled in once it has answered.
fn fact_sections(
    node: &NetworkNode,
    details: Option<&DeviceDetails>,
) -> Vec<(&'static str, Vec<(&'static str, String)>)> {
    let yes_no = |value: bool| if value { "Yes" } else { "No" }.to_owned();
    let from = |pick: fn(&DeviceDetails) -> Option<String>| details.and_then(pick);

    let mut network: Vec<(&'static str, String)> = Vec::new();
    if node.missing {
        network.push((
            "Status",
            "Listed in this room, but not on the network".to_owned(),
        ));
    } else {
        network.push(("Connection", node.connection().to_owned()));
    }
    network.extend(node.band().map(|band| ("Radio", band)));
    network.extend(node.ip.clone().map(|ip| ("IP address", ip)));
    network.extend(from(|details| details.mac.clone()).map(|mac| ("MAC address", mac)));

    let mut speaker: Vec<(&'static str, String)> = Vec::new();
    speaker.extend(node.role.map(|role| ("Role", role.name().to_owned())));
    speaker.extend(node.battery.map(|battery| ("Battery", battery.describe())));
    speaker.extend(
        from(|details| details.model_number.clone()).map(|number| ("Model number", number)),
    );
    speaker.extend(from(|details| details.series.clone()).map(|series| ("Series", series)));
    speaker.extend(from(|details| details.serial.clone()).map(|serial| ("Serial number", serial)));
    speaker.extend(from(|details| details.hardware.clone()).map(|hardware| ("Hardware", hardware)));
    speaker.extend(
        details
            .and_then(|details| details.memory_mb)
            .map(|memory| ("Memory", format!("{memory} MB"))),
    );

    let mut software: Vec<(&'static str, String)> = Vec::new();
    software
        .extend(from(|details| details.version.clone()).map(|version| ("Sonos version", version)));
    software.extend(node.software.clone().map(|build| ("Software build", build)));
    software.extend(
        node.generation
            .clone()
            .map(|generation| ("System", generation)),
    );

    let mut features: Vec<(&'static str, String)> = Vec::new();
    if !node.missing {
        features.push(("AirPlay", yes_no(node.airplay)));
        features.push(("Microphone on", yes_no(node.microphone)));
    }

    vec![
        ("Network", network),
        ("Speaker", speaker),
        ("Software", software),
        ("Features", features),
    ]
}
