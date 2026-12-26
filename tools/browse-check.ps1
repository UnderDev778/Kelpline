# Uses the app in a real window with stand-ins for Spotify and Soloist: search,
# playlists, albums, artists, going back, playing, sorting, making playlists, and
# colours that follow the song. Never touches the clipboard or a browser.
# Needs a debug build with --features screen-check.
param(
    [Parameter(Mandatory)] [string] $Exe,
    [Parameter(Mandatory)] [string] $StandIns,
    [Parameter(Mandatory)] [string] $WorkDir,
    [Parameter(Mandatory)] [string] $OutDir,
    # Which parts to run: 1 moving around, playing and scrolling; 2 changing lists;
    # 3 the queue; 4 the handle beside long lists.
    [int[]] $Parts = @(1, 2, 3, 4)
)
$ErrorActionPreference = 'Stop'
. "$PSScriptRoot\common.ps1"
Remove-Item "$OutDir\*.png" -ErrorAction SilentlyContinue
function Get-Hue([string] $file, [int] $x, [int] $y) {
    $b = [Drawing.Bitmap]::FromFile($file)
    try { $b.GetPixel($x, $y).GetHue() } finally { $b.Dispose() }
}
# Where the handle beside a long list is.
$line = 963
$frameLog = "$WorkDir\frames.log"
function Get-LogEnd { $s = [IO.File]::Open($frameLog, 'Open', 'Read', 'ReadWrite'); $s.Length; $s.Dispose() }
# How long each frame since then took to draw, in milliseconds.
function Read-Frames([long] $from) {
    $s = [IO.File]::Open($frameLog, 'Open', 'Read', 'ReadWrite')
    try { [void]$s.Seek($from, 'Begin'); $text = (New-Object IO.StreamReader $s).ReadToEnd() } finally { $s.Dispose() }
    foreach ($m in [regex]::Matches($text, 'frame duration: ([\d.]+)(ms|.s)\r?\n')) {
        [double]::Parse($m.Groups[1].Value, [Globalization.CultureInfo]::InvariantCulture) / $(if ($m.Groups[2].Value -eq 'ms') { 1 } else { 1000 })
    }
}
# How many pixels differ between two pictures inside a rectangle.
function Compare-Shots([string] $one, [string] $two, [int] $x, [int] $y, [int] $w, [int] $h) {
    $a = [Drawing.Bitmap]::FromFile("$OutDir\$one.png"); $b = [Drawing.Bitmap]::FromFile("$OutDir\$two.png")
    try {
        $n = 0
        for ($i = $x; $i -lt $x + $w; $i++) { for ($j = $y; $j -lt $y + $h; $j++) { if ([Math]::Abs($a.GetPixel($i, $j).G - $b.GetPixel($i, $j).G) -gt 40) { $n++ } } }
        $n
    } finally { $a.Dispose(); $b.Dispose() }
}
function Push-Scroll([int] $times, [int] $notches, [int] $pause = 25) {
    for ($i = 0; $i -lt $times; $i++) { [KelpWindow]::Wheel($h, 600, 450, $notches); Start-Sleep -Milliseconds $pause }
}

