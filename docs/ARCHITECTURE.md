# Architecture

One Cargo workspace.

| Crate | Owns | Must not depend on |
|---|---|---|
| `kelpline` (`src/`) | The window, settings, state | - |
| `kelp-spotify` | Sign-in, Web API client, artwork, Soloist client, the open catalogue and library, the order of songs | GPUI |
| `kelp-sound` | Sound outputs, and the equaliser and extra volume through Equalizer APO | GPUI, Spotify |
| `kelp-loud` | The part that Equalizer APO loads to make music louder without distorting; `kelp-sound` builds it and carries it | Everything |
| `kelp-files` | Finding music files, their tags and covers, and playing them | GPUI |
| `kelp-embed` | Spotify's small web player and its website, in web views inside the window | GPUI |
| `kelp-update` | Finding a newer version on GitHub, downloading it and comparing its SHA-256 | GPUI |
| `kelp-windows` | Following Spotify's own app through Windows' media controls, its volume, shortcuts, asking Windows for an administrator, the window for Equalizer APO's outputs | GPUI |
| `tools/make-icon` | Draws the icon from the logo; not part of the app | - |

Who plays is one of four: Soloist (`kelp-spotify`), Spotify's small web player
(`kelp-embed`), Spotify's own app (`kelp-windows/official.rs`) or the player for files
(`kelp-files`). All take the same commands and send the same events, so the window doesn't
care which it is. The first three share one line (`Link`). Files have their own, and only
one of the two lines is on.

An open player without Spotify would be an app of its own that leaves
`kelp-spotify` out.

## The window

| File | Draws |
|---|---|
| `shell/stage.rs` | The root: lights, the strip, the moving marks, shortcuts |
| `shell/view.rs` | The layout, the library, the card, and shared parts such as buttons |
| `shell/bar.rs` | The player |
| `shell/browse.rs` | Song rows, columns, tips, moving between pages |
| `shell/search.rs`, `collection.rs`, `artist.rs`, `home.rs`, `bring.rs` | Pages |
| `shell/options.rs`, `looks.rs`, `quality.rs`, `widgets.rs` | Settings |
| `shell/scene.rs` | What is drawn behind the panels, the turning record and the tape |
| `shell/visit.rs` | Logging in, and Spotify's page for making an entry inside Kelpline |
| `shell/welcome.rs` | The welcome, where music comes from, the guided setup of Spotify |
| `shell/auto.rs` | Kelpline setting itself up |
| `shell/files.rs` | Music files beside Spotify |
| `shell/small.rs` | Listening without a key: the small player's place, signing in, the library on this PC |
| `shell/scroll.rs` | The handle beside long lists |
| `shell/renew.rs` | Newer versions: the card on the home page and the settings for it |
| `shell/keepsake.rs` | Everything in one file, the same as in the phone app |
| `shell/terms.rs` | The terms and privacy notes from `docs/` |
| `shell/queue.rs` | Adding to the queue, and its page |
| `shell/tuner.rs` | The equaliser over the page |
| `shell/menu.rs`, `mini.rs` | The menus for songs and lists, the mini player |
| `shell/playback.rs` | What the controls do |

- `Stage` is drawn on every frame. The library, page, card and player are `Pane`s:
  views that GPUI uses again until something in them changes, so scrolling a list
  costs nothing in the others.
- GPUI reuses nothing inside a view that it draws again, so panes can't be inside
  one another or inside another reused view.
- It also forgets window buttons and drag areas inside a reused view, so those
  stay in `Stage`.
- `shell/glide.rs` catches wheel steps before any list sees them and sends them on
  as small moves, one for each refresh.
- `shape.rs` holds the parts of the look that every length depends on, and
  `theme.rs` the colours. Drawing code takes both from there and has no colours of
  its own.
- Tips look at the text only once the pointer rests on it.

## Requests

- Everything that waits runs in the background and answers on the main thread.
  Answers for a page or search that is gone are ignored.
- A 429 without `Retry-After` room is reported. Looking up a pasted list waits for
  it, up to a minute.
- Playback state comes only from the player's events. Progress is extrapolated
  between events for display and is never treated as proof of playback.

## Playback

Kelpline keeps Soloist in `%LOCALAPPDATA%\Kelpline\player`. One press downloads it
from Spotify's own address, a copy the user already has is taken in, and an expired
one is replaced by itself, once per run. It is never part of Kelpline's own files,
because Spotify doesn't let others pass it on. It is bound to 127.0.0.1 and stops
when Kelpline closes. Its socket has no authentication, so any local process can control it.
This is a known limitation.

