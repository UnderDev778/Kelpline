# UI specification

This is Kelpline's own design. Screenshots are tested against this file.

## Idea

Panels float over soft light that takes its colours from the cover of the song
that is playing. A theme changes the whole app: layout, surfaces, shapes, type,
rows and colours, not only the colours.

## Logo

A K grown from kelp: a stalk and two leaves on dark water. `assets/logo.svg` is
the source, `assets/logo-small.svg` a plainer one for sizes below 32 px, and
`tools/make-icon` draws the `.ico` and `.png` from them.

## Layout

- A strip across the top, 52 px: fold the library, back, search, the user's picture
  and name with a menu, and the window's buttons on their own at the far end. Nothing
  scrolls under it.
- Library, 236 px with names or 76 px with covers only: Home, Liked songs, Queue,
  playlists with a + to make one, and Settings. Names go first when the open page
  would get narrower than 560 px, and then the card.
- The open page.
- The now playing card, 284 px: cover, song, links, and what plays next with the
  time until it starts.
- The player: the song's line across its top edge, play controls on the left, the
  song, sound quality, and the other controls on the right. Bottom, top or
  floating inside the page. Lists end above a floating player.

The gap between panels is 12 px in the default theme. The smallest window is
720 x 520.

## Themes

| Name | What makes it different |
|---|---|
| Turntable | The cover on a record that turns, on the left; a wave as the line, covers only |
| Observatory | Stars that come closer, a record, a floating player, no panels |
| Outrun | Pink and violet over a horizon with a grid, player on top, a wave |
| Tide | Waves behind blurred glass, blue-green, the card on the left |
| Sunburst | Rays from the corner, solid panels far apart, the line in blocks |
| Snapshot | Light, the cover as a photo with a white edge, dots, Georgia |
| Mixtape | Light, a tape that turns, hard shadows, the line in blocks, Verdana |
| Halftone | Light and red like a printed comic, large dots, hard shadows |
| Kelp (default) | Frosted glass in the song's colours |
| Drift | Library as covers, card on the left, floating player, large titles |
| Aurora | Its own green light, very round, always drifting, player on top, no card |
| Poster | Solid blocks, 3 px lines, hard shadows in the accent, Bahnschrift |
| Paper | Light background, no panels, ruled lists, Georgia |
| Ledger | One-line rows with every column, player on top, no covers or gaps |
| Black | Pure black, no panels, no card, Bahnschrift titles |
| Terminal | Consolas in amber on black, one-line rows |
| Sunset | Orange into pink, always drifting, large titles |
| Ocean | Deep blue, the strongest blur, compact rows, card on the left |
| Nebula | Violet with blue and pink, floating player, covers only, very round |
| Vapor | Pink and blue behind dense glass, tinted text, thick lines |
| Ember | Dim red on solid panels, player on top, compact rows |
| Midnight | Quiet navy on solid panels, covers only |
| Arcade | Three far colours, 3 px lines, no corners, Consolas |
| Mono | Only greys, no card |
| Meadow | Light, green and yellow, floating player, Verdana |
| Sakura | Light, pink, the roundest, roomy rows, card on the left |

They are offered in four groups: built differently, in the colours of the song, with
colours of their own, and light.

A look can also change these, each by itself:

- What the cover lies in: nothing, a record, a photo or a tape. The cover itself always
  stays whole. Records and tapes turn only while music plays.
- What is behind the pages: soft light, stars, a horizon, rays, waves or dots.
- The line of the song: a bar, a wave, blocks or thin. The wave is made up from the song's
  address, not measured, and the app says so.

## Settings

A list of pages on the left with a search over it, and the open page beside it: Themes,
Colours and style, Layout, Sound, Playing, Music and account, Window and start, Shortcuts,
About. The search goes through every setting and other words for it, opens the page and marks
the setting for a moment. Themes shows each look as a small drawing of the app wearing it.
Looks can be saved, copied as text and pasted. A theme keeps the user's size and motion
choices.

## Colour

- `src/palette.rs` finds up to three separate hues in the cover, strongest first.
- Lights are set to one brightness whatever their hue, so text stays readable.
  A test goes through both backgrounds, plain and tinted text, 36 hues, 3 strengths
  and 3 glows: text needs 4.5:1, tips 7:1, buttons 4.5:1 and the accent 3:1.
- Lines and sliders flow from the second colour into the accent; both are equally
  bright. A look's own colours are up to 90 degrees apart, which the user can set.
- A new song fades in over 1.1 seconds. With no song, or a grey cover, the palette
  is slate.
- Nothing is said by colour alone: lit controls also have a plate and a dot,
  switches a tick, and songs that can't be played a crossed circle with a tip.

## Type

