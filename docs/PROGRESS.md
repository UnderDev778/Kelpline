# What is checked

"The owner" is the person who has Kelpline made and tries it with a real account.

Updated 2026-12-30, for 0.4.0. The owner tried a test build of 0.3.0 on 2026-12-26 and said that it works;
which parts were tried isn't noted. Nothing that is new since 0.3.2 has been tried with the real
Spotify yet.

| Item | Status | Evidence |
|---|---|---|
| Layout, 33 themes, look settings | VERIFIED LOCALLY | `tools/settings-check.ps1`; every theme was looked at on the screen, some also at 720 x 520 and 1900 x 1000 |
| Moving around with Tab, and pressing with Space and Enter | VERIFIED LOCALLY | `tools/settings-check.ps1 -Parts 20`. It never worked up to 0.3.2, which nobody had noticed |
| Settings with pages and a search | VERIFIED LOCALLY | `tools/settings-check.ps1`; a unit test fails if a setting can't be found by its name |
| Records, tapes, backgrounds, the line, where the player is | VERIFIED LOCALLY | Looked at in the eight new themes. That nothing is drawn while the window is hidden is part of `tools/browse-check.ps1 -Parts 1` |
| The setup, updating with it, uninstalling | VERIFIED LOCALLY | `tools/setup-check.ps1` under a name of its own (18 checks). A real update from 0.3.2 wasn't tried |
| Uninstalling removes the settings, and songs that are only here are asked about | VERIFIED LOCALLY | `tools/setup-check.ps1`, `tools/settings-check.ps1 -Parts 9` |
| Equalizer APO with one press | PARTLY VERIFIED | `tools/settings-check.ps1 -Parts 18` with a made-up installer. The real one needs an administrator and a restart, and wasn't run |
| Equalizer APO installed by hand while Kelpline is open | VERIFIED LOCALLY | `tools/settings-check.ps1 -Parts 18` |
| Spotify's player ends with Kelpline, also from the Task Manager, and one that was left behind is taken over | VERIFIED LOCALLY | `tools/settings-check.ps1 -Parts 2, 6`; unit tests in `kelp-windows/tied.rs`. The owner had one that played on without a window |
| The equaliser for music files, without any setup | VERIFIED LOCALLY | `tools/settings-check.ps1 -Parts 18`; unit tests in `kelp-files` measure each band |
| "Log in with Spotify" as the one main button | VERIFIED LOCALLY | `tools/settings-check.ps1 -Parts 11, 12` with a made-up player |
| Filling in Spotify's form for playlists | IMPLEMENTED - UNVERIFIED | `tools/settings-check.ps1 -Parts 17` with a copy of the form that has the same names. Never tried on Spotify's page, which needs the owner to sign in |
| Lossless: choosing it, and showing what really plays | PARTLY VERIFIED | `tools/settings-check.ps1 -Parts 19` with a made-up player. The owner's account keeps the choice at Spotify, so it has to be made once in Spotify's phone app. Not heard yet. Before, the made-up player always said "Lossless", whatever was set |
| Profile picture, name, menu and page | VERIFIED WITH SPOTIFY | The owner's name and picture showed on 2026-12-26; `tools/settings-check.ps1 -Parts 7` |
| Folding the library and closing the card smoothly | VERIFIED LOCALLY | `tools/settings-check.ps1 -Parts 1` follows it step by step |
| Colours from the playing cover | VERIFIED WITH SPOTIFY | Compared before and after on 50 covers from the owner's library: blue stays blue, grey stays grey, and skin no longer decides. Unit tests for contrast in every colour |
| Sign-in, saved session | VERIFIED WITH SPOTIFY | The owner signed in; playlists, covers and song lists loaded |
| Search with filters, playlist, album and artist pages, home | IMPLEMENTED - PARTLY VERIFIED | On-screen checks against `stand_in_api`; an earlier version showed the owner's playlists |
| Sorting, finding in a list, making playlists, taking songs out | IMPLEMENTED - UNVERIFIED | `tools/browse-check.ps1` against `stand_in_api`; never tried on a real library |
| Lists copied from YouTube and SoundCloud | IMPLEMENTED - PARTLY VERIFIED | Unit tests with the lines that one real page of each gave; no whole page brought in yet |
| Setting up Soloist's key in the app, which only lossless leads to now | VERIFIED LOCALLY | `tools/settings-check.ps1` with a made-up key; the real Soloist took one in a throwaway folder |
| Playing on its own through Soloist | VERIFIED WITH SPOTIFY | On 2026-12-26 a real song played with Spotify's app closed: the sound output's level moved for 5 seconds without a gap, quality "High". After a restart Soloist signed in by itself |
| Starting a song inside its playlist on the real player | VERIFIED WITH SPOTIFY | After a restart of the PC the owner's playlist went on with shuffle, and nothing was logged. Changing the loudness while a song plays, which once lost the playlist, has not been tried again |
| The queue: rows, whole lists, its page | VERIFIED WITH SPOTIFY | A song added with the plus was next on the real player on 2026-12-26; whole lists only with `tools/browse-check.ps1 -Parts 3` |
| Getting, keeping and renewing the player | PARTLY VERIFIED WITH SPOTIFY | The owner's download was taken into Kelpline's folder and runs from there. Downloading and renewing are checked with a made-up download (`tools/settings-check.ps1 -Parts 6`) |
| Equaliser in the player with 16 ready-made sounds | VERIFIED WITH SPOTIFY | On 2026-12-26, after the restart, with a real song: the level at the owner's headset followed the settings (-12 dB asked, -11.9 measured) and Kelpline's own file. Test tones show the right pitches are raised (`tools/equaliser-check.ps1`). How it sounds is for the owner to say |
| Settings that arrive, unfold and slide | VERIFIED LOCALLY | `tools/settings-check.ps1 -Parts 1` follows the unfolding step by step |
| Showing that one step, and noticing when it is done | VERIFIED LOCALLY | `tools/settings-check.ps1 -Parts 5` with a stand-in |
| Volume past 100% | VERIFIED WITH SPOTIFY | Turning up did nothing once songs reached the maximum, as the owner noticed. `kelp-loud` raises what is between the peaks. With real songs on 2026-12-26 the peaks stayed at 0.97 of the maximum and never reached it, at every setting up to 400% (before: at the maximum 89 to 100% of the time). With made-up music 400% gives +7.8 dB |
| Raised equaliser bands don't make the rest quieter | PARTLY VERIFIED | On the owner's PC Extra bass took 3 to 6 dB off the whole song. The loud part now catches those peaks, so a quarter of the room is enough: about 3.5 dB more for voices in `kelp-loud`'s test. Not measured with a real song since |
| The volume is kept between starts | VERIFIED LOCALLY | `tools/settings-check.ps1 -Parts 2` with a stand-in; the real player's 100% was saved in the owner's settings |
| The handle beside long lists | VERIFIED LOCALLY | `tools/browse-check.ps1 -Parts 4` with a playlist of 900 songs |
| Playing through Spotify's own app, for accounts without Premium | VERIFIED LOCALLY | `tools/settings-check.ps1 -Parts 8` with a made-up app in Windows' media controls. Never tried with Spotify's app, for which `cargo run -p kelp-windows --example watch_app` prints what it reports: whether it starts a song by itself when it is opened from Kelpline is not known |
| Lyrics that light up and glow | PARTLY VERIFIED | `tools/settings-check.ps1 -Parts 15` with made-up words. The owner found them off the beat on 2026-12-26: a wrong entry was taken, and lines are timed late by hand. Since then the entries vote and the measured times of words are used, for 38 of 39 lines of the owner's song. With 0.3.1 the owner said that the words are on the beat. The stronger glow of 0.3.2 was looked at in pictures only |
| Pressing a song under Up next or on the page of the queue plays it | VERIFIED LOCALLY | `tools/settings-check.ps1 -Parts 16` for the player with Premium and `-Parts 12` for Free accounts, with made-up players. The owner said of 0.3.1 that it works fully |
| Devices: listing them, moving the music, steering it, coming back | VERIFIED LOCALLY | `tools/settings-check.ps1 -Parts 14` with a made-up phone. Never tried with a real one |
| Suggestions on the home page, without a key | VERIFIED WITH THE REAL SERVICES | `cargo run -p kelp-spotify --example find_picks` on 2026-12-26: four songs led to 28 fitting ones in 5 seconds; someone new got 21 popular songs. Pictures of the page with real covers were looked at. Whether they suit the owner's taste is for the owner to say |
| Start menu, desktop and opening with Windows, chosen in the welcome or in settings | VERIFIED LOCALLY | `tools/settings-check.ps1 -Parts 9, 10, 11`, in folders of their own. A real start of Windows wasn't tried |
| The volume of other web views is put back, also after Kelpline was ended by force | VERIFIED LOCALLY | A check that was aborted had left 70% on the owner's PC. It was put back, and a unit test covers it now |
| Listening without a key, for Free accounts: search, albums, artists, liked songs, playlists, history, queue, signing in | VERIFIED WITH SPOTIFY | `tools/settings-check.ps1 -Parts 12` with made-up services and a made-up player. The real search and Spotify's real player were tried signed out on 2026-12-26: six searches found the original first or among the first, albums were complete or nearly, and the player starts, pauses, goes on, jumps and changes songs. The first version put the player inside a page of Kelpline's, where the owner only got previews although signed in; there the browser held back Spotify's cookies. Since then two whole songs were heard with a real sign-in on 2026-12-26: Spotify first gave a preview, Kelpline opened the page for signing in, and the songs played from there. Signing in with Google, Facebook or Apple wasn't tried on its own |
| Disconnecting the account while the linked player goes on, and connecting again | VERIFIED WITH SPOTIFY | The owner ran into it on 2026-12-26: only the first page was left, with no way back. `tools/settings-check.ps1 -Parts 13` repeats the steps. The owner then connected again with one press and got the playlists back |
| Equaliser changes while Equalizer APO reads its settings | VERIFIED LOCALLY | A unit test holds the file open as APO does. The owner saw the error before that; not seen since |
| Music files: finding, tags, covers, playing, queue, resuming | VERIFIED LOCALLY | 11 unit tests without a sound; `tools/settings-check.ps1 -Parts 10` with made-up WAV files; MP3, FLAC, M4A (AAC and ALAC), OGG and WAV made with ffmpeg are read, play and can be jumped in. An MP3, a FLAC and an M4A reached the owner's sound card at the level asked for (`cargo run -p kelp-files --example play_file`); not listened to yet |
| The welcome: look, layout, where the music is | VERIFIED LOCALLY | `tools/settings-check.ps1 -Parts 10` |
| "Set it all up for me": look, music, Spotify's small player, Start menu | VERIFIED LOCALLY | `tools/settings-check.ps1 -Parts 11`, with and without Spotify's app, in folders of its own. Closing it early brings the welcome back the next time |
| Giving memory back | VERIFIED LOCALLY | `tools/memory-measure.ps1`, before and after |
| The guided setup of Spotify | PARTLY VERIFIED | The first page and getting the player with stand-ins (`-Parts 6, 8`); nobody has gone through all of it on Spotify's page |
| White in the colours of the song | VERIFIED LOCALLY | Unit tests with made-up covers |
| The Start menu entry, and removing it | VERIFIED LOCALLY | `tools/settings-check.ps1 -Parts 9` in folders of its own |
| Shortcuts, media keys, mini player, sleep timer | VERIFIED LOCALLY | `tools/settings-check.ps1`; media keys only in unit tests |
| Logo and program icon | VERIFIED LOCALLY | Drawn at 16 to 256 px and looked at |
| Motion and gliding lists | VERIFIED LOCALLY | `tools/frame-measure.ps1`, `tools/browse-check.ps1` |
| Newer versions: finding, downloading, comparing, taking the place of the old one | VERIFIED LOCALLY | 7 unit tests; `tools/settings-check.ps1 -Parts 21` with a made-up GitHub exchanges the file of a running Kelpline and opens the new one. The way through the setup: `tools/setup-check.ps1`. Not done with a real release yet, as 5.0.0 is the first that can |
| Everything in one file, and back | VERIFIED LOCALLY | Unit tests; `tools/settings-check.ps1 -Parts 22` |
| Files as loud as each other, `.lrc` files and words in tags | VERIFIED LOCALLY | Unit tests; not listened to |
| Finding the entry that Kelpline made before | PARTLY VERIFIED | Tried on a made-up list and form in a browser. Nobody has seen it on Spotify's own page yet |
| Extensions | Not started | - |
| The project's page, guide, terms, privacy notes, automatic checks | IMPLEMENTED | - |

