//! The lower half of the settings page: how Sonibar behaves rather than how
//! it looks. Shortcuts, notifications, saved scenes, alarms and updates.

use gpui_kit::component::{Icon, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, Context, InteractiveElement as _, IntoElement, ParentElement as _, Role,
    StatefulInteractiveElement as _, Styled as _, TestSupportExt as _, div, px,
};

use super::glass::{self, Glass};
use super::{Page, PopoverView};
use crate::assets::AppIcon;
use crate::hotkeys::{self, Action};
use crate::media::MediaItem;
use crate::settings::{Appearance, Settings};
use crate::sonos::Command;
use crate::update::{self, UpdateCheck};

/// The sections of the settings page that are not about how it looks.
pub(super) struct Preferences {
    /// The household's alarms and scenes, which lead the page: they are
    /// things to do, where the rest are things to set once.
    pub(super) household: Vec<AnyElement>,
    pub(super) behaviour: Vec<AnyElement>,
}

impl PopoverView {
    /// Looks for a newer release, unless one is already being looked for.
    fn check_for_updates(&mut self, cx: &mut Context<Self>) {
        if self.update_check == UpdateCheck::Checking {
            return;
        }
        // UI tests reach nothing beyond this process.
        if !self.household.read(cx).is_online() {
            self.update_check = UpdateCheck::Failed;
            cx.notify();
            return;
        }
        self.update_check = UpdateCheck::Checking;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let latest = cx
                .background_executor()
                .spawn(async { update::latest() })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.update_check = update::outcome(latest);
                cx.notify();
            });
        })
        .detach();
    }

    /// Opens or closes a scene's choice of what to play.
    fn toggle_scene_choosing(&mut self, name: &str, cx: &mut Context<Self>) {
        if self.scene_choosing.as_deref() == Some(name) {
            self.scene_choosing = None;
        } else {
            self.scene_choosing = Some(name.to_owned());
            // The choice is from what the household has saved.
            self.send(Command::LoadMedia, cx);
        }
        cx.notify();
    }

    /// Everything a scene could be set to play: what has been played from
    /// Sonibar lately, then the household's favourites, playlists and radio.
    fn scene_choices(&self, cx: &Context<Self>) -> Vec<MediaItem> {
        let household = self.household.read(cx);
        let mut choices: Vec<MediaItem> = Vec::new();
        let saved = household.library().into_iter().flat_map(|library| {
            library
                .favourites
                .iter()
                .chain(&library.playlists)
                .chain(&library.radio)
        });
        for item in household.recents().iter().chain(saved) {
            if item.is_playable() && !choices.iter().any(|known| known.uri == item.uri) {
                choices.push(item.clone());
            }
        }
        choices
    }

    pub(super) fn render_preferences(
        &self,
        settings: &Settings,
        glass: &Glass,
        cx: &mut Context<Self>,
    ) -> Preferences {
        let card = || glass::panel(glass).flex().flex_col().gap_1().px_3().py_2();
        let fine_print = |text: String| {
            div()
                .text_size(px(11.0))
                .text_color(glass.text_faint)
                .child(text)
        };

        let general = card()
            .child(
                glass::setting_row(glass, "Start at login", "Open Sonibar when you log in.").child(
                    glass::toggle(
                        "start-at-login",
                        "Start at login",
                        settings.start_at_login,
                        glass,
                    )
                    .on_click(cx.listener({
                        let enabled = !settings.start_at_login;
                        move |this, _, _, cx| {
                            this.settings_error = Appearance::set_start_at_login(cx, enabled)
                                .err()
                                .map(|error| {
                                    tracing::warn!("{error:#}");
                                    format!("{error}.")
                                });
                            cx.notify();
                        }
                    })),
                ),
            )
            .when_some(self.settings_error.clone(), |panel, error| {
                panel.child(
                    div()
                        .text_size(px(11.0))
                        .text_color(glass.danger)
                        .child(error),
                )
            })
            .child(
                glass::setting_row(
                    glass,
                    "Track notifications",
                    "Say so when a room moves on to another track.",
                )
                .child(
                    glass::toggle(
                        "notifications",
                        "Track notifications",
                        settings.notifications,
                        glass,
                    )
                    .on_click(cx.listener({
                        let enabled = !settings.notifications;
                        move |_, _, _, cx| {
                            Appearance::update(cx, |settings| settings.notifications = enabled);
                        }
                    })),
                ),
            );

        // Which room the shortcuts work on.
        let rooms = self.household.read(cx).speakers();
        let mut targets = vec![{
            let chosen = settings.default_room.is_none();
            glass::choice("default-room-auto", "Whatever is playing", chosen, glass)
                .on_click(cx.listener(|_, _, _, cx| {
                    Appearance::update(cx, |settings| settings.default_room = None);
                }))
                .into_any_element()
        }];
        for (index, room) in rooms.into_iter().enumerate() {
            let id = room.id.0;
            let chosen = settings.default_room.as_ref() == Some(&id);
            targets.push(
                glass::choice(("default-room", index), room.name.clone(), chosen, glass)
                    .on_click(cx.listener(move |_, _, _, cx| {
                        let id = id.clone();
                        Appearance::update(cx, |settings| settings.default_room = Some(id));
                    }))
                    .into_any_element(),
            );
        }
        let (_, rejected) = hotkeys::bindings(&settings.hotkeys);
        let bindings: Vec<AnyElement> = Action::ALL
            .into_iter()
            .map(|action| {
                let shortcut = action.shortcut(&settings.hotkeys);
                let understood = !rejected.iter().any(|bad| bad == shortcut.trim());
                h_flex()
                    .items_center()
                    .justify_between()
                    .h(px(24.0))
                    .child(
                        div()
                            .text_size(px(12.0))
                            .text_color(glass.text_dim)
                            .child(action.name()),
                    )
                    .child(
                        div()
                            .px_2()
                            .rounded(px(6.0))
                            .bg(glass.control)
                            .text_size(px(12.0))
                            .text_color(if understood { glass.text } else { glass.danger })
                            .child(if shortcut.trim().is_empty() {
                                "None".to_owned()
                            } else if understood {
                                hotkeys::display(shortcut)
                            } else {
                                format!("{shortcut}?")
                            }),
                    )
                    .into_any_element()
            })
            .collect();
        let shortcuts = card()
            .child(
                glass::setting_row(
                    glass,
                    "Global shortcuts",
                    "Control a room from any application.",
                )
                .child(
                    glass::toggle(
                        "hotkeys",
                        "Global shortcuts",
                        settings.hotkeys.enabled,
                        glass,
                    )
                    .on_click(cx.listener({
                        let enabled = !settings.hotkeys.enabled;
                        move |_, _, _, cx| {
                            Appearance::update(cx, |settings| settings.hotkeys.enabled = enabled);
                        }
                    })),
                ),
            )
            .children(bindings)
            .child(fine_print(
                "To change a shortcut, edit it in config.toml. A media key such as \
                 MediaPlayPause can be used where the system allows."
                    .to_owned(),
            ))
            .child(
                div()
                    .pt_2()
                    .text_size(px(12.0))
                    .text_color(glass.text_dim)
                    .child("They control"),
            )
            .child(h_flex().flex_wrap().gap_1p5().pb_1().children(targets));

        // Scenes, and the way through to the alarms.
        let choices = self.scene_choices(cx);
        let scenes: Vec<AnyElement> = settings
            .scenes
            .iter()
            .enumerate()
            .map(|(index, scene)| {
                let name = scene.name.clone();
                let choosing = self.scene_choosing.as_deref() == Some(scene.name.as_str());
                let plays = scene.plays.as_ref();
                let row = h_flex()
                    .items_center()
                    .gap_2()
                    .min_h(px(30.0))
                    .child(
                        Icon::new(AppIcon::Scene)
                            .with_size(px(14.0))
                            .text_color(glass.text_dim),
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
                                    .child(scene.name.clone()),
                            )
                            .when_some(plays, |words, item| {
                                words.child(
                                    div()
                                        .truncate()
                                        .text_size(px(11.0))
                                        .text_color(glass.text_dim)
                                        .child(format!("Plays {}", item.title)),
                                )
                            }),
                    )
                    .child({
                        let label = format!("Choose what {} plays", scene.name);
                        let id = ("scene-plays", index);
                        // Filled while the scene has something to play.
                        let button = if plays.is_some() {
                            glass::filled_icon_button(id, AppIcon::Music, label, 24.0, glass)
                        } else {
                            glass::icon_button(id, AppIcon::Music, label, 24.0, glass)
                                .text_color(glass.text_dim)
                        };
                        button.on_click(cx.listener({
                            let name = name.clone();
                            move |this, _, _, cx| this.toggle_scene_choosing(&name, cx)
                        }))
                    })
                    .child(
                        glass::icon_button(
                            ("scene-remove", index),
                            AppIcon::Close,
                            format!("Forget the scene {}", scene.name),
                            24.0,
                            glass,
                        )
                        .text_color(glass.text_dim)
                        .on_click(cx.listener(move |_, _, _, cx| {
                            let name = name.clone();
                            Appearance::update(cx, |settings| {
                                settings.scenes.retain(|scene| scene.name != name);
                            });
                        })),
                    );
                if !choosing {
                    return row.into_any_element();
                }

                // The choice: nothing, or one of what the household has.
                let choose = |id: gpui_kit::ElementId,
                              label: String,
                              item: Option<MediaItem>,
                              cx: &mut Context<Self>| {
                    let chosen = scene.plays.as_ref().map(|item| &item.uri)
                        == item.as_ref().map(|item| &item.uri);
                    let name = scene.name.clone();
                    glass::choice(id, label, chosen, glass)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            let (name, item) = (name.clone(), item.clone());
                            Appearance::update(cx, |settings| {
                                settings.set_scene_plays(&name, item);
                            });
                            this.scene_choosing = None;
                            cx.notify();
                        }))
                        .into_any_element()
                };
                let mut chips = vec![choose(
                    ("scene-plays-nothing", index).into(),
                    "Leave the music alone".to_owned(),
                    None,
                    cx,
                )];
                // What it plays now is offered even if the household has
                // since dropped it, so the choice shown is never a lie.
                let offered = plays
                    .filter(|item| !choices.iter().any(|known| known.uri == item.uri))
                    .into_iter()
                    .chain(&choices);
                for (place, item) in offered.enumerate() {
                    chips.push(choose(
                        format!("scene-plays-{index}-{place}").into(),
                        shortened(&item.title),
                        Some(item.clone()),
                        cx,
                    ));
                }
                let empty = chips.len() == 1;
                v_flex()
                    .child(row)
                    .child(h_flex().flex_wrap().gap_1p5().pt_1().pb_2().children(chips))
                    .when(empty, |picker| {
                        picker.child(fine_print(
                            "Nothing to choose from yet. Save a favourite in the Sonos app, \
                             or play something from Media."
                                .to_owned(),
                        ))
                    })
                    .into_any_element()
            })
            .collect();
        let (hover, active) = (glass.control, glass.control_hover);
        let household =
            card()
                .child(
                    h_flex()
                        .id("alarms")
                        .role(Role::Button)
                        .aria_label("Alarms")
                        .test_support()
                        .items_center()
                        .gap_2()
                        .h(px(34.0))
                        .mx(px(-6.0))
                        .px(px(6.0))
                        .rounded(px(9.0))
                        .cursor_pointer()
                        .hover(move |style| style.bg(hover))
                        .active(move |style| style.bg(active))
                        .on_click(
                            cx.listener(|this, _, window, cx| this.show(Page::Alarms, window, cx)),
                        )
                        .child(
                            Icon::new(AppIcon::Alarm)
                                .with_size(px(15.0))
                                .text_color(glass.text_dim),
                        )
                        .child(
                            div()
                                .flex_1()
                                .text_size(px(13.0))
                                .text_color(glass.text)
                                .child("Alarms"),
                        )
                        .child(
                            Icon::new(AppIcon::Forward)
                                .with_size(px(12.0))
                                .text_color(glass.text_faint),
                        ),
                )
                .child(div().h(px(1.0)).bg(glass.divider))
                .map(|card| {
                    if scenes.is_empty() {
                        card.child(v_flex().py_1().child(fine_print(
                        "No scenes saved. Group some rooms, then choose Save as a scene from \
                         the group's link button."
                            .to_owned(),
                    )))
                    } else {
                        card.children(scenes)
                    }
                });

        let checked = match &self.update_check {
            UpdateCheck::NotAsked => None,
            UpdateCheck::Checking => Some("Checking…".to_owned()),
            UpdateCheck::UpToDate => Some("This is the latest version.".to_owned()),
            UpdateCheck::Available(version) => Some(format!("Sonibar {version} is available.")),
            UpdateCheck::Failed => Some("Could not check just now.".to_owned()),
        };
        let available = matches!(self.update_check, UpdateCheck::Available(_));
        let about = glass::panel(glass)
            .flex()
            .flex_col()
            .gap_2()
            .p_3()
            .child(
                h_flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_size(px(13.0))
                            .text_color(glass.text)
                            .child(concat!("Sonibar ", env!("CARGO_PKG_VERSION"))),
                    )
                    .child(
                        glass::pill_button("quit", "Quit Sonibar", glass)
                            .on_click(|_, _, cx| cx.quit()),
                    ),
            )
            .child(
                h_flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_size(px(11.0))
                            .text_color(if available {
                                glass.accent_text
                            } else {
                                glass.text_dim
                            })
                            .child(checked.unwrap_or_default()),
                    )
                    .child(if available {
                        glass::chip("download-update", "Download", glass)
                            .on_click(|_, _, cx| cx.open_url(update::RELEASES))
                    } else {
                        glass::chip("check-updates", "Check for updates", glass)
                            .on_click(cx.listener(|this, _, _, cx| this.check_for_updates(cx)))
                    }),
            )
            .child(div().text_size(px(11.0)).text_color(glass.text_dim).child(
                "An unofficial, independent project. Not affiliated with, \
                 endorsed by or sponsored by Sonos, Inc.",
            ));

        Preferences {
            household: vec![
                glass::section_label(glass, "Household").into_any_element(),
                household.into_any_element(),
            ],
            behaviour: vec![
                glass::section_label(glass, "General")
                    .pt_2()
                    .into_any_element(),
                general.into_any_element(),
                glass::section_label(glass, "Shortcuts")
                    .pt_2()
                    .into_any_element(),
                shortcuts.into_any_element(),
                glass::section_label(glass, "About")
                    .pt_2()
                    .into_any_element(),
                about.into_any_element(),
            ],
        }
    }
}

/// A title cut down to fit a chip.
fn shortened(title: &str) -> String {
    const LONGEST: usize = 28;
    if title.chars().count() <= LONGEST {
        title.to_owned()
    } else {
        let kept: String = title.chars().take(LONGEST - 1).collect();
        format!("{}…", kept.trim_end())
    }
}