A job object of Windows' holds it to Kelpline (`kelp-windows/tied.rs`), so it also ends when
Kelpline crashes or is ended from the Task Manager. Versions before 5 could leave one behind
that played on without a window. Such a player, in Kelpline's own folder and with nobody that
started it, is taken over by the next Kelpline, and its memory is looked after as well.

Soloist has no option for the quality. It reads it from `settings/prefs` in its data folder
when it starts, and more specific files for each account count more. Spotify documents none of
this, so it can end with any version. `soloist/quality.rs` writes it before a start, and only if
the user chose something. For most accounts Spotify has moved the choice to its servers, which
Soloist notes in the account's file (`…quality_migrated_to_playback_settings`), and then ignores
what is written. In that case the settings show how to change it with Spotify's phone app, which
is the way that Spotify describes for devices. What is shown as the quality is always what
Soloist reports for the song.

Soloist can only start a list from its beginning. To start at a chosen song, the
app asks the Web API to play the list on Soloist's device from that song. A list
that was sorted or searched is sent as up to 100 songs. If the request
fails it is tried again: up to 8 times after a restart, when Spotify hasn't noticed
the device yet, and twice after a click. After that Soloist plays the one song, and
up to 30 that follow it are put in its queue. Why it failed goes to
`%LOCALAPPDATA%\Kelpline\problems.log`, without names, keys or addresses.

Soloist's queue takes one song at a time, at the end. It can't be reordered and
nothing can be taken out, so Kelpline doesn't offer that.

Soloist is only there for lossless. `shell/quality.rs`, in **Settings > Sound**, is the one place
that leads to its setup (`shell/welcome.rs`, `Assist`). Everywhere else the way in is the small
player, which needs no key.

## Newer versions

A release on GitHub has two files for Windows, and Kelpline takes the one that fits
(`install::Renews`). If the setup put it there, the new setup is started with `/SILENT /UPDATE=1`
and Kelpline quits. The setup leaves the shortcuts as they are and opens Kelpline again. Otherwise
the file is exchanged: a program that runs can't be written over, but it can be renamed. The new
one is started with `--after` and the number of the old process, waits until that has ended, and
removes what is left of it. A file is only used if its SHA-256 is the one that GitHub tells.
Neither is signed, so this trusts GitHub and the account that releases there.

## Without a key

`source.rs` has two answers to every question the pages ask: a connected account
(`api.rs`), or the open catalogue (`open.rs`). No page knows which it is, so both look and
work the same.

- Songs, albums and artists come from Apple's open search, which needs no key and allows
  about 20 requests a minute. Answers are kept for 15 minutes.
- ListenBrainz tells which song on Spotify each one is, for a whole list at once. Spotify
  names every artist and often repeats guests in the title, so each song is asked for in a
  few ways of writing it. What isn't there is left out of searches and marked in albums.
- Addresses that aren't Spotify's begin with `open:`.
- `shelf.rs` keeps liked songs, playlists and what was heard in `library.json`.

`open/picks.rs` suggests music there. ListenBrainz tells which songs people play together with
the twelve that say most about someone's taste, Apple has the covers, and the songs take
turns so that no single one decides everything. Artists that few people elsewhere listen to
have no such data; then their other songs are taken. Someone new gets Apple's charts of
their country. The answer is kept in `picks.json` for six hours.

## Lyrics

Spotify has no lyrics for apps. `lyrics.rs` asks LRCLIB for all entries of the song that are
at most four seconds longer or shorter. Anyone can add entries, and some have the times of
another version, even under the exact name: a sped-up remix had one with the times of the slow
song. So the entries vote, and one that most others agree with is taken.

Lines are timed by hand and are about 0.3 seconds late. Many entries also have a measured time
for every word, but with other line breaks. Each line is looked for among those words by its
letters, near its time by hand, and then takes the measured times. Of nine songs that were
tried on 2026-12-26, eight had them, for 368 of 388 lines. Without them the times are guessed:
long words take longer, and a line is sung about as fast as the others.

The page (`shell/lyrics.rs`) keeps a clock of its own, as players tell their place with small
jumps. The glow is the letters themselves, drawn faintly 42 times on a spiral around their place,
and only around those that are lit. Only lines in view are laid out. Only this page is drawn for
it, 60 times a second at most, and only while it is open and music plays.

## Playing a song that waits