if ($Parts -contains 1) {
    try {
        Start-Checked -Size '1280x800' -Environment @{ GPUI_MEASUREMENTS = '1' } -Log $frameLog
        Test-That 'every playlist is requested at startup' (Test-Asked '/me/playlists\?limit=50')

        # Search, one kind of result, and playing one followed by the ones after it.
        Push-Click 330 38 200
        [KelpWindow]::Type($h, 'made up')
        Test-That 'typing searches' (Test-Asked '/search\?q=made\+up&')
        Start-Sleep -Milliseconds 1200; Save-Shot 'search'
        Test-That 'one search is sent per pause, not per letter' ((Measure-Asked '/search\?') -eq 1)
        Push-Wheel -20; Save-Shot 'other-sites'; Push-Wheel 20
        Push-Click 600 428
        Test-That 'a found song is followed by the next ones' (Test-Asked 'PUT /v1/me/player/play\?device_id=standin \{"uris":\["spotify:track:made1","spotify:track:made2"')
        Push-Click 370 152 900; Save-Shot 'songs'
        Test-That 'one kind goes on after the first ten' (Test-Asked '/search\?q=made\+up&type=track&limit=10&offset=10')
        Push-Scroll 20 -3
        Test-That 'until there are no more' ((Test-Asked 'type=track&limit=10&offset=20') -and (Measure-Asked 'offset=30') -eq 0)

        # A playlist, a song in it, and the pages its names lead to.
        Push-Click 140 295 100
        Test-That 'a playlist opens' (Test-Asked '/playlists/made1/items\?limit=50&offset=0')
        Start-Sleep -Milliseconds 1200; Save-Shot 'playlist'
        Push-Click 560 315
        Test-That 'a playlist song continues through the playlist' (Test-Asked 'PUT .*"context_uri":"spotify:playlist:made1","offset":\{"uri":"spotify:track:made1"\}')
        $plays = Measure-Asked 'PUT '
        Push-Click 640 315 100
        Test-That 'an album name opens its page' (Test-Asked 'GET /v1/albums/made1 ')
        Test-That 'the rest of the album loads' (Test-Asked '/albums/made1/tracks\?limit=50&offset=20')
        Start-Sleep -Milliseconds 1200; Save-Shot 'album'
        Test-That 'opening a name does not play the song under it' ((Measure-Asked 'PUT ') -eq $plays)
        $areas = @(@(254, 400), @(900, 38), @(1140, 38), @(1192, 38), @(1244, 38)) | ForEach-Object { [KelpWindow]::PartAt($h, $_[0], $_[1]) }
        Test-That "the window can be dragged and has its three buttons ($($areas -join ' '))" (($areas -join ' ') -eq '2 2 8 9 20')
        Push-Click 700 315
        Test-That 'an album song continues through the album' (Test-Asked 'PUT .*"context_uri":"spotify:album:made1","offset":\{"uri":"spotify:track:alb1x1"\}')
        Push-Click 480 157 100
        Test-That 'an artist name opens its page' (Test-Asked 'GET /v1/artists/made1 ')
        Test-That 'albums and singles are listed' ((Test-Asked 'include_groups=album&limit=10&offset=10') -and (Test-Asked 'include_groups=single'))
        Start-Sleep -Milliseconds 1200; Save-Shot 'artist'
        Push-Click 580 392
        Test-That 'only songs by this artist are played' (Test-Asked 'PUT .*\{"uris":\["spotify:track:made1","spotify:track:made8"\]\}')
        Push-Scroll 8 -1
        Start-Sleep -Milliseconds 700; Save-Shot 'artist-covers'

        # Back twice, without asking for anything again.
        $before = Measure-Asked 'GET /v1/'
        Push-Click 94 38 700; Save-Shot 'back-to-album'
        Push-Click 94 38 700; Save-Shot 'back-to-playlist'
        Test-That 'going back asks Spotify for nothing' ((Measure-Asked 'GET /v1/') -eq $before)

        # One step of the wheel glides. Paused, so that nothing else moves.
        Push-Click 104 755 300
        [KelpWindow]::Activate($h, $true)
        Start-Sleep -Milliseconds 1000
        $from = Get-LogEnd
        $moves = @([KelpWindow]::Moves($h, -1, 340, 300, 200, 280, 600))
        Start-Sleep -Milliseconds 100
        $frames = @(Read-Frames $from)
        $between = @($moves | Where-Object { $_ -gt 0 -and $_ -lt 100 } | Select-Object -Unique)
        $back = 0; for ($i = 1; $i -lt $moves.Count; $i++) { if ($moves[$i] -lt $moves[$i - 1]) { $back++ } }
        "      one wheel step, seen at: $(($moves | Select-Object -Unique) -join ' '); drawn in $($frames.Count) frames"
        Test-That 'a wheel step glides instead of jumping' ($between.Count -ge 4 -and $frames.Count -ge 12)
        Test-That 'it only moves forward and stops after exactly 100 pixels' ($back -eq 0 -and $moves[-1] -eq 100)
        $from = Get-LogEnd
        $clock = [Diagnostics.Stopwatch]::StartNew()
        while ($clock.ElapsedMilliseconds -lt 2000) { [KelpWindow]::Wheel($h, 600, 450, -1); Start-Sleep -Milliseconds 60 }
        $ms = $clock.Elapsed.TotalMilliseconds
        $frames = @(Read-Frames $from | Sort-Object)
        '      steady scrolling: {0:n0} frames/s, median {1:n2} ms, slowest 1% {2:n2} ms' -f ($frames.Count / $ms * 1000), $frames[[int]($frames.Count / 2)], $frames[[int](($frames.Count - 1) * 0.99)]
        Push-Scroll 30 3 15
        Push-Click 104 755 600

        # Colours follow the song.
        Push-Click 152 755 100
        Test-That 'the next button skips' (Test-Told '"skip_next"')
        Start-Sleep -Milliseconds 2400; Save-Shot 'next-song'
        $old = Get-Hue "$OutDir\back-to-playlist.png" 116 6
        $new = Get-Hue "$OutDir\next-song.png" 116 6
        $apart = [Math]::Abs($old - $new); $apart = [Math]::Min($apart, 360 - $apart)
        Test-That "colours follow the song (hue $([int]$old) to $([int]$new))" ($apart -gt 20)

        # Long playlists load as they are scrolled.
        Push-Scroll 40 -3
        Test-That 'scrolling loads the next page' (Test-Asked 'playlists/made1/items\?limit=50&offset=50')
        Push-Scroll 70 -3
        Test-That 'the last page loads and nothing past it' ((Test-Asked 'made1/items\?limit=50&offset=100') -and (Measure-Asked 'offset=150') -eq 0)

        # Problems are explained, and the song still plays.
        Push-Click 140 349 100
        Test-That 'a closed playlist is asked for once' ((Test-Asked 'made2/items') -and (Measure-Asked 'made2/items') -eq 1)
        Start-Sleep -Milliseconds 700; Save-Shot 'closed'
        Push-Click 140 403 100
        [void](Test-Asked 'made3/items')
        Start-Sleep -Milliseconds 1200
        Push-Click 560 315 100
        Test-That 'if Spotify refuses, the song is played by itself' (Test-Told '"command":"play","type":"command","uri":"spotify:track:made1"')
        Test-That 'and the next ones are queued' (Test-Told '(?s)"play".*"add_to_queue".*spotify:track:made2"')
        Start-Sleep -Milliseconds 500; Save-Shot 'alone'
        foreach ($front in $false, $true) {
            [KelpWindow]::Activate($h, $front)
            Start-Sleep -Milliseconds 1200; Save-Shot "bars-1-$front"
            Start-Sleep -Milliseconds 350; Save-Shot "bars-2-$front"
            $changed = Compare-Shots "bars-1-$front" "bars-2-$front" 778 300 40 30
            if ($front) { Test-That "the bars beside the playing song move ($changed pixels)" ($changed -gt 10) }
            else { Test-That "they rest while the window is behind others ($changed pixels)" ($changed -eq 0) }
        }
        $app.Refresh()
        "      private MB after browsing: {0:n0}" -f ($app.PrivateMemorySize64 / 1MB)
        [KelpWindow]::Close($h)
        Test-That 'closing the window ends the program' (Test-Ended 5000)
    } finally { Stop-Checked }
}

