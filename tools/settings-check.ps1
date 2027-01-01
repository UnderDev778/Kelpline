# Uses the settings, the menu for songs, the shortcuts and the extra volume in a
# real window with stand-ins for Spotify and Soloist. Never touches the clipboard,
# a browser or the real Equalizer APO. Needs a debug build with screen-check.
param(
    [Parameter(Mandatory)] [string] $Exe,
    [Parameter(Mandatory)] [string] $StandIns,
    [Parameter(Mandatory)] [string] $WorkDir,
    [Parameter(Mandatory)] [string] $OutDir,
    # Which parts to run: 1 look, sound and menu; 2 restarting the player; 3 starting
    # up; 4 the key for lossless; 5 linking the player; 6 setting the
    # player up with one press, and renewing it; 7 the profile; 8 playing through
    # Spotify's own app, for which a stand-in is built from kelp-windows; 9 the Start menu;
    # 10 the welcome and music files; 11 Kelpline setting itself up; 17 bringing the
    # playlists of an account here; 18 the equaliser: its setup, and for one's own files; 19 the quality; 20 the keyboard;
    # 21 a newer version taking the place of this one; 22 everything in one file.
    [int[]] $Parts = @(1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22)
)
$ErrorActionPreference = 'Stop'
. "$PSScriptRoot\common.ps1"
# Where the button for the Start menu is.
$undo = 455, 830; $snapshot = 794, 830; $install = 444, 285; $withWindows = 585, 495
$run = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'
# The pages of the settings, in the list at their side.
$style = 230, 243; $layout = 230, 281; $sound = 230, 332; $playing = 230, 370; $account = 230, 408; $start = 230, 459
# Where the first page has the terms and the way without Premium.
$through = 892, 736; $terms = 894, 720
# Lossless is the only thing that wants a key: the button for it, and the one that takes the key.
$own = 890, 236; $key = 620, 430
# The first page without an account, and what "More ways" unfolds there.
$ways = 357, 547; $bring = 870, 630
# The button that updates Kelpline, on the home page, and the two for the file with everything.
$renew = 380, 330; $keep = 758, 698; $back = 884, 698
# Where things are in the welcome.
$next = 1090, 745; $dark = 182, 230; $light = 318, 205; $compact = 258, 318; $folder = 889, 405
$press = 220, 428; $logIn = 226, 505; $listen = 404, 505
$boost = "$WorkDir\apo"
$ours = "$boost\kelpline.txt"
function Test-Saved([scriptblock] $holds) { Wait-Until { try { & $holds (Read-Settings) } catch { $false } } 4000 }
# How many pixels differ between two pictures of the page.
function Compare-Lit([string] $one, [string] $two, [int] $bottom = 680, [int] $left = 290, [int] $right = 960) {
    $a = [Drawing.Bitmap]::FromFile("$OutDir\$one.png"); $b = [Drawing.Bitmap]::FromFile("$OutDir\$two.png")
    try {
        $n = 0
        for ($x = $left; $x -lt $right; $x += 3) { for ($y = 90; $y -lt $bottom; $y += 3) { if ([Math]::Abs($a.GetPixel($x, $y).G - $b.GetPixel($x, $y).G) -gt 40) { $n++ } } }
        $n
    } finally { $a.Dispose(); $b.Dispose() }
}
# A music file without a sound in it, this many seconds long.
function New-Silence([string] $path, [int] $seconds) {
    $bytes = 16000 * $seconds; $w = New-Object IO.BinaryWriter ([IO.File]::Create($path))
    $w.Write([Text.Encoding]::ASCII.GetBytes('RIFF')); $w.Write([int](36 + $bytes)); $w.Write([Text.Encoding]::ASCII.GetBytes('WAVEfmt ')); $w.Write([int]16); $w.Write([int16]1); $w.Write([int16]1); $w.Write([int]8000); $w.Write([int]16000); $w.Write([int16]2); $w.Write([int16]16)
    $w.Write([Text.Encoding]::ASCII.GetBytes('data')); $w.Write([int]$bytes); $w.Write((New-Object byte[] $bytes)); $w.Dispose()
}
# Whether the row at this height is lit up in the first picture and not in the second.
function Test-Marked([string] $one, [string] $two, [int] $x, [int] $y) {
    $a = [Drawing.Bitmap]::FromFile("$OutDir\$one.png"); $b = [Drawing.Bitmap]::FromFile("$OutDir\$two.png")
    try { ($a.GetPixel($x, $y).G - $b.GetPixel($x, $y).G) -gt 8 } finally { $a.Dispose(); $b.Dispose() }
}
# Opens the setup of lossless, in the settings under Sound.
function Open-Lossless {
    [KelpWindow]::Key($h, 0xBC, $true); Start-Sleep -Milliseconds 500
    Push-Click $sound[0] $sound[1] 900; Push-Click $own[0] $own[1] 900
}
# Opens the menu of the first song and presses the entry this far below its top.
function Push-Menu([int] $down) {
    [KelpWindow]::RightClick($h, 450, 315); Start-Sleep -Milliseconds 600
    Push-Click 560 (315 + $down) 500
}
# Folds something and returns where its edge was in each picture. A busy computer can miss
# a whole fold, so it is undone and tried again, up to three times.
function Get-Steps([int] $x, [int] $y, [int] $enough, [scriptblock] $fold) {
    foreach ($try in 1..3) {
        $steps = @(& $fold | Select-Object -Unique)
        if ($steps.Count -ge $enough -or $try -eq 3) { return $steps }
        Start-Sleep -Milliseconds 400; Push-Click $x $y 700
    }
}
# In the middle of what the small player's pages have to press.
$speakers = 1076, 755; $here = 1000, 552; $phone = 1000, 606; $earlier = 933, 96; $leave = 857, 628; $signIn = 362, 144; $artist = 1022, 390; $album = 1040, 410; $box = 340, 38; $song = 560, 330; $end = 1185, 712; $player = 560; $tuner = 962, 747; $card = 1077, 752
$boosted = @{ Size = '1280x1000'; Settings = @{ sound = @{ most = 200 } }; Environment = @{ KELPLINE_CHECK_BOOST = $boost } }