Soloist can't be told to go to a song in its queue, but skipping keeps the order and what the
user has added. So Kelpline skips as often as needed, up to 15 songs. Further away, on another
device, or if the song didn't come up after 2.5 seconds, it is started in its list instead.
The other two players have the list themselves.

## Devices

`shell/speakers.rs` lists what Spotify can play on and moves the music there. While another
device plays, Spotify is asked every 2.5 seconds what is on (10 in the background), the
answer is put in the words of Kelpline's own player, and every command goes to that device.
The own player isn't listened to until it says that it plays again.

## Spotify's small player

- It is Spotify's player for websites (`open.spotify.com/embed`), as a page of its own.
  Nothing in it is changed or covered. Inside a page of Kelpline's, the browser holds back
  Spotify's cookies as those of another site, and the player then takes everyone for signed
  out and gives previews of half a minute.
- `kelp-embed/listen.js` runs in that page, and in no other of Spotify's. It passes on what
  the player says to the page around it, which here is itself. Commands go the same way as
  with Spotify's iFrame API: play, pause, resume, seek.
- The web views live on a thread of their own, in plain child windows. They lie above
  everything that GPUI draws, so Kelpline hides the player while a menu or the equaliser is
  open, and while the card slides.
- No browser runs until the first song. The page for signing in is closed as soon as
  Spotify leads away from it.
- `line_up.rs` decides what comes next, here and for music files. A playlist or album of
  Spotify's from a link goes into the player as a whole.
- A song of half a minute that isn't an advertisement means that Spotify knows nobody here.
  The page for signing in then opens once, and the song starts after that.
- Spotify's cookies aren't read.
- The volume is the one of Windows' mixer. Windows keeps it for the web views of all
  programs, so the old value is put back at the end.

## Data

- Tokens: Windows Credential Manager.
- Settings: `%LOCALAPPDATA%\Kelpline\settings.json`, written to a new file and then
  renamed. A damaged one is set aside. No tokens or keys in it.
- The library of people without a key: `%LOCALAPPDATA%\Kelpline\library.json`.
- What the web views keep, such as Spotify's cookies: `%LOCALAPPDATA%\Kelpline\browser`.
- Covers: in memory only, at most 20 MB opened. Lists use Spotify's 64 px ones and
  everything else 300 px, and larger pictures are shrunk when they are opened. One
  that is dropped is taken off the graphics card too.

## The equaliser and its setup

- Music files go through `kelp-files/tone.rs`: ten filters, the extra volume and a limiter,
  inside Kelpline. Nothing has to be installed.
- For everything else `kelp-sound` writes a file for Equalizer APO. Kelpline's setup puts
  APO's own unchanged installer into `extras`. It is only run when the user presses **Set it
  up**, and only if its length and SHA-256 are the expected ones (`kelp-sound/setup.rs`).
- That needs an administrator, so Kelpline starts itself once more for it (`src/apo.rs`,
  `--set-up-sound`), and Windows asks. That second one opens the installer so that nobody
  can change or swap it, checks it, runs it silently and restarts Windows' sound service.
- APO's installer opens its window for choosing the outputs even when it is silent.
  `kelp-windows/selector.rs` ticks the user's output there. If that doesn't work, the window
  stays open for the user.
- While there is no Equalizer APO, Kelpline looks for it again every few seconds, so one that is
  installed by hand works without starting Kelpline again.
- A build with `screen-check` never looks for the real Equalizer APO, and only says that it is
  for tests when somebody opens it by hand.

## Spotify's page for making an entry

`kelp-embed` opens `developer.spotify.com/dashboard/create` in a web view. `fill_in.js` runs in
that site only. It fills in the name, the description and the address, and ticks "Web API". It
never touches the terms or the button that saves. When the address of the page becomes
`/dashboard/<id>`, the id is taken from there, and the page for agreeing follows. If the page has
changed, the user does the same by hand.

## Installing and removing

`setup/kelpline.iss` installs for one user, without an administrator. The program alone can
do the same from its settings (`src/install.rs`). Both end in `--uninstall`, which closes an open
Kelpline, puts the sound back, and removes the sign-in and the settings. It keeps `library.json`
if the user wants that, or always when it is silent.

## Settings

Each page is a list of groups. `FINDER` in `options.rs` has every setting with other words for
it, for the search; a unit test reads the source and fails if one is missing. A look is one
`Look`, and themes are looks with a name. Backdrops are drawn by `scene.rs` with plain shapes,
at the frame rate the user allows, and stand still when nothing plays.

## Not built

Extensions. If they come, code runs in a sandbox with explicit permissions, and
never receives tokens, file access or process access.