if ($Parts -contains 2) {
    try {
        $list = "$WorkDir\list.txt"
        New-Item -ItemType Directory -Force $WorkDir | Out-Null
        [IO.File]::WriteAllText($list, "Low Balcony - Second Bus Home (Official Video)`nIlinca Dor - Quiet Engine`nNobody - Not There At All`n")
        Start-Checked -Size '1280x800' -Environment @{ KELPLINE_CHECK_PASTE = $list }

        # Sorting needs every song, and then plays them in the order shown.
        Push-Click 140 295 1200
        Push-Click 405 270 100
        Test-That 'sorting loads the whole list' (Test-Asked 'made1/items\?limit=50&offset=100')
        Start-Sleep -Milliseconds 900; Save-Shot 'sorted'
        Push-Click 560 315
        Test-That 'a sorted list plays in the order shown' (Test-Asked 'PUT .*\{"uris":\["spotify:track:made2","spotify:track:made')
        Push-Click 309 270 500
        Push-Click 860 222 200
        [KelpWindow]::Type($h, 'quiet eng'); Start-Sleep -Milliseconds 700; Save-Shot 'found'
        Push-Click 560 315
        Test-That 'finding in a list leaves only what matches' (Test-Asked 'PUT .*\{"uris":\["spotify:track:made9",')
        Push-Click 140 349 700; Push-Click 94 38 700; Save-Shot 'found-again'
        Push-Click 860 222 200
        [KelpWindow]::Key($h, 0x41, $true); [KelpWindow]::Key($h, 0x08)
        Start-Sleep -Milliseconds 600

        # Taking a song out.
        [KelpWindow]::RightClick($h, 450, 315); Start-Sleep -Milliseconds 600; Save-Shot 'menu'
        Push-Click 560 440 500
        Test-That 'a song leaves the playlist' (Test-Asked 'DELETE /v1/playlists/made1/items \{"items":\[\{"uri":"spotify:track:made1"\}\]\}')
        Save-Shot 'removed'

        # A list from somewhere else becomes a playlist.
        Push-Click 227 248 700
        Push-Click 562 279 100
        Test-That 'each pasted song is looked up' ((Test-Asked 'q=Low\+Balcony\+Second\+Bus\+Home&type=track') -and (Test-Asked 'q=Nobody\+Not\+There') -and (Test-Asked 'q=Not\+There\+At\+All&type=track'))
        Start-Sleep -Milliseconds 700; Save-Shot 'pasted'
        Push-Click 385 279 400
        Test-That 'a playlist needs a name' ((Measure-Asked 'POST /v1/me/playlists') -eq 0)
        Push-Click 500 222 200
        [KelpWindow]::Type($h, 'Brand New'); Start-Sleep -Milliseconds 300
        Push-Click 385 279 100
        Test-That 'the playlist is made and private' (Test-Asked 'POST /v1/me/playlists \{"name":"Brand New","public":false\}')
        Test-That 'and gets the songs that were found' (Test-Asked 'POST /v1/playlists/made90/items \{"uris":\["spotify:track:made1","spotify:track:made9"\]\}')
        Test-That 'then it opens' (Test-Asked 'GET /v1/playlists/made90/items')
        Start-Sleep -Milliseconds 1000; Save-Shot 'made'

        # The search box belongs to the search page.
        Push-Click 330 38 200
        [KelpWindow]::Type($h, 'made'); Start-Sleep -Milliseconds 1300
        Push-Click 140 403 900; Save-Shot 'box-empty'
        Push-Click 94 38 700; Save-Shot 'box-back'
        Test-That 'going back to results does not search again' ((Measure-Asked '/search\?q=made&') -eq 1)
        [KelpWindow]::Close($h)
        [void](Test-Ended 5000)
    } finally { Stop-Checked }
}

