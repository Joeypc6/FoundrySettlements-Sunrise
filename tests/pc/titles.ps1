# Traveler's Titles cases (specs/integrations/travelerstitles.md section 6), dot-sourced by foundry814.ps1 -Mode scenario; see README.md.
# Traveler's Titles logs and narrates nothing, so a title is found by its pixels: the colony colour over a black floor.

Add-Type -AssemblyName System.Drawing
$evidence = Join-Path $PSScriptRoot '../evidence/titles'
New-Item -ItemType Directory -Force $evidence | Out-Null
$checks = [ordered]@{}
# A camp centred on x 0 z 0 gets the first palette colour; biome and dimension titles are white.
$colour = @(0x3A, 0xB3, 0xDA)
$shown = 100
$absent = 10
$outsideX = 300
$gctl = "$lab/$key.guest.control.json"

function G { $r = & "$build/sunrise-ctl.exe" --socket $gctl --timeout 60 @args; if ($LASTEXITCODE) { throw "Guest command failed $args : $r" }; $r }

# Matching pixels (every 2nd) in the band where a 1280x720, GUI scale 2 screen draws a region title.
function Title-Pixels([string] $png) {
    $image = New-Object System.Drawing.Bitmap $png
    try {
        if ($image.Width -ne 1280 -or $image.Height -ne 720) { throw "Screenshot is $($image.Width)x$($image.Height), not 1280x720" }
        $n = 0
        for ($y = 224; $y -le 256; $y += 2) {
            for ($x = 240; $x -le 1040; $x += 2) {
                $p = $image.GetPixel($x, $y)
                if ([math]::Abs($p.R - $colour[0]) -le 30 -and [math]::Abs($p.G - $colour[1]) -le 30 -and [math]::Abs($p.B - $colour[2]) -le 30) { $n++ }
            }
        }
        $n
    } finally { $image.Dispose() }
}

# Samples every 8 ticks (a title lasts 70), keeps the shot with the most title pixels and returns that count.
function Watch-Title([string] $label, [int] $samples, [string] $client = 'Ctl') {
    $best = -1
    for ($i = 0; $i -lt $samples -and $best -lt $shown; $i++) {
        & $client wait 8 | Out-Null
        & $client screenshot "$log.$label.png" | Out-Null
        $n = Title-Pixels "$log.$label.png"
        if ($n -gt $best) { $best = $n; Copy-Item "$log.$label.png" "$evidence/$label.png" -Force }
    }
    Note "$label title pixels: $best"
    $best
}

function Black-Floor([int] $x) {
    foreach ($c in "fill $($x - 8) 99 -8 $($x + 8) 99 8 minecraft:black_concrete", "fill $($x - 8) 100 -8 $($x + 8) 103 8 minecraft:air") { try { Cmd $c | Out-Null } catch { Note "setup: $_" } }
}

function Safe-World {
    Flat-Site
    Cmd 'effect give @s minecraft:instant_health 1 4 true' | Out-Null
    try { Cmd 'clear @s' | Out-Null } catch { Note "clear: $_" }  # fails on empty hands
    Black-Floor 0
    Go 0.5 100 0.5 0 90
}

function Leave-World {
    Ctl pause | Out-Null
    Ctl click-button 'Save and Quit' | Out-Null
    Ctl wait-for screen title --timeout 120 | Out-Null
}

function Case([string] $name, [scriptblock] $body) {
    try { $checks[$name] = [bool](@(& $body)[-1]) } catch { Note "$name ERROR: $_ ($($_.InvocationInfo.PositionMessage))"; $checks[$name] = $false }
    Note ("TITLES $name " + $(if ($checks[$name]) { 'PASS' } else { 'FAIL' }))
}

Safe-World
Say 'foundry found Ashford' | Out-Null

Case 'known_colony_title' {
    Go ($outsideX + 0.5) 100 0.5 0 90
    Ctl wait-ready | Out-Null
    Black-Floor $outsideX
    Go ($outsideX + 0.5) 100 0.5 0 90
    Ctl wait 260 | Out-Null
    $out = Watch-Title 'outside-colony' 6
    Go 0.5 100 0.5 0 90
    $in = Watch-Title 'entering-ashford' 30
    ($out -lt $absent) -and ($in -ge $shown)
}

Case 'unknown_colony_no_title' {
    $lan = Ctl lan open 0
    Note "lan (no commands, so the guest is no operator): $lan"
    if (-not ($lan -match '"port"\s*:\s*(\d+)' -or $lan -match '(\d{4,5})')) { throw "No LAN port in: $lan" }
    $port = $Matches[1]
    $gdir = "$lab/$key-guest"
    New-Item -ItemType Directory -Force $gdir | Out-Null
    Copy-Item "$instance/options.txt" "$gdir/options.txt" -Force
    $proc = Start-Process -FilePath "$build/sunrise-client.exe" -WorkingDirectory $instance -ArgumentList @('--resources', $resources, '--game-dir', $instance, '--player-dir', $gdir, '--name', 'Guest', '--control', '--control-socket', $gctl, '--width', '1280', '--height', '720', '--offscreen') -WindowStyle Hidden -PassThru -RedirectStandardOutput "$log.guest.stdout" -RedirectStandardError "$log.guest.stderr"
    try {
        for ($n = 0; $n -lt 90 -and -not (Test-Path $gctl); $n++) { if ($proc.HasExited) { throw "Guest exited $($proc.ExitCode)" }; Start-Sleep 1 }
        G hello | Out-Null
        G connect "localhost:$port" | Out-Null
        G wait-ready | Out-Null
        Cmd 'effect give Guest minecraft:regeneration infinite 4 true' | Out-Null
        Cmd "tp Guest $($outsideX + 0.5) 100 0.5 0 90" | Out-Null
        G wait 260 | Out-Null
        Cmd 'tp Guest 3.5 100 3.5 0 90' | Out-Null
        $stranger = Watch-Title 'stranger-inside' 12 'G'
        # The same guest, once let in, must get the title: proof that this guest could have seen one.
        Say 'foundry invite Guest' | Out-Null
        $friend = Watch-Title 'invited-inside' 30 'G'
        ($stranger -lt $absent) -and ($friend -ge $shown)
    } finally {
        if (-not $proc.HasExited) { try { G quit | Out-Null } catch { Note "guest quit: $_" }; if (-not $proc.WaitForExit(30000)) { Stop-Process -Id $proc.Id -Force } }
        try { Ctl lan close | Out-Null } catch { Note "lan close: $_" }
    }
}

Case 'relog_inside_title' {
    Go 0.5 100 0.5 0 90
    Ctl wait 100 | Out-Null
    $before = Watch-Title 'before-relog' 3
    Leave-World
    Ctl open $world | Out-Null
    Ctl wait-for screen playing --timeout 120 | Out-Null
    $after = Watch-Title 'after-relog' 40
    ($before -lt $absent) -and ($after -ge $shown)
}

Case 'second_world' {
    Leave-World
    Ctl open "TitlesSecond-$Round" 424242 creative | Out-Null
    Ctl wait-ready | Out-Null
    Safe-World
    Ctl wait 60 | Out-Null
    $stale = Watch-Title 'second-world-no-colony' 6
    Say 'foundry found Birchfield' | Out-Null
    $new = Watch-Title 'entering-birchfield' 30
    ($stale -lt $absent) -and ($new -ge $shown)
}

$ok = -not ($checks.Values -contains $false)
Note ("TITLES all " + $(if ($ok) { 'PASS' } else { 'FAIL' }))
