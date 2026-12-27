<p align="center"><img src="assets/logo.png" width="96" alt=""></p>
<h1 align="center">Kelpline</h1>
<p align="center"><b>The music player your game won't notice.</b><br>
An unofficial music player for Windows, written in Rust. It works with your Spotify account
and also plays your own files.</p>

![A playlist in Kelpline](design/shots/playlist.png)

- **Light.** One file of about 30 MB. Kelpline itself uses 3 to 10 MB of memory while music
  plays and you do something else, and 6 to 16 while you look around, because it is a real
  Windows program and not a web page in a browser. Spotify's own player comes on top, and
  Task Manager counts both together: mostly 15 to 35 MB with Premium, and up to 50 for a
  short while after the start. The one for Free accounts takes about 35 MB in the
  background, and up to 180 while you look at it.
- **Yours.** 25 themes that change the whole app, most of them in the colours of the
  song that is playing, and settings for everything in them.
- **Complete.** Your own music files, and Spotify with search, playlists, albums, artists,
  liked songs and the queue. Sorting, finding a song in a list, a mini player, a sleep
  timer, media keys and shortcuts.
- **Sing along.** The words of the song light up as they are sung. Press a line to jump
  there.
- **Finds you music.** Without a key, the home page suggests songs that go with what you
  heard and liked, and shows what is popular in your country.
- **On any device.** With a connected account, move the music to your phone, television or
  speaker and steer it from Kelpline.
- **Loud.** An equaliser with ready-made sounds, and volume up to 400% that doesn't
  distort. Both need [Equalizer APO](https://sourceforge.net/projects/equalizerapo/),
  which is free.

| | |
|---|---|
| ![The welcome](design/shots/welcome.png) | ![Equaliser](design/shots/equaliser.png) |
| ![Lyrics that light up](design/shots/lyrics.png) | ![Playing on another device](design/shots/devices.png) |

## Get it

1. Download `Kelpline.exe` from the **Releases** page on the right.
2. Open it, choose whether you want it in the Start menu, on the desktop or opened with
   Windows, and press **Set it all up for me**. It finds your music and gets Spotify ready.
   Or press **Next** and choose everything yourself. Windows can remove it like any other
   app.

Windows may say that it doesn't know the program, because it isn't signed. Press
**More info** and then **Run anyway**, or [build it yourself](docs/GUIDE.md#build-it-yourself).

It needs Windows 10 or 11, 64-bit.

## Where the music comes from

Kelpline asks when you first open it, and you can change it at any time.

| Source | What you need | Memory |
|---|---|---|
| **Files on your PC** (MP3, FLAC, M4A, OGG, WAV) | Nothing. Choose the folder. | Lowest |
| **Spotify, with any account** | A Free or a Premium account, and no key or code. Sign in once, inside Kelpline. Search, albums, artists, liked songs, playlists and the queue look and work as with Premium. Spotify's own small player plays whole songs, with its ads for Free accounts. | 35 to 180 MB more |
| **Spotify, all built in** | Premium, and about five minutes once. Kelpline shows each step and notices what you copy. | Low |
| **Spotify, through its app** | Spotify's app, with a Free or a Premium account. Kelpline shows the song and controls it. | Spotify's app runs as well |

"All built in" needs a code and a key that you make on Spotify's page, because Spotify
doesn't let apps like this share theirs. A friend can use your code instead of an own
one: up to five people, added on that page. **[The guide](docs/GUIDE.md) has every step.**

## For developers

`cargo run --release` builds and starts it. See [the guide](docs/GUIDE.md#build-it-yourself),
[how it is built](docs/ARCHITECTURE.md) and [what is checked](docs/PROGRESS.md).

## Good to know

Kelpline is not made, checked or supported by Spotify, and contains none of its code. It
talks to Spotify through the interfaces that Spotify offers, and its players come from
Spotify itself. Spotify is a trademark of Spotify AB. Read the [terms](docs/TERMS.md) and [what happens with your
data](docs/PRIVACY.md): nothing is collected.

The code is under the [MIT licence](LICENSE). The font is Sofia Sans, under the
[SIL Open Font License](assets/fonts/OFL.txt), and `vendor/` holds changed parts of
GPUI under Apache 2.0.
