# What the setup carries

Two files belong here that are not in Git, because they are someone else's:

| File | From | SHA-256 |
| --- | --- | --- |
| `EqualizerAPO-x64-1.4.2.exe` | https://sourceforge.net/projects/equalizerapo/files/1.4.2/ | `7403be7427bbe1936a40dded082829b6e217fc4f5990fee5cba501f0ae055afa` |
| `EqualizerAPO-src-1.4.2.zip` | the same page | not recorded yet |

Equalizer APO is under the GPL 2 (`GPL-2.0.txt`). Whoever passes the installer on also has
to offer its source code, so **a release always has both files**: the setup, and the
source beside it. `setup\build.ps1` puts them together and refuses to make a release
without the source.

A newer version needs its new name, length and hash in `crates/kelp-sound/src/setup.rs`,
`setup/kelpline.iss` and `setup/build.ps1`, and a look at whether the window for its
outputs still works (`crates/kelp-windows/src/selector.rs`).
