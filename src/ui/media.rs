//! The media page: favourites, playlists and line-in sources, and which room
//! to play them in.

use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::{Icon, Sizable as _, StyledExt as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, Context, InteractiveElement as _, IntoElement, ObjectFit, ParentElement as _, Role,
    SharedString, StatefulInteractiveElement as _, Styled as _, StyledImage as _,
    TestSupportExt as _, div, img, px,
};

use super::glass::{self, Glass};
use super::{Page, PopoverView, record};
use crate::assets::AppIcon;
use crate::media::{self, MediaItem};
use crate::model::{Room, SpeakerId};
use crate::sonos::Command;

impl PopoverView {
    /// The room media will play in: the one chosen, else the first listed,
    /// which is whatever is playing.
    fn media_target(&self, rooms: &[Room]) -> Option<SpeakerId> {
        self.target
            .as_ref()
            .filter(|target| rooms.iter().any(|room| &room.id == *target))
            .or_else(|| rooms.first().map(|room| &room.id))
            .cloned()
    }

    pub(super) fn render_media(&self, glass: &Glass, cx: &mut Context<Self>) -> AnyElement {
        let household = self.household.read(cx);
        let rooms = household.rooms().to_vec();
        let target = self.media_target(&rooms);
        let library = household.library().cloned();
        let line_ins: Vec<MediaItem> = household
            .speakers()
            .iter()
            .filter(|speaker| media::has_line_in(&speaker.model))
            .map(media::line_in)
            .collect();

        let page = v_flex()
            .id("media-page")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .gap_2()
            .px_3()
            .pb_3();

        let Some(target) = target else {
            return page
                .child(note(glass, "There are no rooms to play in yet."))
                .into_any_element();
        };

        let chips: Vec<AnyElement> = rooms
            .iter()
            .enumerate()
            .map(|(index, room)| {
                let selected = room.id == target;
                let id = room.id.clone();
                glass::pill_button(("target", index), room.display_name(), glass)
                    .h(px(26.0))
                    .px_3()
                    .text_size(px(12.0))
                    .when(selected, |chip| {
                        chip.bg(glass.accent)
                            .border_color(glass.accent)
                            .text_color(glass.on_accent)
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.target = Some(id.clone());
                        cx.notify();
                    }))
                    .into_any_element()
            })
            .collect();

        let mut section = |name: &'static str, slug: &'static str, items: &[MediaItem]| {
            let last = items.len().saturating_sub(1);
            let rows: Vec<AnyElement> = items
                .iter()
                .enumerate()
                .map(|(index, item)| {
                    self.render_media_row(slug, index, index == last, item, &target, glass, cx)
                })
                .collect();
            // An empty section is left out altogether.
            (!rows.is_empty()).then(|| {
                v_flex()
                    .gap_1()
                    .child(
                        h_flex()
                            .items_center()
                            .justify_between()
                            .pt_2()
                            .child(glass::section_label(glass, name))
                            .child(
                                div()
                                    .px_1()
                                    .text_size(px(11.0))
                                    .text_color(glass.text_faint)
                                    .child(rows.len().to_string()),
                            ),
                    )
                    // One card per section, its rows divided by hairlines.
                    .child(
                        glass::panel(glass)
                            .flex()
                            .flex_col()
                            .overflow_hidden()
                            .children(rows),
                    )
            })
        };
        let favourites = library
            .as_ref()
            .and_then(|library| section("Favourites", "favourite", &library.favourites));
        let playlists = library
            .as_ref()
            .and_then(|library| section("Playlists", "playlist", &library.playlists));
        let line_in = section("Line-in", "line-in", &line_ins);
        let nothing_saved = library.is_some() && favourites.is_none() && playlists.is_none();

        page.child(glass::section_label(glass, "Play in"))
            .child(
                glass::panel(glass)
                    .flex()
                    .flex_wrap()
                    .gap_1p5()
                    .p_2()
                    .children(chips),
            )
            .when(library.is_none(), |page| {
                page.child(
                    h_flex()
                        .justify_center()
                        .py_6()
                        .child(Spinner::new().color(glass.text_dim)),
                )
            })
            .children(favourites)
            .children(playlists)
            .when(nothing_saved, |page| {
                page.child(note(
                    glass,
                    "Nothing saved yet. Add favourites or playlists in the Sonos app and they \
                     will appear here.",
                ))
            })
            .children(line_in)
            .when(library.is_some(), |page| {
                page.child(note(
                    glass,
                    "To browse a streaming service, save what you want from it as a Sonos \
                     favourite: speakers do not share a service's full catalogue.",
                ))
            })
            .into_any_element()
    }

    #[allow(clippy::too_many_arguments)]
    fn render_media_row(
        &self,
        section: &'static str,
        index: usize,
        last: bool,
        item: &MediaItem,
        target: &SpeakerId,
        glass: &Glass,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        const ART: f32 = 40.0;
        let (hover, active) = (glass.control, glass.control_hover);
        let command = Command::PlayMedia {
            room: target.clone(),
            item: item.clone(),
        };
        let image = self.household.read(cx).image(item.art_url.as_deref());
        // A line-in is a record, wherever it is listed: in its own section,
        // or saved as a favourite.
        let line_in = item.uri.starts_with("x-rincon-stream:");
        let kind = if line_in {
            "Line-in"
        } else if item.collection {
            "Album or playlist"
        } else {
            "Stream"
        };

        h_flex()
            .id(SharedString::from(format!("media-{section}-{index}")))
            .role(Role::Button)
            .aria_label(format!("Play {} ({kind})", item.title))
            .test_support()
            .items_center()
            .gap_3()
            .h(px(56.0))
            .pl_2()
            .pr_3()
            .when(!last, |row| row.border_b_1().border_color(glass.divider))
            .cursor_pointer()
            .hover(move |style| style.bg(hover))
            .active(move |style| style.bg(active))
            .on_click(cx.listener(move |this, _, window, cx| {
                this.send(command.clone(), cx);
                // Back to the rooms, where it is about to start playing.
                this.show(Page::Rooms, window, cx);
            }))
            .child(match image {
                Some(image) => img(image)
                    .flex_none()
                    .size(px(ART))
                    .rounded(px(9.0))
                    .object_fit(ObjectFit::Cover)
                    .into_any_element(),
                None if line_in => record(ART, false, glass).into_any_element(),
                None => div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .justify_center()
                    .size(px(ART))
                    .rounded(px(9.0))
                    .bg(glass.accent.opacity(0.16))
                    .text_color(glass.accent)
                    .child(Icon::new(AppIcon::Music).with_size(px(18.0)))
                    .into_any_element(),
            })
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap(px(1.0))
                    .child(
                        div()
                            .truncate()
                            .text_size(px(13.0))
                            .font_medium()
                            .text_color(glass.text)
                            .child(item.title.clone()),
                    )
                    .when_some(item.description.clone(), |text, description| {
                        text.child(
                            div()
                                .truncate()
                                .text_size(px(11.0))
                                .text_color(glass.text_dim)
                                .child(description),
                        )
                    }),
            )
            .child(
                // A play button to aim for, though the whole row plays.
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .justify_center()
                    .size(px(28.0))
                    .rounded_full()
                    .bg(glass.control)
                    .text_color(glass.text)
                    .child(Icon::new(AppIcon::Play).with_size(px(11.0))),
            )
            .into_any_element()
    }
}

/// A short explanatory paragraph.
fn note(glass: &Glass, text: &'static str) -> impl IntoElement {
    div()
        .px_1()
        .pt_2()
        .text_size(px(11.0))
        .text_color(glass.text_faint)
        .child(text)
}