if ($Parts -contains 1) {
    try {
        New-Item -ItemType Directory -Force $boost | Out-Null
        [IO.File]::WriteAllText("$boost\config.txt", "Preamp: -2 dB`r`n")
        Remove-Item "$boost\kelpline*", "$boost\config.before*" -ErrorAction SilentlyContinue
        Start-Checked @boosted
        Test-That 'who is signed in is asked for' (Test-Asked 'GET /v1/me ')
        Test-That 'the home page asks for history and favourites' ((Test-Asked 'recently-played') -and (Test-Asked 'me/top/tracks') -and (Test-Asked 'me/top/artists'))

        # Look: one setting of it, then a whole theme.
        [KelpWindow]::Key($h, 0xBC, $true); Start-Sleep -Milliseconds 900; Save-Shot 'settings'
        Push-Click $style[0] $style[1] 700
        [KelpWindow]::Drag($h, 851, 764, 744, 764)
        Test-That 'Ctrl+comma opens settings, and dragging a slider changes it' (Test-Saved { param($s) $s.look.glow -eq 50 })
        [KelpWindow]::Key($h, 0x25)
        Test-That 'arrow keys move the slider' (Test-Saved { param($s) $s.look.glow -eq 45 })
        Start-Sleep -Milliseconds 300; Save-Shot 'changed'
        Push-Click $undo[0] $undo[1] 500
        Test-That 'one part can be put back' (Test-Saved { param($s) $s.look.glow -eq 100 })
        Push-Click $layout[0] $layout[1] 700
        Push-Click 758 421 500; Save-Shot 'record'
        Test-That 'the cover can stand on the card like a record' (Test-Saved { param($s) $s.look.stand -eq 'record' })
        Push-Click 230 205 700; Push-Wheel -60 800 500
        Push-Click 699 775 500; Save-Shot 'saved-look'
        Test-That 'a look can be saved' (Test-Saved { param($s) @($s.saved_looks).Count -eq 1 -and $s.saved_looks[0].name -eq 'My look 1' })
        Push-Click 230 205 300; Push-Wheel 60 800 500
        Push-Click $snapshot[0] $snapshot[1] 900; Save-Shot 'snapshot'
        Test-That 'a theme changes more than colours' (Test-Saved { param($s) $s.look.skin -eq 'snapshot' -and $s.look.stand -eq 'frame' -and $s.look.surface -eq 'bare' -and $s.look.player -eq 'floating' -and $s.look.backdrop -eq 'dots' })
        Stop-Checked

        # A setting is found by another word for it, and stands out on its page.
        Start-Checked @boosted
        [KelpWindow]::Key($h, 0xBC, $true); Start-Sleep -Milliseconds 600
        Push-Click $layout[0] $layout[1] 900; Save-Shot 'layout'
        Push-Click 250 158 200; [KelpWindow]::Type($h, 'vinyl'); Start-Sleep -Milliseconds 500; Save-Shot 'seek'
        Push-Click 600 203 900; Save-Shot 'found'
        Test-That 'the search leads to the setting and marks it' ((Compare-Lit 'layout' 'seek') -gt 2000 -and (Compare-Lit 'layout' 'found') -lt 300 -and (Test-Marked 'found' 'layout' 380 421))

        # Size, on its own because it moves everything.
        Push-Click $style[0] $style[1] 700; Push-Wheel -60 800 500
        [KelpWindow]::Drag($h, 718, 207, 784, 207)
        Test-That 'the size waits until the slider is let go' (Test-Saved { param($s) $s.look.size -eq 120 })
        Start-Sleep -Milliseconds 500; Save-Shot 'larger'
        Stop-Checked

        # The library and the card fold from the window itself.
        Start-Checked @boosted
        Push-Click 1039 955 500
        Test-That 'the now playing card hides' (Test-Saved { param($s) $s.look.card -eq 'hidden' })
        # Where the page's heading begins while the library folds up beside it.
        $steps = @(Get-Steps 49 38 4 { [KelpWindow]::Slides($h, 49, 38, 90, 106, 260, 22, 450, $true) })
        Test-That "the library folds step by step ($($steps -join ' '))" ($steps.Count -ge 4)
        Start-Sleep -Milliseconds 300; Save-Shot 'folded'
        Test-That 'the library shows only covers' (Test-Saved { param($s) $s.look.rail -eq 'covers' })
        Stop-Checked

        # Sound
        Start-Checked @boosted
        Test-That 'nothing is boosted at first' (-not (Test-Path $ours) -or (Read-Log $ours) -notmatch 'Preamp|VSTPlugin')
        Push-Click 1216 955 500
        Test-That 'the volume goes past 100%' ((Test-Told '"set_volume".*"volume":100') -and (Wait-Until { (Read-Log $ours) -match 'VSTPlugin: Library .*kelpline-loud-\w+\.dll. Gain 0\.146' }))
        [KelpWindow]::Wheel($h, 1200, 955, -1); Start-Sleep -Milliseconds 400
        Test-That 'the wheel changes the volume over its line' (Test-Saved { param($s) $s.sound.boost -eq 145 })
        [KelpWindow]::Key($h, 0x20)
        Test-That 'pausing takes the boost away from other programs' (Wait-Until { (Read-Log $ours) -notmatch 'Preamp|VSTPlugin' })
        [KelpWindow]::Key($h, 0x20)
        Test-That 'playing brings it back' (Wait-Until { (Read-Log $ours) -match 'VSTPlugin: .* Gain 0\.13' })
        [KelpWindow]::Key($h, 0x45, $true); Start-Sleep -Milliseconds 700
        Push-Click 798 425 500; Save-Shot 'equaliser'
        Test-That 'a ready-made sound is put in place, with room for its raised bass' (Wait-Until { (Read-Log $ours) -match '(?s)Preamp: -1\.1 dB.*GraphicEQ: 31 6; 62 5; 125 2; 250 -1' })
        [KelpWindow]::Drag($h, 1106, 612, 1106, 570)
        Test-That 'a band can be changed by hand' (Test-Saved { param($s) $s.sound.bands[7] -gt 0 })
        [KelpWindow]::Key($h, 0x1B); Start-Sleep -Milliseconds 400; Save-Shot 'equaliser-closed'
        [KelpWindow]::Key($h, 0xBC, $true); Start-Sleep -Milliseconds 500
        Push-Click $sound[0] $sound[1] 900; Save-Shot 'sound'
        $main = Read-Log "$boost\config.txt"
        Test-That "the user's own equaliser setup is kept" ($main -match 'Preamp: -2 dB' -and ([regex]::Matches($main, 'Include: kelpline')).Count -eq 1)

        # The menu for a song
        Push-Click 58 299 1200
        Push-Menu 23
        Test-That 'a song is added to the queue' (Test-Told '"add_to_queue".*spotify:track:made1"')
        Push-Menu 57
        Test-That 'a song is liked' (Test-Asked 'PUT /v1/me/library\?uris=spotify%3Atrack%3Amade1 ')
        Push-Menu 91; Save-Shot 'menu-playlists'; Push-Click 560 383 500
        Test-That 'a song is added to a playlist' (Test-Asked 'POST /v1/playlists/made1/items \{"uris":\["spotify:track:made1"\]\}')
        Push-Menu 272; Save-Shot 'menu-elsewhere'
        [KelpWindow]::Key($h, 0x1B); Start-Sleep -Milliseconds 300
        Push-Menu 385
        Test-That 'a song is blocked' (Test-Saved { param($s) $s.habits.blocked[0].uri -eq 'spotify:track:made1' })
        $before = (Read-Log "$data\commands.log").Length
        [KelpWindow]::RightClick($h, 450, 371); Start-Sleep -Milliseconds 400
        [KelpWindow]::Key($h, 0x1B); Start-Sleep -Milliseconds 400; Save-Shot 'menu-closed'

        # Typing isn't mistaken for shortcuts.
        [KelpWindow]::Key($h, 0x46, $true); Start-Sleep -Milliseconds 200
        foreach ($k in 0x41, 0x20, 0x42) { [KelpWindow]::Key($h, $k) }
        Test-That 'a space in the search box is only a space' ((Test-Asked '/search\?q=a\+b&') -and (Read-Log "$data\commands.log").Substring($before) -notmatch 'pause')

        # Sleep timer and mini player
        [KelpWindow]::Key($h, 0xBC, $true); Start-Sleep -Milliseconds 500
        Push-Click $playing[0] $playing[1] 700
        Push-Click 854 268 400
        [KelpWindow]::Key($h, 0x27, $true)
        Test-That 'the sleep timer stops the music after the song' (Test-Told '(?s)"skip_next".*"pause"')
        $windows = [KelpWindow]::Count($app.Id)
        [KelpWindow]::Key($h, 0x4D, $true, $true); Start-Sleep -Milliseconds 1200
        Test-That 'the mini player opens' ([KelpWindow]::Count($app.Id) -eq $windows + 1)
        [KelpWindow]::Key($h, 0x4D, $true, $true); Start-Sleep -Milliseconds 900
        Test-That 'and closes again' ([KelpWindow]::Count($app.Id) -eq $windows)
        [KelpWindow]::Key($h, 0x4D, $true, $true); Start-Sleep -Milliseconds 1200
        $app.Refresh(); '      private MB: {0:n0}' -f ($app.PrivateMemorySize64 / 1MB)
        [KelpWindow]::Close($h)
        Test-That 'closing the main window ends the program, mini player and all' (Test-Ended 5000)
        Test-That 'and leaves nothing boosted' ((Read-Log $ours) -notmatch 'Preamp|GraphicEQ|VSTPlugin')
    } finally { Stop-Checked }
}

if ($Parts -contains 2) {
    try {
        Start-Checked -Size '1280x1000' -OwnPlayer
        Test-That 'Soloist starts with the usual loudness' (Wait-Until { (Read-Log "$data\started.log") -match '--volume-normalization normal' })
        [KelpWindow]::Key($h, 0x28, $true)
        Test-That 'the volume is kept' (Test-Saved { param($s) $s.sound.volume -eq 35 })
        [KelpWindow]::Key($h, 0xBC, $true); Start-Sleep -Milliseconds 500
        Push-Click $sound[0] $sound[1] 700
        Push-Click 848 712 500
        Test-That 'another loudness restarts it' (Wait-Until { (Read-Log "$data\started.log") -match '(?s)normal.*--volume-normalization loud' })
        Test-That 'with the volume it had' (Wait-Until { (Read-Log "$data\started.log") -match 'normalization loud --initial-volume 35' })
        Test-That 'and the song goes on where it was' (Test-Asked 'PUT .*"context_uri":"spotify:playlist:made1","offset":\{"uri":"spotify:track:standin0"\},"position_ms":7\d{4}')
        Start-Sleep -Milliseconds 800; Save-Shot 'loud'
        $players = @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$($app.Id)" | Where-Object ExecutablePath -like "$StandIns*")
        Test-That 'only one player is running' ($players.Count -eq 1)
        [KelpWindow]::Close($h)
        Test-That 'closing still ends everything' ((Test-Ended 5000) -and (Wait-Until { -not (Get-Process -Id $players[0].ProcessId -ErrorAction SilentlyContinue) } 2000))
        Stop-Checked

        # Ended from the Task Manager, Kelpline can't tidy up after itself any more.
        Start-Checked -Size '1280x800' -OwnPlayer
        $player = { Get-CimInstance Win32_Process -Filter "ParentProcessId=$($app.Id)" | Where-Object ExecutablePath -like "$StandIns*" }
        Test-That 'the player is there again' (Wait-Until { @(& $player).Count -eq 1 })
        $left = @(& $player)[0].ProcessId
        Stop-Process -Id $app.Id -Force -Confirm:$false
        Test-That 'the player ends with Kelpline, however that ends' (Wait-Until { -not (Get-Process -Id $left -ErrorAction SilentlyContinue) } 3000)
    } finally { Stop-Checked }
}

if ($Parts -contains 3) {
    try {
        $last = @{ context = 'spotify:playlist:made2'; track = 'spotify:track:made7'; name = 'Where I Stopped'; position_ms = 61000 }
        $spot = @{ x = 90; y = 70; width = 1100; height = 700; maximised = $false }
        Start-Checked -Size '' -OwnPlayer -Settings @{ last = $last; window = $spot; habits = @{ on_close = 'minimise' } } -Environment @{ STAND_IN_IDLE = '1' }
        $at = [KelpWindow]::Where($h)
        Test-That "the window is where it was ($($at -join ', '))" ([Math]::Abs($at[0] - 90) -le 8 -and [Math]::Abs($at[2] - 1100) -le 16 -and [Math]::Abs($at[3] - 700) -le 16)
        Save-Shot 'go-on'
        [KelpWindow]::Key($h, 0x20)
        Test-That 'Space goes on with the last song' (Test-Asked 'PUT .*"context_uri":"spotify:playlist:made2","offset":\{"uri":"spotify:track:made7"\},"position_ms":61000')
        [KelpWindow]::Close($h); Start-Sleep -Milliseconds 800
        Test-That 'closing can keep the music on' (-not $app.HasExited)
        [KelpWindow]::Key($h, 0x51, $true)
        Test-That 'Ctrl+Q still quits' (Test-Ended 5000)
    } finally { Stop-Checked }
}