Sofia Sans (SIL OFL) is bundled. The other five fonts come with Windows. Titles
are 26, 36 or 50 px and rows 14 to 16 px, before the user's size of 80 to 140%.

## Surfaces

Glass is a live blur (90 for panels, 52 for a floating player) with a tint and a
bright top edge. See `vendor/gpui_renderer_d3d11/KELPLINE-CHANGES.md`. Solid mixes
the ground with a little of its colour. None leaves only the contents.

## Lists

- Number, cover, title over artists, album, day added, length, a plus for the queue
  that shows while the row is hovered or focused, and dots for the menu. Columns leave when there is no room; the title always keeps 100 px.
- In a low window the header shrinks to one line, so that songs get the room.
- The names over the columns sort, and turn the order around when pressed again.
  "Find in this list" keeps what matches. Both load the whole list first, and the
  songs then play in the order shown.
- Texts that were cut off are shown in full when hovered, and only those.
- One-line rows have the artists in a column of their own.

## Pages

Home, search, playlist, album, artist, queue, new playlist and settings.

- Search shows the best result, five songs, and a line each of artists, albums
  and playlists. A filter shows one kind and goes on until Spotify has no more.
  Spotify's logo is above its results. YouTube and SoundCloud each have a part of
  their own below, and a small button at the top, that open their search in the
  browser.
- While Soloist has never been signed in, the player shows the one step that is
  left and a button that opens Spotify's app. After that it says so once, and
  later starts only show "Connecting to Spotify" for a moment.
- The search box is empty on other pages, and shows its words again when going back.
- New playlist takes a list copied from anywhere, looks for each song on Spotify
  and marks what to check and what wasn't found.
- A song's menu separates "Never play" from the rest.

## Profile

The picture and name come from Spotify and open a menu: the user's page, the plan,
settings and disconnecting. Without a picture there is the name's first letter.
Settings > Music and account shows them large with a Premium mark once the player is linked,
because the player only works with Premium. Spotify doesn't tell apps which kind of
plan it is, so a button leads to its own page instead of a guess.

## Queue

A song is added with the plus in its row, a middle click, Q on the focused row or its
menu. The button over a list adds what the list shows, up to 100 songs. Albums and
playlists have a menu of their own with the right mouse button. If nothing is loaded,
adding plays.

## Lyrics

- Ctrl+J, the button in the player or the one on the card. The page has nothing but the
  words, 31 px and bold, with the sung line at two fifths of its height.
- The sung line lights up letter by letter in the accent colour, for as long as each word is
  sung, and glows. A word that was just sung glows the most. The glow follows the look's own
  setting for light. A soft light lies behind the line.
  Other lines are darker the further away they are. A long pause shows three dots.
- The page glides to the next line. Scrolling stops that for four seconds. Pressing a line
  jumps to it in the song. With motion off, it moves at once.
- A small control in the corner shifts the words by tenths of a second, for headphones that
  are late. It stays that way.

## Devices

- The button beside the volume opens a list: this PC first, then the others with a picture
  of what they are. The one that plays has the accent colour and a tick.
- While another device plays, its name is in the player in place of the quality, and the
  button shows its picture.

## Equaliser

Opens from the player or with Ctrl+E, over the page. Sixteen ready-made sounds and ten
sliders. While Windows lacks the part that does the work, it says so, offers that part,
and points to Windows' own bass boost. Raised bands lower everything by two thirds as
much, so that loud songs keep from distorting without the rest getting too quiet. The
bass sounds raise 31 and 62 Hz, leave 250 Hz alone and lift voices a little: the first
ones raised the low mids too, and the owner heard muffled voices.

## What opens over the page

Menus, the equaliser and messages are the same glass and light as the panels, with a
78% tint so that they can be read over any cover.

## Motion

- Light, the playback line and the bars beside the playing song move at the
  screen's refresh rate, at most 120 times a second. They move only while music
  plays in the window in front, and ease in and out over about half a second.
- Behind other windows only the clock updates, once a second. At rest nothing
  redraws.
- Transitions and scrolling run at the screen's full rate.
- A step of the mouse wheel glides 100 px and settles in about a third of a second.
  More steps add up, turning back is immediate, and a click stops it. Touchpads
  keep their own movement.
- New songs and pages rise and fade in over 0.42 seconds. The groups of a settings
  section do so one after another, 0.06 seconds apart.
- The library folds and the card closes in 0.34 seconds. The names stay until half
  the way, so nothing is squeezed.
- A part of the settings unfolds from under its name in 0.32 seconds while its arrow
  turns, and folds up the same way. A switch slides when it is pressed.
- All of this stops with Animations off.

## Spotify content

Covers are shown whole, with nothing over them and corners of 4 or 8 px. Songs,
playlists and the playing song link back to Spotify. The full logo, white on dark and
black on light looks, is above search results. Other pages don't have it yet.
