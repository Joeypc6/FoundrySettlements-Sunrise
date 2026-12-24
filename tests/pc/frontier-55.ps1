# Frontier minimap (#55): ../recipes/map-frontier.md. Needs -World normal; FOUNDRY_FRONTIER is 'on' (default) or 'off'.

$evidence = Join-Path $PSScriptRoot '../evidence/frontier-55'
New-Item -ItemType Directory -Force $evidence | Out-Null
$want = if ($env:FOUNDRY_FRONTIER) { $env:FOUNDRY_FRONTIER } else { 'on' }
if ($want -notin 'on', 'off') { throw "FOUNDRY_FRONTIER is 'on' or 'off', not '$want'" }
$mods = @((Get-Content -LiteralPath (Join-Path $build 'native-mods.json') -Raw | ConvertFrom-Json).libraries | ForEach-Object { $_.mod })
if ($mods -notcontains 'foundry_settlements' -or ($mods -contains 'frontier') -ne ($want -eq 'on')) {
    throw "FOUNDRY_FRONTIER is '$want' but the build holds: $($mods -join ', ')"
}
$checks = [ordered]@{}

function Expect([string[]] $names) { foreach ($n in $names) { $checks[$n] = $false } }
function Try-Cmd([string] $c) { try { Cmd $c | Out-Null } catch { Note "setup: $_" } }
function Evidence-Shot([string] $label) { Shot $label; Copy-Item "$log.$label.png" "$evidence/$label.png" -Force }
function Screen-Name { (Ctl screen | ConvertFrom-Json).screen }
# Sleeps, not tick waits: the settings page pauses the game.
function Close-Screen { foreach ($i in 1..6) { if ((Screen-Name) -eq 'playing') { return }; Ctl close | Out-Null; Ctl sleep 0.5 } }
function World-Map([string] $label) {
    Cmd 'frontier map' | Out-Null
    Ctl wait 40 | Out-Null
    if ((Screen-Name) -eq 'playing') { throw "frontier map opened no screen at $label" }
    Evidence-Shot $label
    Close-Screen
}
# The world map dragged so that a point `dx` `dz` blocks from the player is in view (one GUI pixel a block at GUI scale 2).
function Map-Toward([string] $label, [int] $dx, [int] $dz) {
    Cmd 'frontier map' | Out-Null
    Ctl wait 40 | Out-Null
    if ((Screen-Name) -eq 'playing') { throw "frontier map opened no screen at $label" }
    while ([math]::Abs($dx) -gt 40 -or [math]::Abs($dz) -gt 40) {
        $sx = [math]::Max(-200, [math]::Min(200, $dx))
        $sz = [math]::Max(-200, [math]::Min(200, $dz))
        Ctl drag-at (320 + [int] ($sx / 2)) (180 + [int] ($sz / 2)) (320 - [int] ($sx / 2)) (180 - [int] ($sz / 2)) | Out-Null
        Ctl wait 5 | Out-Null
        $dx -= $sx
        $dz -= $sz
    }
    Ctl wait 20 | Out-Null
    Evidence-Shot $label
    Close-Screen
}
function Floor([int] $x, [int] $z) {
    Try-Cmd "fill $($x - 10) 99 $($z - 10) $($x + 10) 99 $($z + 10) minecraft:grass_block"
    Try-Cmd "fill $($x - 10) 100 $($z - 10) $($x + 10) 105 $($z + 10) minecraft:air"
    Cmd "tp @s $x 100 $z" | Out-Null
    Ctl wait 40 | Out-Null
}
# Every held site of `foundry debug sites` must be what /locate finds from the site itself, chunk for chunk.
function Check-Sites {
    Expect 'd every held site is what locate finds there', 'd the barbarian camp is held and matches locate'
    $lines = @((Cmd 'foundry debug sites').chat)
    $lines | ForEach-Object { Note $_ }
    $read = 0
    $bad = 0
    foreach ($set in 'empty_colony', 'amazon_camp', 'barbarian_camp', 'desert_camp', 'ship', 'settlement') {
        $line = @($lines | Where-Object { $_.StartsWith("${set}: ") })
        if ($line.Count -ne 1) { continue }
        $read++
        if ($line[0] -notmatch ' at (-?\d+) ~ (-?\d+) \(') {
            if ($set -eq 'barbarian_camp') { Note 'INCONCLUSIVE: no barbarian camp in reach, so the reported mismatch is not checked' }
            continue
        }
        $x = [int] $Matches[1]
        $z = [int] $Matches[2]
        $same = $false
        try {
            $reply = (Cmd "execute positioned $x 64 $z run locate structure #foundry_settlements:$set").chat -join ' '
            Note "$set ${x} ${z}: $reply"
            $same = $reply -match '\[(-?\d+), ~, (-?\d+)\]' -and [math]::Floor([int] $Matches[1] / 16) -eq [math]::Floor($x / 16) -and [math]::Floor([int] $Matches[2] / 16) -eq [math]::Floor($z / 16)
        } catch { Note "$set ${x} ${z}: $_" }
        if (-not $same) { $bad++ }
        if ($set -eq 'barbarian_camp') { $checks['d the barbarian camp is held and matches locate'] = $same }
    }
    $checks['d every held site is what locate finds there'] = $read -eq 6 -and $bad -eq 0 -and @($lines | Where-Object { $_ -match ' at -?\d+ ~ ' }).Count -gt 0
    , $lines
}
function Light-Fire([int] $x, [int] $z) {
    Cmd "tp @s $x 100 $($z - 3)" | Out-Null
    Cmd "setblock $x 100 $z minecraft:oak_planks" | Out-Null
    Ctl wait 10 | Out-Null
    Ctl look-at block $x 100 $z | Out-Null
    Ctl wait 5 | Out-Null
    Say 'foundry blaze ignite 0.5' | Out-Null
    Ctl wait 40 | Out-Null
}
# The whole log (`Ctl logs` gives only 100 lines); Foundry's own lines prove it is the one this run writes.
function Clean-Log([string] $name) {
    $text = @(Get-Content -LiteralPath "$env:APPDATA\sunrise\logs\latest.log")
    $bad = @($text | Where-Object { $_ -cmatch '/ERROR\]|panicked|minimap view' })
    $bad | Select-Object -First 10 | ForEach-Object { Note "log: $_" }
    $checks[$name] = @($text | Where-Object { $_ -match 'foundry' }).Count -gt 0 -and $bad.Count -eq 0
}

