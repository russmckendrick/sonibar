//! The media page: what the household has saved, a music library to look
//! through, line-in and television sources, and which room to play them in.

use gpui_kit::component::input::Input;
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::{Icon, Sizable as _, StyledExt as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, Context, InteractiveElement as _, IntoElement, ObjectFit, ParentElement as _, Role,
    SharedString, StatefulInteractiveElement as _, Styled as _, StyledImage as _,
    TestSupportExt as _, Window, div, img, px,
};

use super::glass::{self, Glass};
use super::queue::note;
use super::{Page, PopoverView, record, television};
use crate::assets::AppIcon;
use crate::media::{self, MediaItem};
use crate::model::{self, Room, SpeakerId};
use crate::settings::Appearance;
use crate::sonos::Command;

/// One line of a media list: the item, and what choosing it does.
struct Entry {
    /// The item's place in its list before any filtering, so that a row
    /// keeps its ID whatever has been typed.
    index: usize,
    item: MediaItem,
    /// What plays it. `None` for something that can only be looked inside.
    play: Option<Command>,
    /// What stands for it when it has no artwork.
    icon: AppIcon,
}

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

    pub(super) fn clear_filter(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.filter
            .update(cx, |filter, cx| filter.set_value("", window, cx));
    }

    /// Opens a music library container, one level further in.
    fn open_browse(
        &mut self,
        id: String,
        title: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.clear_filter(window, cx);
        self.send(Command::Browse(id.clone()), cx);
        self.browse_path.push((id, title));
        if self.page == Page::Browse {
            cx.notify();
        } else {
            self.show(Page::Browse, window, cx);
        }
    }

    /// Lists of things to play, as entries that play in a room.
    fn entries(items: &[MediaItem], target: &SpeakerId, icon: AppIcon) -> Vec<Entry> {
        items
            .iter()
            .enumerate()
            .map(|(index, item)| Entry {
                index,
                item: item.clone(),
                play: item.is_playable().then(|| Command::PlayMedia {
                    room: target.clone(),
                    item: item.clone(),
                }),
                icon,
            })
            .collect()
    }

    /// One titled card of entries, or nothing if the filter leaves none.
    fn render_media_section(
        &self,
        name: &'static str,
        slug: &'static str,
        entries: Vec<Entry>,
        filter: &str,
        glass: &Glass,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let shown: Vec<Entry> = entries
            .into_iter()
            .filter(|entry| entry.item.matches(filter))
            .collect();
        let last = shown.len().checked_sub(1)?;
        let rows: Vec<AnyElement> = shown
            .iter()
            .enumerate()
            .map(|(place, entry)| self.render_media_row(slug, entry, place == last, glass, cx))
            .collect();

        Some(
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
                .into_any_element(),
        )
    }

    /// The box the lists are narrowed down from.
    fn render_filter(&self, glass: &Glass) -> impl IntoElement {
        h_flex()
            .flex_none()
            .items_center()
            .gap_1()
            .h(px(34.0))
            .pl_3()
            .pr_1()
            .rounded(glass.radius(11.0))
            .border_1()
            .border_color(glass.panel_edge)
            .bg(glass.control)
            .text_color(glass.text)
            .child(
                Icon::new(AppIcon::Search)
                    .with_size(px(13.0))
                    .text_color(glass.text_dim),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(Input::new(&self.filter).appearance(false).cleanable(true)),
            )
    }

    pub(super) fn render_media(&self, glass: &Glass, cx: &mut Context<Self>) -> AnyElement {
        let household = self.household.read(cx);
        let rooms = household.rooms().to_vec();
        let target = self.media_target(&rooms);
        let library = household.library().cloned();
        let recents = household.recents().to_vec();
        let speakers = household.speakers();
        let filter = self.filter.read(cx).value().to_string();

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
                let id = room.id.clone();
                let chosen = room.id == target;
                glass::choice(("target", index), room.display_name(), chosen, glass)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.target = Some(id.clone());
                        cx.notify();
                    }))
                    .into_any_element()
            })
            .collect();

        let line_ins: Vec<MediaItem> = speakers
            .iter()
            .filter(|speaker| media::has_line_in(&speaker.model))
            .map(media::line_in)
            .collect();
        // A television plays through the speaker it is plugged into, whichever
        // room has been picked above.
        let televisions: Vec<Entry> = speakers
            .iter()
            .filter(|speaker| model::is_home_theatre(&speaker.model))
            .enumerate()
            .map(|(index, speaker)| Entry {
                index,
                item: MediaItem {
                    title: speaker.name.clone(),
                    description: Some("Television".to_owned()),
                    ..MediaItem::default()
                },
                play: Some(Command::PlayTv(speaker.id.clone())),
                icon: AppIcon::Television,
            })
            .collect();

        let listed = |items: &[MediaItem], icon| Self::entries(items, &target, icon);
        let mut section = |name, slug, entries| {
            self.render_media_section(name, slug, entries, &filter, glass, cx)
        };
        let recent = section(
            "Recently played",
            "recent",
            listed(&recents, AppIcon::History),
        );
        let saved = library.as_ref().map(|library| {
            (
                section(
                    "Favourites",
                    "favourite",
                    listed(&library.favourites, AppIcon::Music),
                ),
                section(
                    "Playlists",
                    "playlist",
                    listed(&library.playlists, AppIcon::Music),
                ),
                section("Radio", "radio", listed(&library.radio, AppIcon::Radio)),
                library.music_library.then(|| {
                    section(
                        "Music library",
                        "library",
                        listed(&media::library_categories(), AppIcon::Library),
                    )
                }),
            )
        });
        let line_in = section("Line-in", "line-in", listed(&line_ins, AppIcon::Music));
        let television = section("Television", "tv", televisions);

        let nothing_saved = library.as_ref().is_some_and(|library| {
            library.favourites.is_empty()
                && library.playlists.is_empty()
                && library.radio.is_empty()
        });
        let (favourites, playlists, radio, music_library) = saved.unwrap_or_default();
        let nothing_matches = !filter.trim().is_empty()
            && library.is_some()
            && [
                &recent,
                &favourites,
                &playlists,
                &radio,
                &line_in,
                &television,
            ]
            .iter()
            .all(|section| section.is_none())
            && music_library.as_ref().is_none_or(Option::is_none);

        page.child(glass::section_label(glass, "Play in"))
            .child(
                glass::panel(glass)
                    .flex()
                    .flex_wrap()
                    .gap_1p5()
                    .p_2()
                    .children(chips),
            )
            .child(self.render_filter(glass))
            .when(library.is_none(), |page| {
                page.child(
                    h_flex()
                        .justify_center()
                        .py_6()
                        .child(Spinner::new().color(glass.text_dim)),
                )
            })
            .children(recent)
            .children(favourites)
            .children(playlists)
            .children(radio)
            .children(music_library.flatten())
            .when(nothing_saved, |page| {
                page.child(note(
                    glass,
                    "Nothing saved yet. Add favourites or playlists in the Sonos app and they \
                     will appear here.",
                ))
            })
            .children(line_in)
            .children(television)
            .when(nothing_matches, |page| {
                page.child(note(glass, "Nothing here matches that."))
            })
            .when(library.is_some() && !nothing_matches, |page| {
                page.child(note(
                    glass,
                    "To browse a streaming service, save what you want from it as a Sonos \
                     favourite: speakers do not share a service's full catalogue.",
                ))
            })
            .into_any_element()
    }

    /// One level of the music library.
    pub(super) fn render_browse(&self, glass: &Glass, cx: &mut Context<Self>) -> AnyElement {
        let household = self.household.read(cx);
        let rooms = household.rooms().to_vec();
        let target = self.media_target(&rooms);
        let listing = self
            .browse_path
            .last()
            .and_then(|(id, _)| household.browsed(id))
            .map(<[MediaItem]>::to_vec);
        let filter = self.filter.read(cx).value().to_string();

        let page = v_flex()
            .id("browse-page")
            .test_support()
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .gap_2()
            .px_3()
            .pb_3()
            .child(self.render_filter(glass));

        let (Some(target), Some(listing)) = (target, listing) else {
            return page
                .child(
                    h_flex()
                        .justify_center()
                        .py_6()
                        .child(Spinner::new().color(glass.text_dim)),
                )
                .into_any_element();
        };
        if listing.is_empty() {
            return page
                .child(note(glass, "There is nothing in here."))
                .into_any_element();
        }

        let entries = Self::entries(&listing, &target, AppIcon::Music);
        let rows = self.render_media_section("In here", "browse", entries, &filter, glass, cx);
        let nothing_matches = rows.is_none();
        page.children(rows)
            .when(nothing_matches, |page| {
                page.child(note(glass, "Nothing here matches that."))
            })
            .into_any_element()
    }

    fn render_media_row(
        &self,
        section: &'static str,
        entry: &Entry,
        last: bool,
        glass: &Glass,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        const ART: f32 = 40.0;
        let (hover, active) = (glass.control, glass.control_hover);
        let item = &entry.item;
        let id = format!("media-{section}-{}", entry.index);
        let image = self.household.read(cx).image(item.art_url.as_deref());
        // A line-in is a record, wherever it is listed: in its own section,
        // or saved as a favourite.
        let line_in = item.uri.starts_with("x-rincon-stream:");
        let opens = item.browse.clone();
        let label = match (&opens, &entry.play) {
            (Some(_), _) => format!("Look inside {}", item.title),
            (None, Some(Command::PlayTv(_))) => format!("Play the television in {}", item.title),
            (None, _) if line_in => format!("Play {} (Line-in)", item.title),
            (None, _) if item.collection => format!("Play {} (Album or playlist)", item.title),
            (None, _) => format!("Play {} (Stream)", item.title),
        };
        let play = entry.play.clone();

        h_flex()
            .id(SharedString::from(id.clone()))
            .role(Role::Button)
            .aria_label(label)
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
            .on_click(cx.listener({
                let (opens, play, title) = (opens.clone(), play.clone(), item.title.clone());
                move |this, _, window, cx| {
                    // Something that can be looked inside opens; its own
                    // button is what plays the whole of it.
                    if let Some(container) = opens.clone() {
                        this.open_browse(container, title.clone(), window, cx);
                    } else if let Some(command) = play.clone() {
                        this.send(command, cx);
                        // Back to the rooms, where it is about to start.
                        this.browse_path.clear();
                        this.show(Page::Rooms, window, cx);
                    }
                }
            }))
            .child(match image {
                Some(image) => img(image)
                    .flex_none()
                    .size(px(ART))
                    .rounded(glass.radius(9.0))
                    .object_fit(ObjectFit::Cover)
                    .into_any_element(),
                None if line_in => record(ART, false, glass).into_any_element(),
                None if matches!(entry.play, Some(Command::PlayTv(_))) => {
                    television(ART, false, glass).into_any_element()
                }
                None => div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .justify_center()
                    .size(px(ART))
                    .rounded(glass.radius(9.0))
                    .bg(glass.accent.opacity(0.16))
                    .text_color(glass.accent_text)
                    .child(Icon::new(entry.icon).with_size(px(18.0)))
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
            // Anything a room can be handed can be pinned below the rooms.
            .when(
                matches!(entry.play, Some(Command::PlayMedia { .. })),
                |row| {
                    let pinned = Appearance::settings(cx).is_pinned(item);
                    let pin_id = SharedString::from(format!("{id}-pin"));
                    let label = if pinned {
                        format!("Unpin {}", item.title)
                    } else {
                        format!("Pin {} below the rooms", item.title)
                    };
                    let button = if pinned {
                        glass::filled_icon_button(pin_id, AppIcon::Pin, label, 28.0, glass)
                    } else {
                        glass::icon_button(pin_id, AppIcon::Pin, label, 28.0, glass)
                            .text_color(glass.text_faint)
                    };
                    row.child(button.on_click(cx.listener({
                        let item = item.clone();
                        move |_, _, _, cx| {
                            cx.stop_propagation();
                            let item = item.clone();
                            Appearance::update(cx, |settings| settings.toggle_pin(&item));
                        }
                    })))
                },
            )
            .map(|row| match (opens, play) {
                // Looked inside by the row, played whole by this button.
                (Some(_), Some(command)) => row
                    .child(
                        glass::icon_button(
                            SharedString::from(format!("{id}-play")),
                            AppIcon::Play,
                            format!("Play all of {}", item.title),
                            28.0,
                            glass,
                        )
                        .bg(glass.control)
                        .on_click(cx.listener(
                            move |this, _, window, cx| {
                                cx.stop_propagation();
                                this.send(command.clone(), cx);
                                this.browse_path.clear();
                                this.show(Page::Rooms, window, cx);
                            },
                        )),
                    )
                    .child(
                        Icon::new(AppIcon::Forward)
                            .with_size(px(12.0))
                            .text_color(glass.text_faint),
                    ),
                (Some(_), None) => row.child(
                    Icon::new(AppIcon::Forward)
                        .with_size(px(12.0))
                        .text_color(glass.text_faint),
                ),
                // A play button to aim for, though the whole row plays.
                (None, _) => row.child(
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
                ),
            })
            .into_any_element()
    }
}