if ($Parts -contains 4) {
    try {
        # A made-up key in a file, so the real clipboard is left alone.
        $copied = "$WorkDir\copied.txt"
        New-Item -ItemType Directory -Force "$WorkDir\soloist\data" | Out-Null
        Remove-Item "$WorkDir\soloist\data\key.length" -ErrorAction SilentlyContinue
        [IO.File]::WriteAllText($copied, '0123456789abcdef0123456789abcdef')
        Start-Checked -Size '1280x800' -OwnPlayer -Environment @{ STAND_IN_NEEDS_KEY = '1'; KELPLINE_CHECK_PASTE = $copied }
        Save-Shot 'no-key'
        Open-Lossless; Push-Click $key[0] $key[1] 900; Save-Shot 'client-id'
        Test-That 'an app id is not taken for a key' (-not (Test-Path "$data\key.length"))
        [IO.File]::WriteAllText($copied, "made-up_key.0123456789`r`n")
        Push-Click $key[0] $key[1] 100
        Test-That 'the whole key reaches Soloist' (Wait-Until { (Read-Log "$data\key.length") -eq '22' })
        Test-That 'and the player starts by itself' (Test-Told '"get_queue"')
        Start-Sleep -Milliseconds 1200; Save-Shot 'key-taken'
        $kept = (Get-ChildItem "$WorkDir\Kelpline" -File | ForEach-Object { Read-Log $_.FullName }) -join ''
        $told = (Read-Log "$data\started.log") + (Read-Log "$data\commands.log")
        Test-That 'the key is in no settings and no command line' (($kept + $told) -notmatch 'made-up_key')
        [KelpWindow]::Close($h)
        [void](Test-Ended 5000)
    } finally { Stop-Checked }
}
if ($Parts -contains 5) {
    try {
        # An empty address makes the stand-in wait for a file, as Soloist waits for
        # the user to pick it in Spotify's app.
        New-Item -ItemType Directory -Force "$WorkDir\soloist\data" | Out-Null
        Remove-Item "$WorkDir\soloist\data\link", "$WorkDir\soloist\data\expired" -ErrorAction SilentlyContinue
        Start-Checked -Size '1280x800' -OwnPlayer -Environment @{ STAND_IN_LINKED = '' }
        Test-That 'an unlinked player is started' (Test-Told '"get_queue"')
        Start-Sleep -Milliseconds 600; Save-Shot 'one-step'
        Test-That 'nothing says it is linked yet' (-not (Read-Settings).linked)
        [IO.File]::WriteAllText("$data\link", '')
        Test-That 'being linked is noticed and kept' (Test-Saved { param($s) $s.linked })
        Start-Sleep -Milliseconds 900; Save-Shot 'linked'
        [KelpWindow]::Close($h); [void](Test-Ended 5000)
        Stop-Checked

        # From then on it signs in by itself, so it isn't asked for again at once.
        Remove-Item "$data\link" -ErrorAction SilentlyContinue
        Start-Checked -Size '1280x800' -OwnPlayer -Settings @{ linked = $true } -Environment @{ STAND_IN_LINKED = '' }
        Test-That 'a linked player is started' (Test-Told '"get_queue"')
        Start-Sleep -Milliseconds 600; Save-Shot 'signing-in'
        Start-Sleep -Seconds 21; Save-Shot 'asked-again'
        [KelpWindow]::Close($h); [void](Test-Ended 5000)
    } finally { Stop-Checked }
}
if ($Parts -contains 6) {
    try {
        # What Spotify would send, made of the stand-in.
        $made = "$WorkDir\made\soloist_release"
        New-Item -ItemType Directory -Force $made, "$WorkDir\soloist\data" | Out-Null
        Remove-Item "$WorkDir\player.zip", "$WorkDir\Kelpline\player", "$WorkDir\soloist\data\expired" -Recurse -Force -Confirm:$false -ErrorAction SilentlyContinue
        Copy-Item "$StandIns\stand_in_player.exe" "$made\soloist.exe"
        Compress-Archive -Path $made -DestinationPath "$WorkDir\player.zip"
        $copy = "$WorkDir\Kelpline\player\soloist.exe"
        $from = @{ KELPLINE_CHECK_PLAYER = '{site}/player.zip' }
        Start-Checked -Size '1280x800' -OwnPlayer -Settings @{ soloist = $null } -Environment $from
        Save-Shot 'no-player'
        Test-That 'the player is not fetched unasked' (-not (Test-Path $copy))
        Open-Lossless; Save-Shot 'guide'
        Test-That 'setting up lossless brings its player' (Wait-Until { Test-Path $copy } 10000)
        Test-That 'and starts it' (Test-Told '"get_queue"')
        Test-That 'its place is remembered' (Test-Saved { param($s) $s.soloist -eq $copy })
        Start-Sleep -Milliseconds 700; Save-Shot 'player-ready'
        [KelpWindow]::Close($h); [void](Test-Ended 5000)
        Stop-Checked

        # An expired one is replaced without a word from the user.
        [IO.File]::WriteAllText("$WorkDir\soloist\data\expired", '')
        Start-Checked -Size '1280x800' -OwnPlayer -Settings @{ soloist = $copy } -Environment $from
        Test-That 'an expired player is renewed by itself' ((Test-Asked 'GET /player\.zip') -and (Test-Told '"get_queue"'))
        Test-That 'once' ((Measure-Asked 'GET /player\.zip') -eq 1)
        [KelpWindow]::Close($h); [void](Test-Ended 5000)
        Stop-Checked

        # One that the user downloaded is taken in, and the download can go.
        Remove-Item "$WorkDir\Kelpline\player" -Recurse -Force -Confirm:$false
        Start-Checked -Size '1280x800' -OwnPlayer -Settings @{ soloist = "$made\soloist.exe" }
        Test-That 'a downloaded player is taken in' ((Test-Told '"get_queue"') -and (Test-Saved { param($s) $s.soloist -eq $copy }) -and (Test-Path $copy))
        [KelpWindow]::Close($h); [void](Test-Ended 5000)
        Stop-Checked

        # Versions before 5 could leave one behind, which then played on without a window.
        $running = { @(Get-Process soloist -ErrorAction SilentlyContinue | Where-Object { $_.Path -eq $copy }) }
        Start-Checked -Size '1280x800' -Settings @{ soloist = $copy } -LeftOver $copy
        Test-That 'a player that was left behind is used' ((Test-Told '"get_queue"') -and (& $running).Count -eq 1)
        [KelpWindow]::Close($h)
        Test-That 'and ends with Kelpline this time' ((Test-Ended 5000) -and (Wait-Until { (& $running).Count -eq 0 } 3000))
        & $running | Stop-Process -Force -Confirm:$false
        Stop-Checked

        # Without the player's file on Spotify's side, what played before goes on.
        Start-Checked -Size '1280x800' -OwnPlayer -Settings @{ soloist = $null; small_player = $true; signed_in = $true } -Environment @{ KELPLINE_CHECK_PLAYER = '{site}/nothing.zip'; KELPLINE_CHECK_SITE = '{site}'; KELPLINE_CHECK_ABOUT = '{site}/oembed' }
        Start-Sleep -Milliseconds 2500
        Open-Lossless; Start-Sleep -Milliseconds 1200; Save-Shot 'no-download'
        Test-That 'if the player can''t be downloaded, the old one stays' ((Test-Asked 'GET /nothing\.zip') -and (Read-Settings).small_player)
        [KelpWindow]::Close($h); [void](Test-Ended 5000)
        Stop-Checked

        # The small player is signed in as well, but that doesn't end the setup of lossless.
        Remove-Item "$WorkDir\Kelpline\player" -Recurse -Force -Confirm:$false
        $small = $from + @{ KELPLINE_CHECK_SITE = '{site}'; KELPLINE_CHECK_ABOUT = '{site}/oembed' }
        Start-Checked -Size '1280x800' -OwnPlayer -Settings @{ soloist = $null; small_player = $true; signed_in = $true } -Environment $small
        Start-Sleep -Milliseconds 2500
        Open-Lossless; Save-Shot 'from-small'
        Test-That 'lossless can be set up from the small player' ((Wait-Until { Test-Path $copy } 10000) -and (Test-Saved { param($s) $s.soloist -eq $copy -and -not $s.small_player }))
        [KelpWindow]::Close($h); [void](Test-Ended 5000)
    } finally { Stop-Checked }
}
if ($Parts -contains 7) {
    try {
        # The user's own menu and page.
        Start-Checked -Size '1280x800' -Settings @{ linked = $true }
        Start-Sleep -Milliseconds 700
        Push-Click 1050 38 700; Save-Shot 'profile-menu'
        Push-Click 1050 215 1200; Save-Shot 'profile'
        Test-That 'the menu leads to the profile' ((Compare-Lit 'profile-menu' 'profile') -gt 2000)
        [KelpWindow]::Key($h, 0x1B); Start-Sleep -Milliseconds 200
        [KelpWindow]::Close($h)
        Test-That 'closing still ends the program' (Test-Ended 5000)
    } finally { Stop-Checked }
}
if ($Parts -contains 8) {
    # A made-up app that shows three songs in Windows' media controls.
    $pressed = "$WorkDir\app.log"; $opened = "$WorkDir\opened.log"
    $follow = @{ KELPLINE_CHECK_APP = 'stand_in_app.exe'; KELPLINE_CHECK_OPENED = $opened }
    $other = $null
    try {
        New-Item -ItemType Directory -Force $WorkDir | Out-Null
        Remove-Item $pressed, $opened, "$WorkDir\requests.log" -ErrorAction SilentlyContinue
        $b = New-Object Drawing.Bitmap 300, 300; $g = [Drawing.Graphics]::FromImage($b)
        $g.Clear([Drawing.Color]::FromArgb(214, 60, 120)); $g.FillEllipse([Drawing.Brushes]::Gold, 90, 90, 120, 120); $g.Dispose()
        $b.Save("$WorkDir\app-cover.png"); $b.Dispose()

        # The first start: nobody is signed in, and there is no player.
        $alone = $follow.Clone(); $alone.KELPLINE_CHECK_API = 'http://127.0.0.1:9/v1/'
        Start-Checked -Size '1280x1000' -OwnPlayer -Settings @{ soloist = $null } -Environment $alone
        Start-Sleep -Milliseconds 2500; Save-Shot 'first-start'
        Open-Lossless; Save-Shot 'own-1'
        Push-Click $terms[0] $terms[1] 600; Save-Shot 'terms'
        Test-That 'the terms can be read before connecting' ((Compare-Lit 'own-1' 'terms' 880) -gt 25)
        [KelpWindow]::Key($h, 0x24, $false); Push-Wheel 60 600 500
        [KelpWindow]::Close($h); [void](Test-Ended 5000)
        Stop-Checked
        Start-Checked -Size '1280x1000' -OwnPlayer -Settings @{ soloist = $null } -Environment $alone
        Start-Sleep -Milliseconds 2500; Push-Click $ways[0] $ways[1] 700; Push-Click $through[0] $through[1] 700
        Test-That 'one press changes to Spotify''s app' ((Test-Saved { param($s) $s.through_app }) -and (Read-Log $opened) -match '^spotify:')
        [KelpWindow]::Close($h); [void](Test-Ended 5000)
        Stop-Checked

        # Spotify's app isn't open yet.
        Start-Checked -Size '1280x800' -OwnPlayer -Settings @{ through_app = $true } -Environment $alone
        Save-Shot 'app-closed'
        $other = Start-Process "$StandIns\stand_in_app.exe" -ArgumentList "`"$pressed`"", "`"$WorkDir\app-cover.png`"" -PassThru -WindowStyle Hidden
        Start-Sleep -Milliseconds 3500; Save-Shot 'app-playing'
        Test-That 'the song of the app is shown' ((Compare-Lit 'app-closed' 'app-playing' 340 1015 1255) -gt 500 -and (Get-Process -Id $other.Id -ErrorAction SilentlyContinue))
        [KelpWindow]::Key($h, 0x20)
        Test-That 'pausing reaches the app' (Wait-Until { (Read-Log $pressed) -match 'pause' })
        Start-Sleep -Milliseconds 500; [KelpWindow]::Key($h, 0x20)
        Test-That 'and playing' (Wait-Until { (Read-Log $pressed) -match '(?s)pause.*play' })
        [KelpWindow]::Key($h, 0x27, $true)
        Test-That 'the next song can be asked for' (Wait-Until { (Read-Log $pressed) -match 'next' })
        Start-Sleep -Milliseconds 1600; Save-Shot 'app-next'
        Push-Click 640 718 300
        Test-That 'a place in the song too' (Wait-Until { (Read-Log $pressed) -match 'seek (9|10)\d{4}' })
        [KelpWindow]::Close($h)
        Test-That 'closing Kelpline leaves the app alone' ((Test-Ended 5000) -and -not $other.HasExited)
        Stop-Checked

        # Signed in as a friend: songs open in the app, and its song is recognised.
        Start-Checked -Size '1280x800' -OwnPlayer -Settings @{ through_app = $true } -Environment $follow
        Test-That 'the song is looked up by its name' (Test-Asked 'GET /v1/search\?.*Bus.*Home')
        Push-Click 140 295 1200
        Push-Click 560 315 500
        Test-That 'a song opens in the app' (Wait-Until { (Read-Log $opened) -match 'spotify:track:made1' })
        Test-That 'and nothing is asked of the player for Premium' ((Measure-Asked 'me/player/play') -eq 0)
        Start-Sleep -Milliseconds 400; Save-Shot 'app-signed-in'
        [KelpWindow]::Key($h, 0xBC, $true); Start-Sleep -Milliseconds 500
        Push-Click $account[0] $account[1] 900; Save-Shot 'app-settings'
        [KelpWindow]::Close($h); [void](Test-Ended 5000)
    } finally {
        Stop-Checked
        if ($other -and -not $other.HasExited) { Stop-Process -Id $other.Id -Force -Confirm:$false }
    }
}
if ($Parts -contains 9) {
    $realMenu = $env:APPDATA
    $entry = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\KelplineCheck'
    $there = "$WorkDir\Programs\Kelpline\Kelpline.exe"
    $link = "$WorkDir\roaming\Microsoft\Windows\Start Menu\Programs\Kelpline.lnk"
    try {
        Remove-Item "$WorkDir\Programs", "$WorkDir\roaming" -Recurse -Force -Confirm:$false -ErrorAction SilentlyContinue
        $env:APPDATA = "$WorkDir\roaming"
        $realDesk = $env:USERPROFILE; $env:USERPROFILE = "$WorkDir\home"
        Start-Checked -Size '1280x1000'
        [KelpWindow]::Key($h, 0xBC, $true); Start-Sleep -Milliseconds 500
        Push-Click $start[0] $start[1] 900; Save-Shot 'start'
        Push-Click $install[0] $install[1] 300
        Test-That 'the program goes to the Start menu' ((Wait-Until { Test-Path $link } 20000) -and (Wait-Until { Test-Path $entry }))
        Test-That 'as the same file' ((Get-FileHash $there).Hash -eq (Get-FileHash $Exe).Hash)
        Start-Sleep -Milliseconds 700; Save-Shot 'installed'
        $target = (New-Object -ComObject WScript.Shell).CreateShortcut($link).TargetPath
        Test-That 'which the shortcut opens' ($target -eq $there)
        [KelpWindow]::Close($h); [void](Test-Ended 5000)
        # Someone's own playlists stay when nobody can be asked about them.
        $kept = "$WorkDir\Kelpline\library.json"; $before = if (Test-Path $kept) { [IO.File]::ReadAllText($kept) }
        [IO.File]::WriteAllText($kept, '{"liked":[{"uri":"spotify:track:made1"}],"lists":[],"heard":[]}')
        $env:LOCALAPPDATA = $WorkDir
        $gone = Start-Process $there -ArgumentList '--uninstall', '--quiet' -PassThru -Wait
        Test-That 'Windows can remove it again' ($gone.ExitCode -eq 0 -and -not (Test-Path $there) -and -not (Test-Path $link) -and -not (Test-Path $entry))
        Test-That 'with its settings, so that it begins anew the next time' (-not (Test-Path "$WorkDir\Kelpline\settings.json"))
        Test-That 'and only liked songs and playlists are left' ((@(Get-ChildItem "$WorkDir\Kelpline" -Force).Name -join ' ') -eq 'library.json')
        Remove-Item $kept -Confirm:$false; if ($before) { [IO.File]::WriteAllText($kept, $before) }
    } finally {
        Stop-Checked; $env:APPDATA = $realMenu; $env:USERPROFILE = $realDesk
        Remove-Item $entry -Recurse -Force -Confirm:$false -ErrorAction SilentlyContinue
    }
}
if ($Parts -contains 10) {
    # The first start of someone with a few music files and nothing else. No sound is made.
    $realHome = $env:USERPROFILE; $realMenu = $env:APPDATA
    $entry = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\KelplineCheck'
    try {
        $music = "$WorkDir\home\Music"
        Remove-Item "$WorkDir\roaming", "$WorkDir\Programs", "$WorkDir\home", "$WorkDir\Kelpline\files.json" -Recurse -Force -Confirm:$false -ErrorAction SilentlyContinue
        New-Item -ItemType Directory -Force "$music\Tides", "$music\Loose" | Out-Null
        $n = 0
        foreach ($name in 'Tides\Low Balcony - Paper Lanterns', 'Tides\Low Balcony - Second Bus Home', 'Tides\Low Balcony - Static Garden', 'Loose\June Okafor - Orange Hours', 'Loose\Glass Tram - Long Distance') {
            $n++; New-Silence "$music\$name.wav" (60 + 10 * $n)
        }
        $b = New-Object Drawing.Bitmap 300, 300; $g = [Drawing.Graphics]::FromImage($b)
        $g.Clear([Drawing.Color]::White); $g.FillRectangle((New-Object Drawing.SolidBrush ([Drawing.Color]::FromArgb(215, 40, 50))), 0, 90, 300, 120); $g.Dispose()
        $b.Save("$music\Tides\cover.png"); $b.Dispose()
        $env:USERPROFILE = "$WorkDir\home"; $env:APPDATA = "$WorkDir\roaming"
        Start-Checked -Size '1280x800' -OwnPlayer -Settings @{ soloist = $null; welcomed = $false } -Environment @{ KELPLINE_CHECK_API = 'http://127.0.0.1:9/v1/'; KELPLINE_CHECK_SILENT = '1' }
        Start-Sleep -Milliseconds 600; Save-Shot 'hello'
        Push-Click $withWindows[0] $withWindows[1] 400; Save-Shot 'hello-ticked'
        Push-Click $next[0] $next[1] 900; Save-Shot 'pick-dark'
        Push-Click $light[0] $light[1] 900; Save-Shot 'pick-light'
        Test-That 'light is one press away' (Test-Saved { param($s) $s.look.mode -eq 'light' })
        Push-Click $dark[0] $dark[1] 900
        Push-Click $next[0] $next[1] 900; Save-Shot 'layout'
        Push-Click $compact[0] $compact[1] 500
        Test-That 'the rows of songs can be chosen' (Test-Saved { param($s) $s.look.rows -eq 'compact' })
        Push-Click $next[0] $next[1] 900; Save-Shot 'sources'
        Push-Click $folder[0] $folder[1] 1600; Save-Shot 'files'
        Test-That 'the music folder is taken in' (Test-Saved { param($s) $s.welcomed -and $s.music.Count -eq 1 })
        Test-That 'Kelpline is in the Start menu, on the desktop and opens with Windows' ((Wait-Until { Test-Path "$WorkDir\roaming\Microsoft\Windows\Start Menu\Programs\Kelpline.lnk" }) -and (Wait-Until { Test-Path "$WorkDir\home\Desktop\Kelpline.lnk" }) -and (Get-ItemProperty $run).KelplineCheck -like '*Kelpline.exe" --with-windows')
        Push-Click 560 370 1500; Save-Shot 'file-plays'
        Test-That 'a file plays, and is there again next time' (Test-Saved { param($s) $s.last.track -like 'file:song:*' })
        [KelpWindow]::Key($h, 0x27, $true); Start-Sleep -Milliseconds 700
        [KelpWindow]::Key($h, 0x55, $true); Start-Sleep -Milliseconds 700; Save-Shot 'file-queue'
        [KelpWindow]::Close($h)
        Test-That 'closing ends everything' (Test-Ended 5000)
        $kept = Read-Settings; Stop-Checked

        # The next time, the welcome stays away and the song is picked up.
        $env:USERPROFILE = "$WorkDir\home"; $env:APPDATA = "$WorkDir\roaming"
        Start-Checked -Size '1280x800' -OwnPlayer -Settings @{ soloist = $null; welcomed = $true; music = @($music); last = $kept.last } -Environment @{ KELPLINE_CHECK_API = 'http://127.0.0.1:9/v1/'; KELPLINE_CHECK_SILENT = '1' }
        Start-Sleep -Milliseconds 1200; [KelpWindow]::Key($h, 0x20); Start-Sleep -Milliseconds 900; Save-Shot 'next-time'
        Test-That 'the welcome shows only once' ((Compare-Lit 'hello' 'next-time') -gt 1000)
        [KelpWindow]::Close($h); [void](Test-Ended 5000)
    } finally {
        Stop-Checked; $env:USERPROFILE = $realHome; $env:APPDATA = $realMenu
        Remove-Item $entry -Recurse -Force -Confirm:$false -ErrorAction SilentlyContinue; Remove-ItemProperty $run KelplineCheck -ErrorAction SilentlyContinue
    }
}
if ($Parts -contains 11) {
    # One press on the first page does all of it, in folders of its own.
    $realHome = $env:USERPROFILE; $realMenu = $env:APPDATA
    $entry = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\KelplineCheck'
    $opened = "$WorkDir\opened.log"; $link = "$WorkDir\roaming\Microsoft\Windows\Start Menu\Programs\Kelpline.lnk"
    $quiet = @{ KELPLINE_CHECK_API = 'http://127.0.0.1:9/v1/'; KELPLINE_CHECK_SILENT = '1'; KELPLINE_CHECK_OPENED = $opened; KELPLINE_CHECK_APP = 'nobody.exe'; KELPLINE_CHECK_SITE = '{site}' }
    try {
        Remove-Item "$WorkDir\home", "$WorkDir\roaming", "$WorkDir\Programs", $opened, "$WorkDir\Kelpline\files.json" -Recurse -Force -Confirm:$false -ErrorAction SilentlyContinue
        foreach ($name in 'Music\Low Balcony - Paper Lanterns', 'Downloads\June Okafor - Orange Hours') {
            New-Item -ItemType Directory -Force (Split-Path "$WorkDir\home\$name") | Out-Null
            $bytes = 16000 * 70; $w = New-Object IO.BinaryWriter ([IO.File]::Create("$WorkDir\home\$name.wav"))
            $w.Write([Text.Encoding]::ASCII.GetBytes('RIFF')); $w.Write([int](36 + $bytes)); $w.Write([Text.Encoding]::ASCII.GetBytes('WAVEfmt ')); $w.Write([int]16); $w.Write([int16]1); $w.Write([int16]1); $w.Write([int]8000); $w.Write([int]16000); $w.Write([int16]2); $w.Write([int16]16)
            $w.Write([Text.Encoding]::ASCII.GetBytes('data')); $w.Write([int]$bytes); $w.Write((New-Object byte[] $bytes)); $w.Dispose()
        }
        # Copying the program takes a while on a busy PC. The shortcuts come after it.
        function Wait-SetUp { [void](Wait-Until { (Test-Path $link) -and (Test-Path "$WorkDir\home\Desktop\Kelpline.lnk") } 30000); Start-Sleep -Milliseconds 1300 }
        function Clear-SetUp { Remove-Item $link, "$WorkDir\home\Desktop\Kelpline.lnk" -Confirm:$false -ErrorAction SilentlyContinue }
        foreach ($has in 'yes', 'no') {
            Clear-SetUp
            $env:USERPROFILE = "$WorkDir\home"; $env:APPDATA = "$WorkDir\roaming"
            Start-Checked -Size '1280x800' -OwnPlayer -Settings @{ soloist = $null; welcomed = $false } -Environment ($quiet + @{ KELPLINE_CHECK_INSTALLED = $has })
            Start-Sleep -Milliseconds 500; Save-Shot "auto-first-$has"
            Push-Click $press[0] $press[1] 1500; Save-Shot "auto-half-$has"
            Wait-SetUp; Save-Shot "auto-done-$has"
            Test-That "it finds the music by itself (Spotify's app: $has)" (Test-Saved { param($s) $s.music.Count -eq 2 -and $s.small_player -and -not $s.through_app })
            Test-That 'and is in the Start menu and on the desktop' ((Wait-Until { Test-Path $link }) -and (Test-Path "$WorkDir\home\Desktop\Kelpline.lnk"))
            if ($has -eq 'no') {
                # Closing before the last button. The folders are set up by now, but the
                # welcome wasn't seen to its end.
                [KelpWindow]::Close($h); [void](Test-Ended 5000)
                Test-That 'closing early leaves the welcome unfinished' (Test-Saved { param($s) -not $s.welcomed -and $s.music.Count -eq 2 -and $s.small_player })
                $half = @{}; (Read-Settings).PSObject.Properties | ForEach-Object { $half[$_.Name] = $_.Value }
                Stop-Checked; $env:USERPROFILE = "$WorkDir\home"; $env:APPDATA = "$WorkDir\roaming"
                Start-Checked -Size '1280x800' -OwnPlayer -Settings $half -Environment ($quiet + @{ KELPLINE_CHECK_INSTALLED = $has })
                Start-Sleep -Milliseconds 500; Save-Shot 'auto-again'
                Test-That 'so it comes back the next time' ((Compare-Lit 'auto-first-no' 'auto-again') -lt 40)
                Clear-SetUp; Push-Click $press[0] $press[1] 300; Wait-SetUp
            }
            if ($has -eq 'yes') { Push-Click $logIn[0] $logIn[1] 1500 } else { Push-Click $listen[0] $listen[1] 1500 }
            Save-Shot "auto-end-$has"
            Test-That 'and Spotify is asked for only if that was pressed' (($has -eq 'yes') -eq (Wait-Until { (Read-Log "$WorkDir\requests.log") -match 'GET /login' } $(if ($has -eq 'yes') { 8000 } else { 300 })))
            Test-That 'then it is ready to play' (Test-Saved { param($s) $s.welcomed })
            [KelpWindow]::Close($h); Test-That 'closing ends everything' (Test-Ended 5000)
            Stop-Checked
        }
        Test-That "Spotify's app is left alone" ((Read-Log $opened).Trim() -eq '')
    } finally {
        Stop-Checked; $env:USERPROFILE = $realHome; $env:APPDATA = $realMenu
        Remove-Item $entry -Recurse -Force -Confirm:$false -ErrorAction SilentlyContinue
    }
}
if ($Parts -contains 12) {
    # A Free account: a search, a library and a player that need no key, all with
    # made-up services. The stand-in signs in by itself after a moment.
    $free = @{ KELPLINE_CHECK_API = 'http://127.0.0.1:9/v1/'; KELPLINE_CHECK_OPEN = '{site}'; KELPLINE_CHECK_SITE = '{site}'; KELPLINE_CHECK_ABOUT = '{site}/oembed'; WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS = '--autoplay-policy=no-user-gesture-required' }
    $mine = @{ soloist = $null; small_player = $true; sound = @{ volume = 70 } }
    # Whether the stand-in's own colour is at a place, which is in the card at first.
    function Get-Shade([string] $shot, [int] $x = 1130, [int] $y = $player) {
        $b = [Drawing.Bitmap]::FromFile("$OutDir\$shot.png"); try { $c = $b.GetPixel($x, $y); [Math]::Abs($c.R - 0x1f) + [Math]::Abs($c.G - 0xa3) + [Math]::Abs($c.B - 0x4a) -lt 40 } finally { $b.Dispose() }
    }
    function Get-Views { @(Get-CimInstance Win32_Process -Filter "Name='msedgewebview2.exe'" | Where-Object { $_.CommandLine -like "*$WorkDir*" }) }
    function Get-Mixer { $browser = Get-Views | Where-Object { $_.CommandLine -notmatch '--type=' } | Select-Object -First 1; [int](& "$StandIns\volume_of.exe" $browser.ProcessId) }
    function Read-Library { Read-Log "$WorkDir\Kelpline\library.json" | ConvertFrom-Json }
    try {
        Remove-Item "$WorkDir\Kelpline\browser", "$WorkDir\Kelpline\library.json" -Recurse -Force -Confirm:$false -ErrorAction SilentlyContinue
        Start-Checked -Size '1280x800' -OwnPlayer -Settings $mine -Environment $free
        Start-Sleep -Milliseconds 900; Save-Shot 'free-home'
        Test-That 'nothing of a browser runs before it is needed' ((Get-Views).Count -eq 0)
        Push-Click $signIn[0] $signIn[1] 300
        Test-That "Spotify's page for signing in opens" (Wait-Until { (Read-Log "$WorkDir\requests.log") -match 'GET /login' } 15000)
        Start-Sleep -Milliseconds 1200; Save-Shot 'free-sign-in'
        Test-That 'and closes by itself when that is done' (Test-Saved { param($s) $s.signed_in })
        Start-Sleep -Milliseconds 900; Save-Shot 'free-signed-in'

        Push-Click $box[0] $box[1] 300
        [KelpWindow]::Type($h, 'balcony')
        Test-That 'the search asks no account' (Test-Asked 'GET /apple/search\?term=balcony')
        Test-That 'and where the songs are on Spotify' (Test-Asked 'POST /brainz/spotify-id-from-metadata/json \[\{"artist_name"')
        Start-Sleep -Milliseconds 1500; Save-Shot 'free-search'
        Push-Click $song[0] $song[1] 300
        Test-That 'a press on a song puts it in the player' (Test-Asked 'pressed/load-spotify-track-madeOpenSong0')
        Test-That 'and starts it, as a whole song' (Test-Asked 'pressed/starts-whole')
        Start-Sleep -Milliseconds 2500; Save-Shot 'free-plays'
        Test-That 'the volume is as it last was' ((Get-Mixer) -eq 70)
        [KelpWindow]::Key($h, 0x26, $true)
        Test-That 'and can be changed' (Wait-Until { (Get-Mixer) -gt 70 })
        Test-That 'what was heard is noted' (Wait-Until { (Read-Library).heard.Count -eq 1 })
        [KelpWindow]::Key($h, 0x20)
        Test-That 'it can be paused' (Test-Asked 'pressed/pause')
        Start-Sleep -Milliseconds 400; [KelpWindow]::Key($h, 0x20)
        Test-That 'and goes on' (Test-Asked 'pressed/resume')
        Push-Click $end[0] $end[1] 300
        Test-That 'a song that ends is followed by the next' (Test-Asked '(?s)pressed/seek-19\d.*pressed/load-spotify-track-madeOpenSong1')
        Test-That 'after an advertisement, which is not taken for a preview' (Test-Asked '(?s)starts-ad.*starts-whole')
        Start-Sleep -Milliseconds 700; [KelpWindow]::Key($h, 0x27, $true)
        Test-That 'the next one is a key away' (Test-Asked 'pressed/load-spotify-track-madeShySong2')
        Test-That 'it starts by itself as well' (Test-Asked '(?s)load-spotify-track-madeShySong2.*starts-whole')
        Start-Sleep -Milliseconds 700; Save-Shot 'free-next'

        Push-Click $tuner[0] $tuner[1] 700; Save-Shot 'free-covered'
        [KelpWindow]::Key($h, 0x1B); Start-Sleep -Milliseconds 600; Save-Shot 'free-back'
        Push-Click $card[0] $card[1] 900; Save-Shot 'free-flat'
        Push-Click $card[0] $card[1] 900; Save-Shot 'free-tall'
        Test-That 'the player steps aside for the equaliser' ((Get-Shade 'free-plays') -and -not (Get-Shade 'free-covered') -and (Get-Shade 'free-back'))
        Test-That 'and moves with the card' ((Get-Shade 'free-flat' 1095 620) -and (Get-Shade 'free-tall'))
        $sum = (Get-Views | ForEach-Object { (Get-Process -Id $_.ProcessId -ErrorAction SilentlyContinue).PrivateMemorySize64 } | Measure-Object -Sum).Sum / 1MB
        "INFO  the small player uses $([Math]::Round($sum)) MB in $((Get-Views).Count) processes"
        [KelpWindow]::Close($h)
        Test-That 'closing ends everything' (Test-Ended 5000)
        Test-That 'the browser too' (Wait-Until { (Get-Views).Count -eq 0 } 8000)
        Stop-Checked

        # Windows keeps the volume for other programs with web views as well.
        $mine.sound = @{}
        Start-Checked -Size '1280x800' -OwnPlayer -Settings $mine -Environment $free
        Start-Sleep -Milliseconds 2500; Save-Shot 'free-next-time'
        Push-Click $box[0] $box[1] 300; [KelpWindow]::Type($h, 'balcony'); Start-Sleep -Milliseconds 2200
        Push-Click $song[0] $song[1] 300
        Test-That 'someone who presses a song first is asked to sign in, and then it plays' (Wait-Until { (Read-Log "$WorkDir\requests.log") -match '(?s)GET /login.*pressed/starts-whole' } 20000)
        Start-Sleep -Milliseconds 1500
        Test-That 'the volume of web views is as it was before' ((Get-Mixer) -eq 100)
        Test-That 'what was heard stays between starts' ((Read-Library).heard.Count -ge 2)
        [KelpWindow]::Key($h, 0x4C, $true)
        Test-That 'a song can be liked' (Wait-Until { (Read-Library).liked.Count -eq 1 })
        Push-Click $artist[0] $artist[1] 2200; Save-Shot 'free-artist'
        Test-That 'the artist has a page' (Test-Asked 'GET /apple/lookup\?id=100&entity=album')
        Push-Click $album[0] $album[1] 1800; Save-Shot 'free-album'
        Test-That 'and so has the album' (Test-Asked 'GET /apple/lookup\?id=200&entity=song')
        Push-Click 90 140 900; Save-Shot 'free-liked'
        Push-Click 90 182 900; Save-Shot 'free-queue'
        Push-Click 560 319 300
        Test-That 'a press on a song that waits plays it' (Test-Asked 'pressed/load-spotify-track-madeOpenSong3')
        Start-Sleep -Milliseconds 1200; Save-Shot 'free-jumped'
        [KelpWindow]::Close($h); [void](Test-Ended 5000); [void](Wait-Until { (Get-Views).Count -eq 0 } 8000)
        Stop-Checked

        # Kelpline thinks that someone is signed in, but Spotify doesn't know them.
        Remove-Item "$WorkDir\Kelpline\browser" -Recurse -Force -Confirm:$false -ErrorAction SilentlyContinue
        $mine.signed_in = $true
        Start-Checked -Size '1280x800' -OwnPlayer -Settings $mine -Environment $free
        Start-Sleep -Milliseconds 900; Push-Click $box[0] $box[1] 300; [KelpWindow]::Type($h, 'balcony'); Start-Sleep -Milliseconds 2200
        Push-Click $song[0] ($song[1] + 228) 300
        Test-That 'a preview leads to signing in, and then the whole song plays' (Wait-Until { (Read-Log "$WorkDir\requests.log") -match '(?s)starts-preview.*GET /login.*load-spotify-track-madeShySong2.*starts-whole' } 25000)
        Start-Sleep -Milliseconds 1500; Save-Shot 'free-after-preview'
        [KelpWindow]::Close($h); [void](Test-Ended 5000)
    } finally { Stop-Checked }
}
if ($Parts -contains 13) {
    # Someone disconnects the account while the linked player goes on playing.
    $open = @{ KELPLINE_CHECK_OPEN = '{site}'; KELPLINE_CHECK_ABOUT = '{site}/oembed'; KELPLINE_CHECK_PASTE = "$WorkDir\nothing.txt" }
    try {
        Remove-Item "$WorkDir\Kelpline\library.json" -Force -Confirm:$false -ErrorAction SilentlyContinue
        Start-Checked -Size '1280x800' -Settings @{ linked = $true } -Environment $open
        Start-Sleep -Milliseconds 800
        [KelpWindow]::Key($h, 0xBC, $true); Start-Sleep -Milliseconds 600; Push-Click $account[0] $account[1] 900; Save-Shot 'account-before'
        Push-Click $leave[0] $leave[1] 1500; Save-Shot 'account-gone'
        Push-Click $box[0] $box[1] 300; [KelpWindow]::Type($h, 'balcony')
        Test-That 'after disconnecting, the search still works' (Test-Asked 'GET /apple/search\?term=balcony')
        Start-Sleep -Milliseconds 1500; Save-Shot 'account-search'
        Push-Click $song[0] $song[1] 600
        Test-That 'and songs still play' (Test-Told '"command":"play".*madeOpenSong0|madeOpenSong0.*"command":"play"')
        Test-That 'followed by the next ones' (Test-Told 'add_to_queue.*madeOpenSong1|madeOpenSong1.*add_to_queue')
        [KelpWindow]::Key($h, 0x24, $false); Push-Click 140 106 900; Save-Shot 'account-home'
        [KelpWindow]::Close($h); [void](Test-Ended 5000)
    } finally { Stop-Checked }
}
if ($Parts -contains 14) {
    # The music moves to a phone, is steered there, and comes back.
    try {
        Start-Checked -Size '1280x800' -Settings @{ linked = $true }
        Start-Sleep -Milliseconds 900; Save-Shot 'speakers-before'
        Push-Click $speakers[0] $speakers[1] 1300; Save-Shot 'speakers-open'
        Test-That 'Spotify is asked for the devices' (Test-Asked 'GET /v1/me/player/devices')
        Push-Click $phone[0] $phone[1] 300
        Test-That 'the music moves to the phone and goes on' (Test-Asked 'PUT /v1/me/player \{"device_ids":\["elsewhere"\],"play":true\}')
        Test-That 'what plays there is followed' (Test-Asked '(?m)GET /v1/me/player $')
        Start-Sleep -Milliseconds 2200; Save-Shot 'speakers-phone'
        [KelpWindow]::Key($h, 0x20)
        Test-That 'pausing reaches the phone' (Test-Asked 'PUT /v1/me/player/pause\?device_id=elsewhere')
        Start-Sleep -Milliseconds 2600; [KelpWindow]::Key($h, 0x27, $true)
        Test-That 'and so does the next song' (Test-Asked 'POST /v1/me/player/next\?device_id=elsewhere')
        Test-That 'the player on this PC hears none of it' ((Read-Log "$data\commands.log") -notmatch '"skip_next"')
        Push-Click $speakers[0] $speakers[1] 1300; Save-Shot 'speakers-again'
        Push-Click $here[0] $here[1] 300
        Test-That 'and back on this PC' (Test-Asked 'PUT /v1/me/player \{"device_ids":\["standin"\]')
        Start-Sleep -Milliseconds 1200; Save-Shot 'speakers-back'
        [KelpWindow]::Key($h, 0x20)
        Test-That 'where Kelpline is in charge again' (Test-Told '"command":"(pause|play)"')
        [KelpWindow]::Close($h); [void](Test-Ended 5000)
    } finally { Stop-Checked }
}
if ($Parts -contains 15) {
    # The words of the song, lit up as they are sung.
    try {
        Start-Checked -Size '1280x800' -Settings @{ linked = $true }
        Test-That 'nobody is asked for lyrics before they are opened' ((Read-Log "$WorkDir\requests.log") -notmatch '/lyrics/')
        [KelpWindow]::Key($h, 0x4A, $true)
        Test-That 'Ctrl+J asks for the words of the song' (Test-Asked 'GET /lyrics/api/get\?artist_name=\S+track_name=\S+duration=200')
        Test-That 'and for all entries of it, to compare them' (Test-Asked 'GET /lyrics/api/search\?artist_name=')
        Start-Sleep -Milliseconds 1500; Save-Shot 'lyrics-1'
        Start-Sleep -Milliseconds 700; Save-Shot 'lyrics-2'
        Start-Sleep -Milliseconds 3300; Save-Shot 'lyrics-3'
        Push-Click 560 500 300
        Test-That 'pressing a line jumps there' (Test-Told '"command":"seek"|"seek".*"position_ms"')
        Start-Sleep -Milliseconds 1200; Save-Shot 'lyrics-jumped'
        Push-Click $earlier[0] $earlier[1] 200; Push-Click $earlier[0] $earlier[1] 700; Save-Shot 'lyrics-timing'
        Test-That 'the timing can be set' (Test-Saved { param($s) $s.habits.words_early_ms -eq 200 })
        Push-Wheel -4 560 400; Save-Shot 'lyrics-scrolled'
        [KelpWindow]::Key($h, 0x4A, $true); Start-Sleep -Milliseconds 700; Save-Shot 'lyrics-closed'
        [KelpWindow]::Close($h); [void](Test-Ended 5000)
    } finally { Stop-Checked }
}
if ($Parts -contains 16) {
    # Songs that wait, in the card and on the page of the queue, play when they are pressed.
    function Measure-Skips { ([regex]::Matches((Read-Log "$data\commands.log"), '"skip_next"')).Count }
    try {
        Start-Checked -Size '1280x800' -Settings @{ linked = $true }
        Start-Sleep -Milliseconds 700; Push-Click 1102 542 300
        Test-That 'the second song that waits is two songs on' ((Wait-Until { (Measure-Skips) -eq 2 }))
        Start-Sleep -Milliseconds 3200; Save-Shot 'next-pressed'
        Test-That 'and nothing else is asked of Spotify for that' ((Measure-Skips) -eq 2 -and (Read-Log "$WorkDir\requests.log") -notmatch 'PUT /v1/me/player/play')
        [KelpWindow]::Key($h, 0x55, $true); Start-Sleep -Milliseconds 700
        Push-Click 560 319 300; Save-Shot 'queue-pressed'
        Test-That 'the page of the queue does the same' (Wait-Until { (Measure-Skips) -eq 5 })
        [KelpWindow]::Close($h); [void](Test-Ended 5000)
    } finally { Stop-Checked }
}
if ($Parts -contains 17) {
    # Someone brings the playlists of their account here. Spotify's page for making an
    # entry, signing in for it and agreeing to it are all made up.
    $first = @{ KELPLINE_CHECK_API = 'http://127.0.0.1:9/v1/'; KELPLINE_CHECK_SITE = '{site}'; KELPLINE_CHECK_ABOUT = '{site}/oembed'; KELPLINE_CHECK_ACCOUNT = '{site}/v1/' }
    try {
        Remove-Item "$WorkDir\Kelpline\browser", "$WorkDir\Kelpline\library.json", "$WorkDir\entry" -Recurse -Force -Confirm:$false -ErrorAction SilentlyContinue
        Start-Checked -Size '1280x800' -OwnPlayer -Settings @{ soloist = $null } -Environment $first
        Start-Sleep -Milliseconds 2600; Save-Shot 'bring-ways'
        Push-Click $ways[0] $ways[1] 700; Save-Shot 'bring-more-ways'
        Push-Click $bring[0] $bring[1] 300
        Test-That 'after signing in, the form is opened' (Wait-Until { (Read-Log "$WorkDir\requests.log") -match '(?s)GET /login\?to=dashboard.*GET /dashboard .*GET /dashboard/create' } 15000)
        Start-Sleep -Milliseconds 2200; Save-Shot 'bring-form'
        Test-That 'the form is saved' (Wait-Until { (Read-Log "$WorkDir\requests.log") -match 'GET /pressed/made-' } 8000)
        $form = [uri]::UnescapeDataString(([regex]::Match((Read-Log "$WorkDir\requests.log"), 'GET /pressed/made-(\S+)')).Groups[1].Value) | ConvertFrom-Json
        Test-That 'with a name, a description and the address filled in once' ($form.name -eq 'Kelpline' -and $form.description -and ($form.uris -join ' ') -eq 'http://127.0.0.1:8000/callback' -and $form.web)
        Test-That "and Spotify's terms are left for the user to tick" (-not $form.terms)
        Test-That 'its client ID is taken from the address' (Test-Asked 'GET /authorize\?client_id=0123456789abcdef0123456789abcdef&')
        Start-Sleep -Milliseconds 900; Save-Shot 'bring-agree'
        Test-That 'after agreeing the playlists are asked for' (Wait-Until { (Read-Log "$WorkDir\requests.log") -match 'GET /v1/me/playlists' } 8000)
        Start-Sleep -Milliseconds 1500; Save-Shot 'bring-done'
        Test-That 'and whole songs play from now on' (Test-Saved { param($s) $s.signed_in -and $s.small_player })
        [KelpWindow]::Close($h); [void](Test-Ended 5000); Stop-Checked

        # Whoever has an entry from another device only signs in.
        Remove-Item "$WorkDir\Kelpline\browser", "$WorkDir\Kelpline\library.json" -Recurse -Force -Confirm:$false -ErrorAction SilentlyContinue
        [IO.File]::WriteAllText("$WorkDir\entry", 'x')
        Start-Checked -Size '1280x800' -OwnPlayer -Settings @{ soloist = $null } -Environment $first
        Start-Sleep -Milliseconds 2600; Push-Click $ways[0] $ways[1] 700; Push-Click $bring[0] $bring[1] 300
        Test-That 'an entry that is there already is found' (Wait-Until { (Read-Log "$WorkDir\requests.log") -match 'GET /authorize\?client_id=fedcba9876543210fedcba9876543210&' } 20000)
        Test-That 'without the form for a new one' ((Read-Log "$WorkDir\requests.log") -notmatch 'GET /dashboard/create')
        [KelpWindow]::Close($h); [void](Test-Ended 5000)
    } finally { Stop-Checked }
}
if ($Parts -contains 18) {
    # Equalizer APO's own installer never runs here. The check version only makes a folder.
    $faders = 932, 755; $offer = 752, 409; $bass = 798, 225
    $made = "$WorkDir\apo-made"; $music = "$WorkDir\own-music"
    try {
        New-Item -ItemType Directory -Force $WorkDir, $music | Out-Null
        if (Test-Path $made) { Remove-Item $made -Recurse -Force -Confirm:$false }
        [IO.File]::WriteAllText("$WorkDir\installer.exe", 'not a program')
        Start-Checked -Size '1280x800' -Settings @{ linked = $true } -Environment @{ KELPLINE_CHECK_BOOST = $made; KELPLINE_CHECK_APO = "$WorkDir\installer.exe" }
        Push-Click $faders[0] $faders[1] 900; Save-Shot 'offer'
        Push-Click $offer[0] $offer[1] 500; Save-Shot 'setting-up'
        Test-That 'one press sets the equaliser up' (Wait-Until { Test-Path $made } 6000)
        Start-Sleep -Milliseconds 900; Save-Shot 'set-up'
        Push-Click $bass[0] $bass[1] 500; Save-Shot 'set-up-bass'
        Test-That 'and it works at once' (Wait-Until { (Read-Log "$made\kelpline.txt") -match 'GraphicEQ: 31 6; 62 5' })
        [KelpWindow]::Close($h); [void](Test-Ended 5000)
        Stop-Checked

        # Whoever installs Equalizer APO by hand has nothing else to do.
        Remove-Item $made -Recurse -Force -Confirm:$false
        Start-Checked -Size '1280x800' -Settings @{ linked = $true; sound = @{ equaliser = $true; bands = @(7, 5, 0, 0, 0, 0, 0, 0, 0, 0) } } -Environment @{ KELPLINE_CHECK_BOOST = $made }
        Start-Sleep -Milliseconds 1500
        New-Item -ItemType Directory $made | Out-Null
        Test-That 'installed by hand, it works without another press' (Wait-Until { (Read-Log "$made\kelpline.txt") -match 'GraphicEQ: 31 7; 62 5' } 30000)
        [KelpWindow]::Close($h); [void](Test-Ended 5000)
        Stop-Checked

        # Kelpline does it itself for files, so nothing has to be set up.
        New-Silence "$music\Low Balcony - Paper Lanterns.wav" 90
        if (Test-Path $made) { Remove-Item $made -Recurse -Force -Confirm:$false }
        Start-Checked -Size '1280x800' -OwnPlayer -Settings @{ soloist = $null; music = @($music) } -Environment @{ KELPLINE_CHECK_API = 'http://127.0.0.1:9/v1/'; KELPLINE_CHECK_SILENT = '1'; KELPLINE_CHECK_BOOST = $made; KELPLINE_CHECK_APO = "$WorkDir\installer.exe" }
        Start-Sleep -Milliseconds 900; Push-Click 142 148 1200; Push-Click 560 310 1200; Save-Shot 'own-file'
        Push-Click 970 755 900; Save-Shot 'own-tuner'
        Push-Click $bass[0] $bass[1] 500; Save-Shot 'own-bass'
        Test-That 'the equaliser works for files without any setup' (Test-Saved { param($s) $s.sound.bands[0] -eq 6 -and $s.last.track -like 'file:song:*' })
        [KelpWindow]::Close($h)
        Test-That 'closing ends the file as well' (Test-Ended 5000)
    } finally { Stop-Checked }
}
if ($Parts -contains 19) {
    # The stand-in player streams in "High" until its folder asks for lossless.
    $lossless = 727, 355
    try {
        $folder = "$WorkDir\soloist\data\settings"
        if (Test-Path $folder) { Remove-Item $folder -Recurse -Force -Confirm:$false }
        Start-Checked -Size '1280x1000' -OwnPlayer
        Start-Sleep -Milliseconds 1200
        Test-That 'nothing is written into the player''s folder unasked' (-not (Test-Path $folder))
        # The quality in the player leads to its setting.
        Push-Click 806 955 900; Save-Shot 'quality-high'
        Push-Click $lossless[0] $lossless[1] 400
        Test-That 'lossless can be chosen' (Test-Saved { param($s) $s.sound.quality -eq 'lossless' })
        Test-That 'the player is asked for it' (Wait-Until { (Read-Log "$folder\prefs") -match '(?s)play_bitrate_enumeration=5.*non_metered_enumeration=5.*non_metered_migrated=true' })
        Test-That 'and starts again for it' (Wait-Until { @(Get-Content "$data\started.log" -ErrorAction SilentlyContinue).Count -ge 2 })
        Start-Sleep -Milliseconds 1500; Save-Shot 'quality-lossless'
        Test-That 'the quality that is shown is the one the player reports' ((Compare-Lit 'quality-high' 'quality-lossless' 235 860 950) -gt 8)
        [KelpWindow]::Close($h); [void](Test-Ended 5000)
        Stop-Checked

        # Spotify keeps the choice for this account, so there is no switch that does nothing.
        New-Item -ItemType Directory -Force "$folder\Users\made-user" | Out-Null
        $note = "a=1`naudio.non_metered_quality_migrated_to_playback_settings=true`n"
        [IO.File]::WriteAllText("$folder\Users\made-user\prefs", $note)
        Start-Checked -Size '1280x1000' -OwnPlayer
        Start-Sleep -Milliseconds 1200
        [KelpWindow]::Key($h, 0xBC, $true); Start-Sleep -Milliseconds 500
        Push-Click $sound[0] $sound[1] 900; Save-Shot 'quality-kept'
        Push-Click $lossless[0] $lossless[1] 700
        Test-That 'where Spotify keeps the choice, the way to change it is shown instead' ((Compare-Lit 'quality-lossless' 'quality-kept' 400 400 900) -gt 25 -and -not (Read-Settings).sound.quality)
        Test-That 'and that account''s notes stay as they are' ([IO.File]::ReadAllText("$folder\Users\made-user\prefs") -eq $note)
        [KelpWindow]::Close($h)
        Test-That 'closing ends everything' (Test-Ended 5000)
    } finally {
        Stop-Checked
        # Another part would find the note, and its page would look different.
        if (Test-Path $folder) { Remove-Item $folder -Recurse -Force -Confirm:$false }
    }
}
if ($Parts -contains 20) {
    try {
        Start-Checked -Size '1280x800'
        Start-Sleep -Milliseconds 1500
        foreach ($i in 1..7) { [KelpWindow]::Key($h, 0x09); Start-Sleep -Milliseconds 150 }
        Save-Shot 'keys-chosen'
        [KelpWindow]::Key($h, 0x20); Start-Sleep -Milliseconds 1200; Save-Shot 'keys-open'
        Test-That 'Tab chooses, and Space opens that' ((Compare-Lit 'keys-chosen' 'keys-open') -gt 2000)
        Test-That 'without pausing the music' ((Read-Log "$data\commands.log") -notmatch 'pause')
        [KelpWindow]::Key($h, 0x09, $false, $true); Start-Sleep -Milliseconds 500; Save-Shot 'keys-back'
        Test-That 'Shift and Tab go back' (Test-Marked 'keys-back' 'keys-open' 240 342)
        Push-Click 640 65 400
        [KelpWindow]::Key($h, 0x20)
        Test-That 'after a click Space pauses again' (Test-Told 'pause')
        # A setting far down on its page.
        [KelpWindow]::Key($h, 0xBC, $true); Start-Sleep -Milliseconds 500
        Push-Click $style[0] $style[1] 900; Save-Shot 'style-top'
        Push-Click 250 158 300; [KelpWindow]::Type($h, 'animations'); Start-Sleep -Milliseconds 700
        Push-Click 600 200 1500; Save-Shot 'style-sought'
        Test-That 'the search scrolls to what it found' ((Compare-Lit 'style-top' 'style-sought' 680 370 960) -gt 1000)
        [KelpWindow]::Close($h); [void](Test-Ended 5000)
    } finally { Stop-Checked }
}
if ($Parts -contains 21) {
    # The app exchanges its own file, so it gets one that may be exchanged.
    $given = $Exe; $own = "$WorkDir\own\Kelpline.exe"; $release = "$WorkDir\release\Kelpline.exe"
    try {
        New-Item -ItemType Directory -Force (Split-Path $own), (Split-Path $release) | Out-Null
        Copy-Item $given $own -Force; Copy-Item $given $release -Force
        # The new one is the same program with a few bytes more, which harm nothing.
        $end = [IO.File]::Open($release, 'Append'); $end.Write([byte[]](1..16), 0, 16); $end.Dispose()
        $Exe = $own
        Start-Checked -Environment @{ KELPLINE_CHECK_UPDATE = '{site}/release' }
        Save-Shot 'renew-before'
        Test-That 'a newer version is looked for by itself' (Wait-Until { (Read-Log "$WorkDir\requests.log") -match 'GET /release ' } 20000)
        Test-That 'and is offered on the home page' (Wait-Until { Start-Sleep -Milliseconds 700; Save-Shot 'renew-card'; (Compare-Lit 'renew-before' 'renew-card') -gt 1500 } 30000)
        Push-Click $renew[0] $renew[1] 300
        Test-That 'the old version ends' (Test-Ended 40000)
        Test-That 'and its file is the new one' ((Get-FileHash $own).Hash -eq (Get-FileHash $release).Hash)
        $next = { Get-Process Kelpline -ErrorAction SilentlyContinue | Where-Object { $_.Path -eq $own } }
        Test-That 'which opens by itself' (Wait-Until { & $next } 10000)
        $script:app = & $next | Select-Object -First 1; [void]$script:app.Handle; $script:started += $script:app
        Test-That 'has a window' (Wait-Until { [KelpWindow]::Find($script:app.Id) -ne [IntPtr]::Zero } 20000)
        $script:h = [KelpWindow]::Find($script:app.Id); [KelpWindow]::SendBack($script:h); [KelpWindow]::Activate($script:h, $true)
        Test-That 'and leaves nothing of the old one behind' (Wait-Until { -not (Test-Path "$WorkDir\own\Kelpline.old") -and -not (Test-Path "$WorkDir\Kelpline\update") } 10000)
        Test-That 'what is new in it is kept for its first start' ((Read-Settings).renewed.version -eq '9.1.0')
        [KelpWindow]::Close($h); [void](Test-Ended 8000)
    } finally {
        $Exe = $given; Stop-Checked
        Remove-Item (Split-Path $own), (Split-Path $release) -Recurse -Force -Confirm:$false -ErrorAction SilentlyContinue
    }
}
if ($Parts -contains 22) {
    $kept = "$WorkDir\kept.json"
    try {
        Remove-Item $kept -ErrorAction SilentlyContinue
        $look = @{ skin = 'neon'; corners = 40 }
        Start-Checked -Size '1280x1000' -Settings @{ look = $look; habits = @{ skip_explicit = $true; words_early_ms = 300 } } -Environment @{ KELPLINE_CHECK_SAVED = $kept; KELPLINE_CHECK_CHOSEN = $kept }
        [KelpWindow]::Key($h, 0xBC, $true); Start-Sleep -Milliseconds 500
        Push-Click $start[0] $start[1] 900; Save-Shot 'keepsake'
        Push-Click $keep[0] $keep[1] 600
        Test-That 'everything goes into one file' (Wait-Until { (Test-Path $kept) -and ([IO.File]::ReadAllText($kept) | ConvertFrom-Json).words_early -eq 300 })
        [KelpWindow]::Close($h); [void](Test-Ended 5000); Stop-Checked
        Start-Checked -Size '1280x1000' -Environment @{ KELPLINE_CHECK_SAVED = $kept; KELPLINE_CHECK_CHOSEN = $kept }
        [KelpWindow]::Key($h, 0xBC, $true); Start-Sleep -Milliseconds 500
        Push-Click $start[0] $start[1] 900
        Push-Click $back[0] $back[1] 600
        Test-That 'and comes back from it' (Test-Saved { param($s) $s.habits.skip_explicit -and $s.habits.words_early_ms -eq 300 -and $s.look.corners -eq 40 -and $s.look.skin -eq 'neon' })
        Save-Shot 'keepsake-back'
        [KelpWindow]::Close($h); [void](Test-Ended 5000)
    } finally { Stop-Checked; Remove-Item $kept -ErrorAction SilentlyContinue }
}
exit $failed
