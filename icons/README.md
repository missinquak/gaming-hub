# Icons

All icons come from the SVG Repo collection "Game Menu Icons"
(https://www.svgrepo.com/collection/game-menu-icons/), under the SVG Repo
License: free for personal and commercial use, attribution not required, but
they may not be redistributed as a standalone icon pack.
https://www.svgrepo.com/page/licensing/

- `ui/`: interface icons, used through `ui/theme/icons.slint`.
- `avatars/`: built-in profile icons, listed in `Icons.avatars`. Profiles store
  the position in that list, so only append new icons at the end (and update
  `AVATAR_ICON_COUNT` in `src/profile.rs`).

Every file is a single black path cropped to its glyph, and the UI tints it
with `colorize`, so icons follow the theme colours.

## Adding an icon

1. Download the SVG from the collection into `ui/` or `avatars/`, with a short
   kebab-case name.
2. Crop it: `python3 tools/normalize-icons.py 0.86 icons/ui/<name>.svg`
   (use `0.80` for avatars). Needs ImageMagick and Pillow.
3. Add it to `ui/theme/icons.slint`.