if ($Parts -contains 3) {
    try {
        function Measure-Queued { ([regex]::Matches((Read-Log "$data\commands.log"), '"add_to_queue"')).Count }
        Start-Checked -Size '1280x800'
        Push-Click 140 295 1300
        Push-Click 907 371
        Test-That 'the plus in a row adds its song' (Test-Told '"add_to_queue".*spotify:track:made2"')
        [KelpWindow]::MiddleClick($h, 560, 483)
        Test-That 'so does a middle click' (Test-Told '"add_to_queue".*spotify:track:made5"')
        Push-Click 560 539
        [KelpWindow]::Key($h, 0x51)
        Test-That 'and Q on the chosen row' (Test-Told '"add_to_queue".*spotify:track:made6"')
        $before = Measure-Queued
        [KelpWindow]::MiddleClick($h, 560, 427); Start-Sleep -Milliseconds 400
        Test-That 'a song that cannot be played stays out' ((Measure-Queued) -eq $before -and $before -eq 3)

        # Only what a search in the list has left.
        Push-Click 860 222 200
        [KelpWindow]::Type($h, 'quiet eng'); Start-Sleep -Milliseconds 900
        Push-Click 702 222
        Test-That 'the button over a list adds what is shown' (Test-Told '"add_to_queue".*spotify:track:made9"')
        Start-Sleep -Milliseconds 600; $before = Measure-Queued

        # A whole playlist from its menu, which takes two pages of songs.
        [KelpWindow]::RightClick($h, 140, 457); Start-Sleep -Milliseconds 500; Save-Shot 'playlist-menu'
        Push-Click 240 514
        Test-That 'a playlist is read as far as is needed' (Test-Asked '/playlists/made4/items\?limit=50&offset=50')
        Test-That 'and at most a hundred of its songs are added' ((Wait-Until { (Measure-Queued) -ge $before + 90 } 12000) -and (Measure-Queued) -le $before + 100)
        [KelpWindow]::Key($h, 0x55, $true); Start-Sleep -Milliseconds 900; Save-Shot 'queue'
        [KelpWindow]::Close($h)
        Test-That 'closing still ends the program' (Test-Ended 5000)
    } finally { Stop-Checked }
}
if ($Parts -contains 4) {
    try {
        Start-Checked
        Push-Click 140 457 100
        Test-That 'a long playlist opens' (Test-Asked 'made4/items\?limit=50&offset=0')
        Start-Sleep -Milliseconds 900; Save-Shot 'handle-top'
        # Pressing far down the line brings the handle there, and the songs follow.
        [KelpWindow]::Drag($h, $line, 180, $line, 620)
        Test-That 'the handle reaches songs far down' (Test-Asked 'made4/items\?limit=50&offset=850')
        Start-Sleep -Milliseconds 900; Save-Shot 'handle-end'
        [KelpWindow]::Drag($h, $line, 590, $line, 90)
        Start-Sleep -Milliseconds 500; Save-Shot 'handle-back'
        Test-That 'and goes back to the top' ((Compare-Shots 'handle-top' 'handle-back' 260 120 300 200) -lt 200)
        Test-That 'each page is asked for once' ((Measure-Asked 'made4/items') -eq 18)
    } finally { Stop-Checked }
}
exit $script:failed
