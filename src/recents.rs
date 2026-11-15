//! What has been played from Sonibar lately, kept between launches so it can
//! be started again in a click.

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context as _, Result};
use serde::{Deserialize, Serialize};

use crate::media::MediaItem;

/// How many items are remembered.
const LIMIT: usize = 8;

#[derive(Default, Serialize, Deserialize)]
struct Stored {
    #[serde(default)]
    recent: Vec<MediaItem>,
}

/// The most recently played items, newest first.
#[derive(Default)]
pub struct Recents {
    items: Vec<MediaItem>,
    /// Where the list is saved. `None` in tests, which must not touch the
    /// user's files.
    path: Option<PathBuf>,
}

impl Recents {
    /// `recents.toml`, beside the settings file.
    pub fn path() -> Option<PathBuf> {
        Some(dirs::config_dir()?.join("sonibar").join("recents.toml"))
    }

    /// Reads the saved list. A missing or unreadable file is an empty list:
    /// nothing here is worth stopping the app for.
    pub fn load(path: Option<PathBuf>) -> Self {
        let items = path
            .as_deref()
            .and_then(|path| fs::read_to_string(path).ok())
            .and_then(|text| toml::from_str::<Stored>(&text).ok())
            .map(|stored| stored.recent)
            .unwrap_or_default();
        Self { items, path }
    }

    pub fn items(&self) -> &[MediaItem] {
        &self.items
    }

    /// Puts an item at the front of the list, and saves it.
    pub fn record(&mut self, item: &MediaItem) {
        self.items.retain(|recent| recent.uri != item.uri);
        // Played from the list, it plays: a library album is not opened up
        // to look inside again.
        self.items.insert(
            0,
            MediaItem {
                browse: None,
                ..item.clone()
            },
        );
        self.items.truncate(LIMIT);
        if let Some(path) = &self.path
            && let Err(error) = save(&self.items, path)
        {
            tracing::warn!("could not save what was played: {error:#}");
        }
    }
}

fn save(items: &[MediaItem], path: &Path) -> Result<()> {
    let stored = Stored {
        recent: items.to_vec(),
    };
    let text = toml::to_string_pretty(&stored).context("could not encode the list")?;
    if let Some(directory) = path.parent() {
        fs::create_dir_all(directory)
            .with_context(|| format!("could not create {}", directory.display()))?;
    }
    let temporary = path.with_extension("toml.tmp");
    fs::write(&temporary, text)
        .with_context(|| format!("could not write {}", temporary.display()))?;
    fs::rename(&temporary, path).with_context(|| format!("could not replace {}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(title: &str) -> MediaItem {
        MediaItem {
            title: title.to_owned(),
            description: Some("A service".to_owned()),
            art_url: None,
            uri: format!("x-test:{title}"),
            metadata: "<DIDL-Lite xmlns=\"x\">'quoted'</DIDL-Lite>".to_owned(),
            collection: true,
            browse: None,
        }
    }

    #[test]
    fn the_newest_comes_first_without_repeats() {
        let mut recents = Recents::default();
        for title in ["a", "b", "a", "c"] {
            recents.record(&item(title));
        }
        let titles: Vec<&str> = recents
            .items()
            .iter()
            .map(|item| item.title.as_str())
            .collect();
        assert_eq!(titles, ["c", "a", "b"]);

        for index in 0..20 {
            recents.record(&item(&index.to_string()));
        }
        assert_eq!(recents.items().len(), LIMIT);
        assert_eq!(recents.items()[0].title, "19");
    }

    #[test]
    fn the_list_survives_a_restart() {
        let directory =
            std::env::temp_dir().join(format!("sonibar-test-{}-recents", std::process::id()));
        let _ = fs::remove_dir_all(&directory);
        let path = directory.join("recents.toml");

        let mut recents = Recents::load(Some(path.clone()));
        assert!(recents.items().is_empty());
        recents.record(&item("Radio"));
        recents.record(&item("Album"));

        let reloaded = Recents::load(Some(path));
        assert_eq!(reloaded.items(), [item("Album"), item("Radio")]);
    }
}
