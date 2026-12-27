# Performance

Single runs on 2026-12-25 with 100% scaling, on an i7-7700, GTX 1650 and 32 GB
RAM, Windows 10 19045, 180 Hz screen. CPU is a share of one core.

| Measure | Result | Target | Met |
|---|---|---|---|
| Private memory with the owner's library open | 102 MB | under 200 MB | Yes |
| Private memory after browsing (debug build, made-up covers) | 100 MB | under 200 MB | Yes |
| The same with the mini player open | 113 MB | under 200 MB | Yes |
| CPU at rest, over 28 s | about 0.3% | near zero | Yes |
| Music playing, window in front | 90 frames a second, 12-22% CPU, 14-33% GPU | - | - |
| Steady scrolling through 120 songs, paused | 167-179 frames a second, 2.9 ms each | full screen rate | Yes |
| Music playing, window behind others | 1 frame a second, 1% CPU | near zero | Yes |
| Paused, window in front | no frames, 0.4% CPU | near zero | Yes |
| New song fading in | 78 frames in 0.42 s | full screen rate | Yes |
| Program size | 23 MB, about 3 MB more with the icon and new pages | - | - |

Memory on 2026-12-26, with covers as large as Spotify's, in what Task Manager shows
(all reserved memory in brackets):

| After | Before | Now |
|---|---|---|
| Opening | 33 MB (103) | 24 MB (82) |
| 30 songs | 86 MB (202) | 37 MB (103) |
| 60 songs | 139 MB (271) | 43 MB (117) |

The player's largest cover is 640 px, 1.6 MB once opened, and was used even for the
36 px pictures under "Up next". On the owner's PC it had reached 98 MB (233) after an
hour. "Before" is an optimized build and "Now" a debug build. The released version
showed 28 to 30 MB (92) in its first minutes with the owner's library,
and 12 MB (101) after an hour that was partly spent behind a game.

`tools/memory-measure.ps1` goes through the same steps each time, here with an optimized
build that has the checks in it, in what Task Manager shows (all reserved memory in
brackets), on 2026-12-26:

| After | Before | Now |
|---|---|---|
| Opening, with a song playing | 24 MB (88) | 23 MB (85) |
| Four playlists scrolled | 27 MB (96) | 10 MB (88) |
| Six songs on, settings, home | 37 MB (110) | 22 MB (106) |
| With another window in front | 37 MB (109) | 9 MB (107) |
| Back again | 39 MB (111) | 11 MB (108) |

Later that day it was measured over time, with the same build, a song playing and another
window in front after the settings had been looked at:

| | Before | Now |
|---|---|---|
| Just after opening | 22 MB | 6 MB |
| Settings and playlists open | 20 to 32 MB | 20 to 32 MB |
| Right after turning to another window | 22 MB | under 1 MB |
| Staying in the background | 22 MB if windows were changed often | 7 MB |

Leftovers are now given back whenever enough has come together, and not only once every
three minutes. And each second only the player and the card are drawn again for the song's
clock, not the page.

Two things did it before that. Covers on pages are kept at 200 px instead of 360. And 12 seconds
after opening, and when the user turns to another window (at most every three minutes),
Kelpline tells Windows to take back what isn't in use (`kelp-windows/memory.rs`). What is
needed again comes back by itself. The reserved memory hardly changes, so this makes room
for other programs rather than needing less at the peak.

Spotify's player (Soloist) comes on top, about 50 MB of its own, and isn't Kelpline's to
change. Task Manager shows both under one name.

Spotify's small player runs in Windows' own browser (WebView2), and only once something is
put in it. Measured on 2026-12-26 with Spotify's real player loaded, signed out and not
playing, as private memory of all its processes:

| Setting of the browser | Memory |
|---|---|
| As it is, which Kelpline uses | 179 MB |
| Without the graphics card | 164 MB, but the processor draws |
| Graphics in the main process | 171 MB |

On the owner's PC on 2026-12-26, in what Task Manager counts, with other windows in front:

| Program | Memory |
|---|---|
| Kelpline 0.1.0 from GitHub, with Premium | 2.8 MB |
| Spotify's Premium player (Soloist), which Task Manager adds to Kelpline | 43 MB |
| Kelpline with the small player | 1.1 MB |
| The small player, all eight processes | 36 MB |


The part that makes music louder (`kelp-loud`) takes 0.7% of one core inside Windows'
sound service while the volume is past 100%, and adds 0.25 MB to the program. The owner
saw 72 MB in Task Manager with music playing.

