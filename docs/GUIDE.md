# Guide

- [Play your own files](#play-your-own-files)
- [Log in with Spotify](#log-in-with-spotify)
- [Bring your playlists](#bring-your-playlists)
- [With Spotify's app](#with-spotifys-app)
- [Newer versions](#newer-versions)
- [Take everything along](#take-everything-along)
- [Lossless](#lossless)
- [Louder, and the equaliser](#louder-and-the-equaliser)
- [Make it look different](#make-it-look-different)
- [Build it yourself](#build-it-yourself)
- [Change something and share it](#change-something-and-share-it)
- [When something doesn't work](#when-something-doesnt-work)

## Play your own files

Choose **Use my Music folder** or **Choose a folder** in the welcome. Later, add or take
out folders under **Settings > Music and account > Music on this PC**. Kelpline looks through them
at every start, and **Look again** does so at once.

Songs are named by their tags, or by the file when there are none (`Artist - Title.mp3`).
A cover comes from the song's file or from a picture beside it named `cover.jpg`,
`folder.jpg` or `front.jpg`.

Songs that say how loud they are in their tags (ReplayGain) play as loud as each other. You can
switch that off under **Settings > Sound**. If a file `Song.lrc` lies beside `Song.mp3`, the
lyrics page shows its words, and otherwise those in the tags of the song.

## Log in with Spotify

1. Press **Log in with Spotify** in the welcome. Spotify's page opens inside Kelpline and
   closes again when you have signed in. This is needed once, and a Free account is enough.
2. Search for a song, an album or an artist at the top, and press it.

That is all. Liked songs, playlists, the queue, next, shuffle and repeat work. They are kept
on your PC, because Spotify only gives apps the ones in your account with a code. To bring a
single playlist along, copy its link in Spotify and paste it into the search, or copy a list
of songs and use the plus beside **Playlists**.

The music comes from the small player that Spotify makes for websites. It is under the
song at the side, unchanged and with its ads. If only 30 seconds of a song play, Spotify
doesn't know who you are. Kelpline then opens Spotify's page for signing in once more.

Some songs aren't found this way. **Spotify** beside the results searches on Spotify's
website in your browser; copy the song's link there and paste it into Kelpline's search.

## Bring your playlists

This shows the playlists and liked songs of your account in Kelpline. Spotify only allows it
to people with Premium, and wants a form for it.

1. Under **More ways**, press **Bring them here** beside **Spotify, with my playlists**.
   Spotify's page opens inside Kelpline.
2. Sign in. If you have used Kelpline on another PC or on your phone, it finds the entry that
   is there, and goes on with step 4.
3. The first time, Kelpline fills in Spotify's form. Read Spotify's terms, tick them if you
   agree, and press **Save**. Kelpline never does that for you.
4. Press **Agree** on the page after that.

A sign-in lasts half a year. After that Spotify wants to see you once more.

**In your own browser instead**, for example to sign in with Google: press the button for
your browser over Spotify's page. Name and description can be anything. Click into
**Redirect URIs**, press **Ctrl+V** and then **Add**; Kelpline has already copied what belongs
there, which is `http://127.0.0.1:8000/callback`. Tick **Web API**, accept Spotify's terms if
you agree with them, and save. Copy the **Client ID**, which isn't a password, and Kelpline
goes on by itself. It never needs the client secret, so leave that alone.

## With Spotify's app

Install [Spotify's app](https://www.spotify.com/download/windows/), sign in there, and press
**Use it** beside **Spotify, through its app**, under **More ways**. The app plays, and Kelpline
shows and controls it. A Free account is enough.

## Lossless

You only need this if you want lossless. It takes Premium, a player of its own from Spotify,
and a key, because Spotify gives lossless to nothing else. Open **Settings > Sound** and press
**Set it up** beside **Streaming quality**. Kelpline shows the steps and goes on by itself:

1. **Your entry with Spotify.** This is the form from above. If your playlists are here
   already, it is skipped.
2. **The player.** Kelpline gets Soloist, Spotify's own player for apps like this, from
   Spotify.
3. **The key.** On your app's page, open **Soloist API Key**, make one and copy it. Then press
   **Use the key I copied**. Keep the key to yourself; Spotify wants everyone to have their own.
4. **Choose Kelpline once.** Open Spotify on your phone or PC, play something, press the
   devices icon and choose **Kelpline**. From then on it plays by itself.

After that, **Quality now** in **Settings > Sound** is what the player itself reports for the
song. The small quality sign in the player leads there too. Where Spotify still leaves the
choice to the player, choose **Lossless** there. For most accounts Spotify now keeps the choice
itself, and only its phone app can change it for a device that isn't Spotify's own. Kelpline
notices that and shows the steps:

1. Play a Spotify song in Kelpline, and open Spotify on your phone with the same account.
2. Tap the device icon, and choose **Kelpline**.
3. Tap **Change quality settings**, and choose **Lossless**.

Spotify keeps that for Kelpline. A song that you heard before can stay as it was for a while,
because the player still has it. Wireless headphones make the sound smaller again on the way.
To go back to the small player, choose it under **Settings > Music and account > Who plays**.

## Louder, and the equaliser

**For your own files** Kelpline does it itself. Open the equaliser with **Ctrl+E**.

**For Spotify** Windows has to do it, because Spotify's terms don't let apps change its sound.
A free program called [Equalizer APO](https://sourceforge.net/projects/equalizerapo/) adds
that to Windows.

- If you installed Kelpline with its setup, press **Set it up** in the equaliser. Windows asks
  once. A small window opens for a moment, in which your headphones or speakers are ticked for
  you. If it stays open, tick them there and press OK.
- If you only have `Kelpline.exe`, press **Get Equalizer APO**, install it, tick your
  headphones or speakers when it asks, and restart the PC.

The volume then goes past 100%.

It changes the sound of everything on that output, so Kelpline takes its changes away
whenever its music stops. Very loud music damages hearing, so go up slowly.

## Make it look different

**Settings > Themes** has ready-made looks. Those under **Built differently** also change where
things are and what is drawn behind them. Everything in a look can be changed under **Colours
and style** and **Layout**, and each group has **Undo changes here**. Keep the result under
**Your looks**, or share it as text.

To find a setting, type into **Find a setting**, for example "vinyl" or "louder".

## Newer versions

Once a day Kelpline asks GitHub whether there is a newer version. If there is, the home page
says so, and **Update** does all of it: Kelpline downloads it, compares it with the fingerprint
that GitHub has, closes for a moment and opens again. **Not now** puts that version off. You can
also look under **Settings > About**, and switch the daily question off there.

## Take everything along

**Settings > Window and start > Save everything** writes your playlists and liked songs in
Kelpline, your looks, the equaliser and your habits into one file. **Bring back** reads it again,
here, on another PC or in Kelpline on your phone. Songs and playlists that are there already stay,
and the settings become those of the file. Your sign-in is never in it, and neither are your music
files.

## Build it yourself

1. Install [Rust](https://rustup.rs). It also offers the C++ tools from Microsoft, which
   are needed.
2. Install [Git](https://git-scm.com/download/win).
3. Open PowerShell and enter these, one at a time. `ADDRESS` is what the green **Code**
   button on the project's page gives you.

```powershell
git clone ADDRESS kelpline
cd kelpline
cargo build --release
```

The first build takes 5 to 15 minutes. The program is then at
`target\release\kelpline.exe`.

The setup is built with [Inno Setup 7](https://jrsoftware.org/isinfo.php) and
`.\setup\build.ps1`. It needs two files of Equalizer APO's, which
[a list](../setup/third-party/README.md) names.

To get later changes, run this in the same folder and build again:

```powershell
git pull
```

## Change something and share it

1. Press **Fork** on the project's page. That makes a copy that is yours.
2. Clone your copy as above, and make a branch for the change:

```powershell
git switch -c my-change
```

3. Change the code, and check it:

```powershell
cargo fmt
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

4. Save and send it:

```powershell
git add .
git commit -m "Say what changed"
git push -u origin my-change
```

5. Open your copy on GitHub and press **Compare & pull request**.

Never commit keys, tokens or your client ID. Kelpline keeps them in Windows' Credential
Manager, outside this folder.

## When something doesn't work

| What you see | What to do |
|---|---|
| `INVALID_CLIENT: Invalid redirect URI` in the browser | The address in your app must be exactly `http://127.0.0.1:8000/callback`. |
| Kelpline isn't in Spotify's list of devices | Wait half a minute. Both have to use the same account and network. |
| "Playing only this song" | Spotify didn't start the list. The reason is in `%LOCALAPPDATA%\Kelpline\problems.log`. |
| The quality stays "High" | See [Lossless](#lossless). |
| Volume stops at 100% | Equalizer APO isn't installed, or not switched on for this output. Its **Device Selector** shows which are. |
| Something else | Open an issue. Say what you pressed and add `problems.log`. It holds no names or keys. |
