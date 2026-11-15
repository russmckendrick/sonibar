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
        self.whole_room = false;
        self.household
            .update(cx, |household, cx| household.load_device(speaker, cx));
        self.show(Page::Speaker, window, cx);
    }

    /// Opens a room's page: every speaker that makes it up, one after another.
    pub(super) fn open_room(
        &mut self,
        room: &SpeakerId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.selected_node = Some(room.clone());
        self.whole_room = true;
        let speakers: Vec<SpeakerId> = self
            .open_nodes(cx)
            .into_iter()
            .map(|node| node.id)
            .collect();
        self.household.update(cx, |household, cx| {
            for speaker in &speakers {
                household.load_device(speaker, cx);
            }
        });
        self.show(Page::Speaker, window, cx);
    }

    /// The speakers the open page is about: one, or all of a room's, with the
    /// room's own speaker first and the rest in the order the map shows them.
    pub(super) fn open_nodes(&self, cx: &Context<Self>) -> Vec<NetworkNode> {
        let Some(id) = self.selected_node.as_ref() else {
            return Vec::new();
        };
        let mut nodes: Vec<NetworkNode> = self
            .household
            .read(cx)
            .network()
            .iter()
            .filter(|node| {
                &node.id == id || (self.whole_room && node.bonded_to.as_ref() == Some(id))
            })
            .cloned()
            .collect();
        nodes.sort_by_key(|node| (node.bonded_to.is_some(), node.role.map(|role| role as u8)));
        nodes
    }

    /// What the open page should be called.
    pub(super) fn speaker_page_title(&self, cx: &Context<Self>) -> String {
        let nodes = self.open_nodes(cx);
        match nodes.first() {
            Some(node) if self.whole_room && !node.room.is_empty() => node.room.clone(),
            _ if self.whole_room => "Room".to_owned(),
            _ => "Speaker".to_owned(),
        }
    }

    /// Everything a speaker, or each speaker in a room, has to say for itself.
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
        let nodes = self.open_nodes(cx);
        if nodes.is_empty() {
            return page
                .child(
                    div()
                        .px_1()
                        .text_size(px(12.0))
                        .text_color(glass.text_dim)
                        .child("This speaker is no longer listed."),
                )
                .into_any_element();
        }

        // One speaker has the page to itself, with its details under
        // headings. A room's speakers each get a single list, so that all of
        // them fit on a page that can still be read.
        let alone = nodes.len() == 1;
        let blocks: Vec<AnyElement> = nodes
            .iter()
            .map(|node| self.render_speaker_block(node, alone, glass, cx))
            .collect();
        page.children(blocks).into_any_element()
    }

    /// One speaker: what it is, then what it reports.
    fn render_speaker_block(
        &self,
        node: &NetworkNode,
        alone: bool,
        glass: &Glass,
        cx: &Context<Self>,
    ) -> AnyElement {
        let device = self.household.read(cx).device(&node.id).cloned();
        let details = match &device {
            Some(Device::Ready(details)) => Some(details),
            _ => None,
        };
        let model = node.model.as_deref().unwrap_or_default();
        // In a room, a speaker is known by its part in it; alone, by its room.
        let name = match node.role {
            Some(role) if !alone => role.name().to_owned(),
            _ if !alone && node.bonded_to.is_none() => "Main speaker".to_owned(),
            _ if node.room.is_empty() => "Unnamed speaker".to_owned(),
            _ => node.room.clone(),
        };
        let what = [
            node.role
                .filter(|_| alone)
                .map(|role| role.name().to_owned()),
            (!model.is_empty()).then(|| model.to_owned()),
        ]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" · ");

        let rows = |facts: Vec<(&'static str, String)>| {
            glass::panel(glass).flex().flex_col().px_3().children(
                facts
                    .into_iter()
                    .enumerate()
                    .map(|(index, (label, value))| {
                        h_flex()
                            .items_center()
                            .justify_between()
                            .gap_3()
                            .h(px(if alone { 34.0 } else { 30.0 }))
                            .text_size(px(12.0))
                            .when(index > 0, |row| {
                                row.border_t_1().border_color(glass.divider)
                            })
                            .child(div().flex_none().text_color(glass.text_dim).child(label))
                            .child(
                                div()
                                    .min_w_0()
                                    .truncate()
                                    .text_color(glass.text)
                                    .child(value),
                            )
                    }),
            )
        };
        let sections = fact_sections(node, details);
        let lists: Vec<AnyElement> = if alone {
            sections
                .into_iter()
                .filter(|(_, facts)| !facts.is_empty())
                .map(|(title, facts)| {
                    v_flex()
                        .gap_1()
                        .child(glass::section_label(glass, title).pt_1())
                        .child(rows(facts))
                        .into_any_element()
                })
                .collect()
        } else {
            let facts: Vec<_> = sections.into_iter().flat_map(|(_, facts)| facts).collect();
            vec![rows(facts).into_any_element()]
        };
        let icon = if alone { 36.0 } else { 26.0 };

        v_flex()
            .id(SharedString::from(format!("speaker-block-{}", node.id)))
            .test_support()
            .flex_none()
            .gap_2()
            .when(!alone, |block| block.pb_2())
            .child(
                h_flex()
                    .items_center()
                    .gap_3()
                    .px_1()
                    .child(
                        div()
                            .flex()
                            .flex_none()
                            .items_center()
                            .justify_center()
                            .size(px(icon + 20.0))
                            .rounded(px(if alone { 14.0 } else { 11.0 }))
                            .border_1()
                            .border_color(glass.panel_edge)
                            .when(node.missing, |tile| tile.border_dashed())
                            .when(!node.missing, |tile| tile.bg(glass.panel))
                            .child(speaker_icon(model, icon).text_color(if node.missing {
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
                                    .text_size(px(if alone { 15.0 } else { 14.0 }))
                                    .font_semibold()
                                    .text_color(glass.text)
                                    .child(name),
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
            .children(lists)
            .map(|block| match device {
                Some(Device::Loading) | None => block.child(
                    h_flex()
                        .justify_center()
                        .py_2()
                        .child(Spinner::new().color(glass.text_dim).small()),
                ),
                Some(Device::Unavailable) if !node.missing => block.child(
                    div()
                        .px_1()
                        .text_size(px(11.0))
                        .text_color(glass.text_faint)
                        .child("This speaker did not answer when asked for more."),
                ),
                _ => block,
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

/// What is known about a speaker, alone under headings.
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