foreach ($c in 'gamerule spawn_mobs false', 'time set 1000', 'gamerule advance_time false', 'weather clear', 'difficulty peaceful', 'effect give @s minecraft:instant_health 1 4', 'gamemode creative') { Try-Cmd $c }
Floor 0 0

if ($want -eq 'off') {
    # Game 3: without Frontier the colony works, and nothing of the minimap is logged.
    Expect 'f the colony answers', 'f a fire burns and goes out', 'f no error, panic or minimap line in the full log'
    try {
        Say 'foundry found Plain' | Out-Null
        Ctl wait 100 | Out-Null
        $checks['f the colony answers'] = (Say 'foundry roster') -match 'Plain'
        Light-Fire 2 4
        $lit = (Say 'foundry fires') -match '2 100 4'
        Say 'foundry blaze out' | Out-Null
        Ctl wait 20 | Out-Null
        $left = Say 'foundry fires'
        $checks['f a fire burns and goes out'] = $lit -and $left -match 'Fires: \d+\.' -and $left -notmatch 'at 2 100 4:'
    } catch { Note "group f stopped: $_" }
    try { Check-Sites | Out-Null } catch { Note "group d stopped: $_" }
    try { Evidence-Shot 'map-f' } catch { Note "shot: $_" }
    try { Clean-Log 'f no error, panic or minimap line in the full log' } catch { Note "log: $_" }
} else {
    Expect 'a Home is founded and the world map opens', 'b the other colony is founded for another owner', 'b a fire burns in the other colony'
    try {
        Say 'foundry found Home' | Out-Null
        Ctl wait 60 | Out-Null
        Evidence-Shot 'map-a-mini'
        World-Map 'map-a-world'
        $checks['a Home is founded and the world map opens'] = (Say 'foundry roster') -match 'Home'
    } catch { Note "group a stopped: $_" }
    try {
        Cmd 'tp @s 320 120 0' | Out-Null
        Ctl wait 40 | Out-Null
        Floor 320 0
        $checks['b the other colony is founded for another owner'] = (Say 'foundry debug colony Other') -match 'for another owner'
        Ctl wait 60 | Out-Null
        Evidence-Shot 'map-b-mini'
        World-Map 'map-b-world'
        Light-Fire 322 4
        $checks['b a fire burns in the other colony'] = (Say 'foundry fires') -match '322 100 4'
        Evidence-Shot 'map-b-fire-mini'
        World-Map 'map-b-fire-world'
        Say 'foundry blaze out' | Out-Null
    } catch { Note "group b stopped: $_" }

    Expect 'c the fire is recorded', 'c blaze out leaves no fire', 'c a fire outside every claim is refused'
    try {
        Floor 0 0
        Light-Fire 2 4
        $checks['c the fire is recorded'] = (Say 'foundry fires') -match '2 100 4'
        Evidence-Shot 'map-c-mini'
        # From 40 blocks off: beside the fire the player's own arrow covers its F.
        Floor 40 1
        World-Map 'map-c-world'
        Say 'foundry blaze out' | Out-Null
        Ctl wait 60 | Out-Null
        # A normal world lights new lava fires at any time: what blaze out must remove is the fire lit here.
        $left = Say 'foundry fires'
        $checks['c blaze out leaves no fire'] = $checks['c the fire is recorded'] -and $left -match 'Fires: \d+\.' -and $left -notmatch 'at 2 100 4:'
        World-Map 'map-c-out'
        Cmd 'tp @s 160 120 1' | Out-Null
        Ctl wait 40 | Out-Null
        Floor 160 1
        Cmd 'setblock 160 100 4 minecraft:oak_planks' | Out-Null
        Ctl wait 10 | Out-Null
        Ctl look-at block 160 100 4 | Out-Null
        Ctl wait 5 | Out-Null
        $reply = Ctl command 'foundry blaze ignite 0.5' | ConvertFrom-Json
        Note "outside: $($reply.chat -join ' ')"
        $checks['c a fire outside every claim is refused'] = $reply.success -eq $false -and ($reply.chat -join ' ') -match "outside every colony's land"
        Cmd 'setblock 160 101 4 minecraft:fire' | Out-Null
        Ctl wait 40 | Out-Null
        World-Map 'map-c-outside'
        Say 'foundry fires' | Out-Null
        Try-Cmd 'fill 160 100 4 160 101 4 minecraft:air'
    } catch { Note "group c stopped: $_" }

    Expect 'd a site more than 96 blocks away is visited'
    try {
        Floor 0 0
        $sites = Check-Sites
        $near = @($sites | ForEach-Object { if ($_ -match ' at (-?\d+) ~ (-?\d+) \((\d+) blocks') { [pscustomobject] @{ x = [int] $Matches[1]; z = [int] $Matches[2]; away = [int] $Matches[3] } } } | Where-Object { $_.away -gt 96 } | Sort-Object away)[0]
        if (-not $near) { throw 'INCONCLUSIVE: no held site to visit' }
        World-Map 'map-d-before'
        Cmd "tp @s $($near.x) 150 $($near.z)" | Out-Null
        Try-Cmd 'effect give @s minecraft:slow_falling 600 0 true'
        Ctl wait 200 | Out-Null
        Evidence-Shot 'map-d-mini'
        World-Map 'map-d-world'
        $checks['d a site more than 96 blocks away is visited'] = $true
        Cmd 'tp @s 0 100 0' | Out-Null
        Ctl wait 40 | Out-Null
        World-Map 'map-d-after'
        Map-Toward 'map-d-after-site' $near.x $near.z
        # A normal world lights its own fires (lava): every F on the maps should be one of these.
        Say 'foundry fires' | Out-Null
    } catch { Note "group d stopped: $_" }

    Expect 'e Home survives Save and Quit and the settings page opens'
    try {
        Ctl pause | Out-Null
        Ctl click-button 'Save and Quit' | Out-Null
        Ctl wait-for screen title --timeout 120 | Out-Null
        Ctl open $world | Out-Null
        Ctl wait-for loaded --timeout 180 | Out-Null
        Ctl wait-ready 120 | Out-Null
        Cmd 'tp @s 0 100 0' | Out-Null
        Ctl wait 100 | Out-Null
        Evidence-Shot 'map-e-mini'
        World-Map 'map-e-world'
        if ($near) { Map-Toward 'map-e-site' $near.x $near.z }
        Say 'foundry fires' | Out-Null
        Cmd 'frontier settings' | Out-Null
        Ctl sleep 1 | Out-Null
        $open = (Screen-Name) -ne 'playing'
        Evidence-Shot 'map-e-settings'
        Close-Screen
        $checks['e Home survives Save and Quit and the settings page opens'] = $open -and (Say 'foundry roster') -match 'Home'
    } catch { Note "group e stopped: $_" }

    Expect 'g a booked raid is not under way yet', 'g the raid starts at nightfall', 'g the raid ends'
    try {
        Cmd 'tp @s 0 100 0' | Out-Null
        Ctl wait 100 | Out-Null
        Floor 0 0
        Say 'foundry recruit' | Out-Null
        Say 'foundry recruit' | Out-Null
        # A raid spawns against buildings: with none it stays booked and never starts.
        Say 'foundry build medievaloak.build1 -8 100 8 0' | Out-Null
        Say 'foundry debug complete' | Out-Null
        Try-Cmd 'difficulty normal'
        Say 'foundry debug raid tonight' | Out-Null
        $checks['g a booked raid is not under way yet'] = (Say 'foundry debug raid state') -match 'No raid is under way'
        World-Map 'map-g-before'
        Cmd 'time set 12900' | Out-Null
        Cmd 'gamerule advance_time true' | Out-Null
        foreach ($poll in 1..30) {
            Ctl wait 40 | Out-Null
            if (((Cmd 'foundry debug raid state').chat -join ' ') -match 'raiders') { break }
        }
        $checks['g the raid starts at nightfall'] = (Say 'foundry debug raid state') -match 'raiders'
        Say 'foundry raids status' | Out-Null
        Evidence-Shot 'map-g-mini'
        World-Map 'map-g-world'
        Say 'foundry raid end' | Out-Null
        Ctl wait 40 | Out-Null
        $checks['g the raid ends'] = $checks['g the raid starts at nightfall'] -and (Say 'foundry debug raid state') -match 'No raid is under way'
        Try-Cmd 'difficulty peaceful'
        Try-Cmd 'gamerule advance_time false'
        Try-Cmd 'time set 6000'
        Ctl wait 100 | Out-Null
        World-Map 'map-g-after'
    } catch { Note "group g stopped: $_" }

    Expect 'no panic, error or minimap line in the full log'
    try { Clean-Log 'no panic, error or minimap line in the full log' } catch { Note "log: $_" }
    Note 'Judge by eye: map-a (Home, 9x9 chunks), map-b (Other, discovered), map-b-fire (no F), map-c (one F at the fire, none in map-c-out and map-c-outside), map-d (no faction area before, then one, kept), map-e (areas back), map-g (R only in map-g-mini and map-g-world).'
}

foreach ($k in $checks.Keys) { Note ("FRONTIER55 $k " + $(if ($checks[$k]) { 'PASS' } else { 'FAIL' })) }
$ok = -not ($checks.Values -contains $false)
