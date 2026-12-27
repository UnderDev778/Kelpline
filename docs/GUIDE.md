# Guide

- [Play your own files](#play-your-own-files)
- [Set up with Premium](#set-up-with-premium)
- [Set up without Premium](#set-up-without-premium)
- [Louder, and the equaliser](#louder-and-the-equaliser)
- [Build it yourself](#build-it-yourself)
- [Change something and share it](#change-something-and-share-it)
- [When something doesn't work](#when-something-doesnt-work)

## Play your own files

Choose **Use my Music folder** or **Choose a folder** in the welcome. Later, add or take
out folders under **Settings > Profile > Music on this PC**. Kelpline looks through them
at every start, and **Look again** does so at once.

Songs are named by their tags, or by the file when there are none (`Artist - Title.mp3`).
A cover comes from the song's file or from a picture beside it named `cover.jpg`,
`folder.jpg` or `front.jpg`.

## Set up with Premium

You do this once. In the welcome, press **Set it up** beside **Spotify, all built in**.
Kelpline shows the same steps and goes on by itself when you have copied something.

**1. Make your code on Spotify's page**

1. Press **Open Spotify's page** and sign in with your usual Spotify account.
2. Name and description can be anything.
3. Click into **Redirect URIs**, press **Ctrl+V** and then **Add**. Kelpline has already
   copied what belongs there, which is `http://127.0.0.1:8000/callback`.
4. Tick **Web API**, accept Spotify's terms if you agree with them, and save.
5. Copy the **Client ID**. It isn't a password. Your browser opens; press **Agree**.
   Kelpline never needs the client secret, so leave that alone.

**2. The player.** Kelpline gets Soloist, Spotify's own player for apps like this, from
Spotify.

**3. The key.** On your app's page, open **Soloist API Key**, make one and copy it. Then
press **Use the key I copied**. Keep the key to yourself; Spotify wants everyone to have
their own.

**4. Choose Kelpline once.** Open Spotify on your phone or PC, play something, press the
devices icon and choose **Kelpline**. From then on it plays by itself.

Friends can use your code instead of making one. Add up to five in the dashboard under
**User Management**, and send them the client ID. For playing without Spotify's app they
still need Premium and a key of their own.

## Set up without Premium

1. In the welcome, press **Sign in** beside **Spotify, with any account**. Spotify's page
   opens inside Kelpline and closes again when you have signed in. This is needed once.
2. Search for a song, an album or an artist at the top, and press it.

That is all. Liked songs, playlists, the queue, next, shuffle and repeat work as they do
with Premium. They are kept on your PC, because Spotify only gives apps the ones in your
account with a code. To bring a playlist of yours along, copy its link in Spotify and paste
it into the search, or copy a list of songs and use the plus beside **Playlists**.

The music comes from the small player that Spotify makes for websites. It is under the
song at the side, unchanged and with its ads. If only 30 seconds of a song play, Spotify
doesn't know who you are. Kelpline then opens Spotify's page for signing in once more.

Some songs aren't found this way. **Spotify** beside the results searches on Spotify's
website in your browser; copy the song's link there and paste it into Kelpline's search.

**With Spotify's app instead.** Install [Spotify's
app](https://www.spotify.com/download/windows/), sign in there, and press **Use it** beside
**Spotify, through its app**. The app plays, and Kelpline shows and controls it.

To see your playlists and search in Kelpline as well, a friend with Premium has to add
you to their app (**User Management** in the dashboard) and send you its client ID.
Songs you press then open in Spotify's app.

## Lyrics

Press Ctrl+J or the lyrics button in the player. The words come from
[LRCLIB](https://lrclib.net), where anyone can add them, so some songs have none, or only
without times. Press a line to jump there.

If the words come too early or too late, as with some wireless headphones, press minus or plus
beside **Timing** in the corner of the page.

## Play on your phone or television

With a connected account, press the devices button beside the volume. Open Spotify on the
other device first, so that it is in the list. Kelpline then steers it. Choose **This PC** to
bring the music back. The small player for Free accounts plays on this PC only.

## Louder, and the equaliser

Spotify's terms don't let apps change its sound. Windows can, with a free program
called [Equalizer APO](https://sourceforge.net/projects/equalizerapo/).

1. Install it, tick your headphones or speakers when it asks, and restart the PC.
2. Open the equaliser in Kelpline with **Ctrl+E**. The volume now goes past 100%.

It changes the sound of everything on that output, so Kelpline takes its changes away
whenever its music stops. Very loud music damages hearing, so go up slowly.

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
| Volume stops at 100% | Equalizer APO isn't installed, or not switched on for this output. Its **Device Selector** shows which are. |
| Something else | Open an issue. Say what you pressed and add `problems.log`. It holds no names or keys. |