Checks: 104 unit tests in the app, 20 in `kelp-files`, 68 in `kelp-spotify`, 12 in `kelp-sound`,
15 in `kelp-windows`, 7 in `kelp-update`, 6 in `kelp-loud` and 8 in `kelp-embed`, Clippy with warnings denied,
`tools/browse-check.ps1` (51 checks), `tools/settings-check.ps1` (181 in 22 parts),
`tools/setup-check.ps1` (21), `tools/click-check.ps1` (6), `tools/capture.ps1` and
`tools/frame-measure.ps1`.
Their windows stay behind the user's own. Run them one at a time, and not while
something is being built, because some of them watch the clock.

## Known problems

- If Spotify can't start a song on Kelpline's player, only that song plays, and a
  message says so.
- A sorted or searched list plays at most 100 songs, because Spotify takes no more
  at once.
- Kelpline doesn't read Windows' setting for turning animations off.
- The Spotify logo that Spotify's rules ask for is only on the search page.
- The playback line can't be changed from the keyboard, except in steps of 10
  seconds with Shift and the arrows.
- Soloist's socket has no authentication, so any local program can control it.
- Spotify's small player lies above everything that Kelpline draws, so it disappears while
  a menu or the equaliser is open.
- Without a key, a song whose name Spotify writes in an unusual way may not be found.

## Building

A very long path to the project can exceed what the linker accepts. Set `CARGO_TARGET_DIR`
to a short folder then. Two GPUI crates are patched copies in `vendor/`; each has a
`KELPLINE-CHANGES.md`. The icon needs the Windows SDK's `rc.exe`.
