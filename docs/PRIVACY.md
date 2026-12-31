# What happens with your data

Kelpline has no server, no account of its own, no ads and no statistics. Its makers get
nothing from you.

**What it talks to.** Spotify, for signing in, your library, covers and playing. LRCLIB, when
you open the lyrics. The services under "Listening without a key", if you use that. Nothing
else is contacted unless you press a link that says so, which opens in your browser.

**Lyrics.** Only while the lyrics are open, the name, artist, album and length of the song
that plays go to [LRCLIB](https://lrclib.net), an open collection. It isn't told who you
are, but sees your internet address.

**What it reads from your Spotify account.** Your name and picture, playlists, liked
songs, and recent and favourite songs, to show them to you. It changes your library only
when you press something that does.

**What you copy.** Only while the setup of Spotify is on screen, Kelpline looks at what you
copy, to notice the client ID and the key. Nothing else that you copy is kept or sent.

**What it keeps on your PC.**

| What | Where |
|---|---|
| The client ID and the sign-in from Spotify | Windows' Credential Manager |
| Settings, the last song and position, blocked songs | `%LOCALAPPDATA%\Kelpline\settings.json` |
| Liked songs, playlists and history of people without a key | `%LOCALAPPDATA%\Kelpline\library.json` |
| The last suggestions for people without a key | `%LOCALAPPDATA%\Kelpline\picks.json` |
| Which music files you have, and what their tags say | `%LOCALAPPDATA%\Kelpline\files.json` |
| Reasons for failed starts, without names or keys | `%LOCALAPPDATA%\Kelpline\problems.log` |
| Spotify's player, and what it keeps for itself | `%LOCALAPPDATA%\Kelpline\player` and `%LOCALAPPDATA%\soloist` |

Covers are only kept in memory.

**Listening without a key.** If you press "Log in with Spotify", your liked songs,
playlists and what you heard are kept in a file on this PC and nowhere else. What you type
into the search goes to Apple's open song search (`itunes.apple.com`). The names of the
songs that are found go to ListenBrainz (`labs.api.listenbrainz.org`), which knows where
they are on Spotify. Covers come from Apple. Neither is told who you are, but as with every
website they see your internet address.

For the suggestions on the home page, the names of up to twelve songs that you heard or
liked go to ListenBrainz, which knows what other people play together with them. The country
that is set in Windows goes to Apple (`rss.applemarketingtools.com`), for what is popular
there. This happens at most every six hours, and the answer is kept in a file.

Spotify's own player and its page for signing in are shown inside Kelpline and work as in a
browser. You type your password on Spotify's page, and Kelpline doesn't see it. From the
player it takes which song plays, how far it is, and links that you press. Spotify
sets its cookies there and learns what you play, as its [privacy
policy](https://www.spotify.com/privacy) says. They are kept in
`%LOCALAPPDATA%\Kelpline\browser`, apart from your browser's. **Settings > Music and
account > Sign out** removes them. Without this player there are none.

**Newer versions.** Once a day, after the start, Kelpline asks GitHub (`api.github.com`) what its
newest version is. If you press **Update**, it is downloaded from there. GitHub sees your internet
address, and nothing else is sent. **Settings > About** switches the question off.

**The file with everything.** If you save one, your playlists, liked songs, looks, the equaliser
and your habits are written where you want them. Your sign-in is never in it.

**Bringing your playlists.** Spotify's page for making an entry opens inside Kelpline, as
described above. Kelpline looks there for an entry with its own name, and opens it. If there is
none, it fills in a name, a description and an address there, and reads the
client ID from the page's address afterwards. It reads nothing else on that page, and it never
ticks Spotify's terms or presses Save.

**The quality.** If you choose one, Kelpline notes it in the folder of Spotify's player, and
reads there whether Spotify keeps the choice itself.

**Ending it.** **Settings > Music and account > Disconnect Spotify** removes the sign-in from this
PC. Only the client ID of your app stays, which is no secret, so that connecting again is
one press. To take the permission back at Spotify, remove your app at
[spotify.com/account/apps](https://www.spotify.com/account/apps).

Removing Kelpline in Windows' settings also removes its settings, the sign-in and everything
else in `%LOCALAPPDATA%\Kelpline`. If liked songs or playlists are only on this PC, it asks
first whether to keep them. What Spotify's player keeps for itself in `%LOCALAPPDATA%\soloist`
stays, because other programs may use it. Delete that folder if none does. Equalizer APO is a
program of its own and has its own entry in that list.

**Questions.** Open an issue on the project's page. Don't put anything private in it.