Not measured: start time of the glass version, cold
start, real playback, large libraries, and Soloist's own memory and CPU.

## Live blur alone

From `examples/glass.rs` at 1280x800 with everything moving at full frame rate:
71 MB and 26% CPU with blur, 65 MB and 16% without. That was measured with
Windows' processor time, which miscounts work done in step with the screen, so
don't compare it with the table above.

## Frame rate

Measured with `tools/frame-measure.ps1`, which counts real frames and exact
processor cycles while a stand-in player "plays".

| Version | Frames in front | CPU in front | CPU behind |
|---|---|---|---|
| Before: whole page redrawn, 15 a second | 12.7 | 7% | 4% |
| Page reused, every refresh | 180 | not comparable | not comparable |
| Page reused, at most 120 a second | 90 | 14-22% | 1% |
| The same without the driver's helper thread | 90 | 12-22% | 1% |

CPU varies this much between runs of the same program, so compare versions in
alternating runs. In three such pairs the helper thread cost about 6 points, and
the wheel's glide cost nothing while not scrolling.

Scrolling was measured in an optimized build with debug assertions, because only
that may use the stand-ins. Debug builds manage about 84 frames a second.

Drawing on all 180 refreshes took 34-41% of the GPU, so constant motion skips
refreshes on screens faster than 120 Hz. The skip is always the same number, which
keeps it even: 60 on 60 Hz, 120 on 120 and 240 Hz, 72 on 144 Hz, 90 on 180 Hz.

## After the redesign

- The first version scrolled at 140 frames a second. The library, page, card and
  player are now views of their own, so scrolling draws only the page again. Texts
  are measured for tips only when the pointer rests on them. That made a frame
  5.6 ms before and 2.9 ms after.
- With the screen switched off Windows draws 60 times a second: 11% of one core and
  7% of the GPU while playing in front, 0.6% behind other windows, 0.2% paused. The
  table's figures for a playing window in front are from before the redesign and
  have to be taken again with the screen on.

## Spotify's players, and version 0.3.0

Task Manager adds the players that Kelpline starts to Kelpline's own number. The owner saw 55
to 60 MB: Kelpline had 3 of them and Spotify's player 43, the rest is what comes together
while pages are looked at. Players never give memory back by themselves, so Kelpline asks
Windows to take back what they don't use, at most every three minutes, or every minute while
the user is in another window. An idle player went from 40.8 MB to about 1 and stayed there.

On the owner's PC on 2026-12-26, with version 0.3.0, a Premium song playing and a game in
front, 18 readings over four and a half minutes gave 14 to 36 MB for both together, 25 on
average. It climbs between two times of handing back. Before, it was 55 to 60.

Kelpline itself on 2026-12-26, an optimised build with made-up services, private memory in use
and share of the whole processor (i7-7700), while a game was running:

| | Memory | Processor |
|---|---|---|
| Home, just opened, music plays | 22.5 MB | 3.7 % |
| Lyrics open | 22.7 MB | 2.4 % |
| Lyrics open, another window in front | 7.1 MB | 0.2 % |
| Lyrics closed again | 8.4 MB | 2.2 % |
| In the background | 6.2 MB | 0.2 % |

## Version 0.3.2

The owner saw 46 to 50 MB for both together with 0.3.1. Three things came together: Spotify's
player holds about 40 MB after its start and was left alone for 25 seconds and then for up to
three minutes; covers stayed in memory although the graphics card had copies; and the lyrics
page laid out every line of the song in every frame. Now:

- covers leave memory within four seconds after they are shown,
- only the lines in view are laid out, and the glow is only drawn around lit letters,
- the player is tidied 12 seconds after its start and then at most once a minute, or every 45
  seconds in the background, unless the PC itself is short of memory,
- what Kelpline needs at least is found out again when the user goes to another window.

The same steps before and after, in a window of 1900 x 1020 with made-up services, an optimised
build, private memory in use of Kelpline alone, read every 0.7 seconds:

| | 0.3.1 | 0.3.2 |
|---|---|---|
| Home, just opened | 16.0 MB on average, 23.5 at most | 10.4, 24.1 |
| Three playlists scrolled | 14.1, 14.5 | 11.5, 13.8 |
| Lyrics | 16.8, 17.3 | 13.7, 16.4 |
| Home again, scrolled | 15.4, 16.2 | 13.1, 15.8 |
| 14 seconds after going to another window | 15.4 | 6.9 |

Scrolling pages all the time is the worst case; left alone, a page is at 6 to 9 MB. Spotify's
real player has not been measured with 0.3.2 while it plays.
