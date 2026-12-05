# Unreleased

Changes that should be included in the next release go here. Keep this file current during normal development; move the relevant notes into `docs/releases/<version>.md` only when preparing a release.

## Added

- A scene can start something playing. In Settings, the note beside a saved scene chooses from recently played items, favourites, playlists and radio stations; the scene's button below the room list then groups the rooms, sets their volumes and starts it.

## Changed

- The clear backdrop lets a little less of the desktop through, and text on any see-through backdrop is strengthened further when needed, so the popover stays readable over a white window in a dark theme or a black one in a light theme. Frosted and solid look as they did.

## Fixed

- The link button of a grouped room is now filled with the accent colour, so it can be read on the card of a playing room. It was an accent-coloured icon on an accent-tinted card, which all but vanished in themes such as Solarized Dark.
- Buttons filled with the accent colour (pause, the link button of a grouped room, the chosen chip of a row) stay filled under the pointer. They used to take the faint hover wash of an ordinary button, which made them look switched off.
- Accent-coloured icons and text drawn on the glass (shuffle and repeat when on, the current track in the queue, the note for audio without artwork, the tick beside the chosen theme) are strengthened where a theme's accent sits too close to its background.

## Removed

No removals recorded yet.
