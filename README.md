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
- **Yours.** 33 themes. Some only change the colours, and others build the whole app
  differently: a record that turns behind the cover, a tape, a neon sun, stars, waves. There
  is a setting for everything in them, and a search that finds it.
- **Complete.** Your own music files, and Spotify with search, playlists, albums, artists,
  liked songs and the queue. Sorting, finding a song in a list, a mini player, a sleep
  timer, media keys and shortcuts.
- **Sing along.** The words of the song light up as they are sung. Press a line to jump
  there. For your own files it also reads `.lrc` files and the words in their tags.
- **Finds you music.** Without a key, the home page suggests songs that go with what you
  heard and liked, and shows what is popular in your country.
- **On any device.** With a connected account, move the music to your phone, television or
  speaker and steer it from Kelpline.
- **Loud.** An equaliser with ready-made sounds, and volume up to 400% that doesn't
  distort. For your own files they work right away. For Spotify they need [Equalizer
  APO](https://sourceforge.net/projects/equalizerapo/), which is free, comes with Kelpline's
  setup and is ready after one press.
- **Updates itself.** Kelpline tells you when there is a newer version, and one press installs it.
- **Yours to take along.** Playlists, liked songs, looks and settings go into one file, for
  another PC or your phone.
- **Lossless.** With Premium, up to 24-bit, as an extra that you set up once. The player shows
  the quality that really plays.

| | |
|---|---|
| ![The welcome](design/shots/welcome.png) | ![Equaliser](design/shots/equaliser.png) |
| ![Lyrics that light up](design/shots/lyrics.png) | ![Playing on another device](design/shots/devices.png) |
| ![Turntable, with a record](design/shots/theme-turntable.png) | ![Outrun, with a neon sun](design/shots/theme-outrun.png) |
| ![Observatory, with stars](design/shots/theme-observatory.png) | ![Mixtape, with a tape](design/shots/theme-mixtape.png) |

Every song, name and cover in the pictures is made up.

## Get it

1. Download the file that ends in `-setup.exe` from the **Releases** page on the right and
   open it. It needs no administrator. `Kelpline.exe` beside it is the program alone, without
   Equalizer APO.
2. Choose whether you want it in the Start menu, on the desktop or opened with
   Windows, and press **Set it all up for me**. It finds your music and gets Spotify ready.
   Or press **Next** and choose everything yourself. Windows can remove it like any other
   app, and its settings go with it.

Windows may say that it doesn't know the program, because it isn't signed. Press
**More info** and then **Run anyway**, or [build it yourself](docs/GUIDE.md#build-it-yourself).

It needs Windows 10 or 11, 64-bit. There is also
[Kelpline for Android](https://github.com/UnderDev778/Kelpline-Android), and a look that you
copy on one can be pasted on the other.

## Where the music comes from

Kelpline asks when you first open it, and you can change it at any time. The last two
are under **More ways**.

| Source | What you need | Memory |
|---|---|---|
| **Files on your PC** (MP3, FLAC, M4A, OGG, WAV) | Nothing. Choose the folder. | Lowest |
| **Spotify** | A Free or a Premium account, and no key or code. Press **Log in with Spotify**, once. Search, albums, artists, liked songs, playlists and the queue look and work as with Premium. Spotify's own small player plays whole songs, with its ads for Free accounts. | 35 to 180 MB more |
| **Spotify, with my playlists** | Premium. You sign in and agree. The first time, you also read and tick Spotify's terms and press Save, and Kelpline does the rest. | 35 to 180 MB more |
| **Spotify, through its app** | Spotify's app, with a Free or a Premium account. Kelpline shows the song and controls it. | Spotify's app runs as well |

Lossless is an extra for Premium, under **Settings > Sound**. It is the only thing that needs a
key, because Spotify gives it to nothing else. **[The guide](docs/GUIDE.md) has every step.**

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
GPUI under Apache 2.0. The setup also brings the unchanged installer of Equalizer APO,
which is under the [GPL 2](setup/third-party/README.md).
