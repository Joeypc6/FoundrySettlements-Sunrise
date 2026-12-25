# The lava flow with a fluid of its own (#463), dot-sourced by the maintainer's game driver in -Mode scenario.
# Fresh creative superflat world, English locale. The driver supplies $world.

$evidence = Join-Path $PSScriptRoot '../evidence/lava-463'
New-Item -ItemType Directory -Force $evidence | Out-Null
$checks = [ordered]@{}
# A check that never ran is a failed one.
foreach ($k in 'no lava before the warning ends', 'first lava after the warning', 'one source every 250 ticks', 'the lava is there after a rejoin',
    'the lava burns a player', 'flood water puts a burning player out', 'the lava burns a mob', 'nothing burns over the thin edge',
    'a colonist walks round it', 'a colonist on the way walks round a new source', 'a colonist on the way is not burned by a spreading wall', 'it does not run into a hole', 'a torch beside it stays',
    'water beside it makes no stone', 'no event lava left', 'basalt where the sources were', 'the player lava stays',
    'away: not all sources at once', 'away: then one every 250 ticks', 'no disabled callback or error in the log') { $checks[$k] = $false }
$lava = 'foundry_settlements:event_lava'

function Try-Cmd([string] $c) { try { Cmd $c | Out-Null } catch { Note "setup: $_" } }
function Evidence-Shot([string] $label) { Shot $label; Copy-Item "$log.$label.png" "$evidence/$label.png" -Force }
function Is-Block([string] $pos, [string] $state) {
    try { ((Cmd "execute if block $pos $state").chat -join ' ') -match 'Test passed' } catch { $false }
}
function Camera([double] $x, [double] $y, [double] $z, [double] $yaw, [double] $pitch) {
    Try-Cmd "setblock $([math]::Floor($x)) $($y - 1) $([math]::Floor($z)) minecraft:barrier"
    Go $x $y $z $yaw $pitch
}
function Rejoin {
    Ctl pause | Out-Null
    Ctl click-button 'Save and Quit' | Out-Null
    Ctl wait-for screen title --timeout 120 | Out-Null
    Ctl open $world | Out-Null
    Ctl wait-for screen playing --timeout 120 | Out-Null
    Ctl wait-ready | Out-Null
    Ctl wait 100 | Out-Null
}
function Game-Time { [long] (Cmd 'time query gametime').result }
# Sprints `ticks` and no further, then lets the server run a moment.
function Pass-Ticks([int] $ticks) {
    $end = (Game-Time) + $ticks
    Try-Cmd "tick sprint $ticks"
    while ((Game-Time) -lt $end -and (Seconds-Left) -gt 60) { Ctl wait 40 | Out-Null }
    Try-Cmd 'tick sprint stop'
    Ctl wait 20 | Out-Null
}
# All event lava at ground height round the camp: sources and what ran from them.
function Lava-Cells {
    $read = Ctl blocks -52 100 -52 52 100 52 | ConvertFrom-Json
    @($read.blocks | Where-Object { $_[3] -match "^$lava(\[|$)" })
}
function Sources { @(Lava-Cells | Where-Object { $_[3] -match 'level=0\b' -or $_[3] -eq $lava }) }
function Colonist([string] $w) { "@e[type=foundry_settlements:colonist,name=$w,limit=1]" }
function Wounds([string] $w) { Say "foundry debug wound show $w" }
# Sends nobody: watches `$w` until near (x, z), gone or out of looks; says whether it got there and what touched it.
function Watch-Walk([string] $w, [double] $gx, [double] $gz) {
    $seen = @{ arrived = $false; stepped = $false; burned = $false; track = @() }
    foreach ($look in 1..60) {
        Ctl wait 10 | Out-Null
        try {
            $t = (Cmd "data get entity $(Colonist $w) Pos").chat -join ' '
            $fire = [int] (Cmd "data get entity $(Colonist $w) Fire").result
        } catch { $seen.track += 'gone'; break }
        if ($t -notmatch '\[(-?[\d.]+)d, (-?[\d.]+)d, (-?[\d.]+)d\]') { continue }
        $px = [double] $Matches[1]; $py = [double] $Matches[2]; $pz = [double] $Matches[3]
        $seen.track += ('{0:n1},{1:n1}{2}' -f $px, $pz, $(if ($fire -gt 0) { '*' }))
        if ($fire -gt 0) { $seen.burned = $true }
        if (Is-Block "$([math]::Floor($px)) $([math]::Floor($py)) $([math]::Floor($pz))" $lava) { $seen.stepped = $true }
        if ([math]::Abs($px - $gx) -lt 2 -and [math]::Abs($pz - $gz) -lt 2) { $seen.arrived = $true; break }
    }
    $seen.wounds = Wounds $w
    Note "$w track (* on fire): $($seen.track -join ' ')"
    Note "$w arrived $($seen.arrived), stepped in $($seen.stepped), burned $($seen.burned); $($seen.wounds)"
    $seen
}
function Unhurt($seen) { $seen.arrived -and -not $seen.stepped -and -not $seen.burned -and $seen.wounds -match 'marks -;' }
function Health { try { [double] ((Cmd 'data get entity @s Health').chat -join ' ' -replace '.*data: ', '' -replace 'f', '') } catch { -1 } }

foreach ($c in 'gamerule spawn_mobs false', 'gamerule advance_time false', 'gamerule advance_weather false', 'weather clear', 'time set 6000', 'difficulty peaceful', 'effect give @s minecraft:instant_health 1 4', 'gamemode creative', 'foundry config events_enabled false') { Try-Cmd $c }
Cmd 'tp @s 0 101 0' | Out-Null
Ctl wait 40 | Out-Null
foreach ($x in -64, -32, 0, 32) {
    Try-Cmd "fill $x 100 -56 $($x + 31) 100 56 minecraft:air"
    Try-Cmd "fill $x 99 -56 $($x + 31) 99 56 minecraft:stone"
    Try-Cmd "fill $x 98 -56 $($x + 31) 98 56 minecraft:stone"
    Try-Cmd "fillbiome $x 96 -56 $($x + 31) 104 56 minecraft:basalt_deltas"
}
Go 0.5 100 0.5 0 0
Say 'foundry found Volcano' | Out-Null
$names = @()
foreach ($i in 1..3) { $j = Say 'foundry recruit'; if ($j -match '(\w+) joined') { $names += $Matches[1] } }
foreach ($n in $names) { Say "foundry needs $n 100 100" | Out-Null }
# The player's own lava, in its own stone cup far from the flow.
Cmd 'fill -41 100 39 -39 100 41 minecraft:stone' | Out-Null
Cmd 'setblock -40 100 40 minecraft:lava' | Out-Null

Cmd 'gamemode spectator' | Out-Null
$fired = Game-Time
Note (Say 'foundry event fire lava_flow')
Pass-Ticks 1500
Rejoin
Note "ticks after the warning letter: $((Game-Time) - $fired)"
$checks['no lava before the warning ends'] = ((Game-Time) - $fired) -lt 2000 -and (Lava-Cells).Count -eq 0
Pass-Ticks ([math]::Max(1, 2150 - ((Game-Time) - $fired)))
Rejoin
$first = @(Sources)
Note "sources after the warning: $($first.Count) ($((Game-Time) - $fired) ticks)"
$checks['first lava after the warning'] = $first.Count -ge 1 -and $first.Count -le 2
$before = $first.Count
$from = Game-Time
Pass-Ticks 1000
Rejoin
$after = @(Sources).Count
$steps = [int] (((Game-Time) - $from) / 250)
Note "sources: $before, then $after after $((Game-Time) - $from) ticks ($steps steps)"
$checks['one source every 250 ticks'] = $after -gt $before -and ($after - $before) -le ($steps + 1)

# Save and rejoin half way.
$half = @(Sources).Count
Rejoin
$checks['the lava is there after a rejoin'] = $half -ge 1 -and @(Sources).Count -ge $half

$source = @(Sources)[0]
if (-not $source) { throw 'No lava source' }
$sx = [int] $source[0]; $sz = [int] $source[2]
Note "first source at $sx 100 $sz"
Go ($sx + 0.5) 110 ($sz + 8.5) 180 50
Evidence-Shot '10-running'
Go ($sx + 0.5) 99.4 ($sz + 0.5) 0 0
Ctl wait 20 | Out-Null
Evidence-Shot '15-inside'

# A player and a mob that touch it burn.
try {
    # No regeneration and no protection: health can only fall, and only damage makes it fall.
    Cmd 'gamerule natural_health_regeneration false' | Out-Null
    Cmd 'effect clear @s' | Out-Null
    # Out of the lava the picture was taken in, so the first reading is unhurt.
    Cmd 'tp @s 0.5 100 20.5' | Out-Null
    Cmd 'gamemode survival' | Out-Null
    $hp = Health
    Cmd "tp @s $($sx + 0.5) 100 $($sz + 0.5)" | Out-Null
    $seen = @()
    foreach ($s in 1..3) { Ctl wait 10 | Out-Null; $seen += Health }
    $burnt = $seen[-1]
    $fire = try { [int] (Cmd 'data get entity @s Fire').result } catch { -99 }
    Evidence-Shot '17-player-burning'
    Note "player health $hp -> $($seen -join ' -> '), fire $fire"
    $checks['the lava burns a player'] = $burnt -ge 0 -and $burnt -lt $hp -and $fire -gt 0
    # Still burning, into event flood water: it puts the fire out long before it would burn down.
    Cmd 'setblock -30 100 -30 foundry_settlements:flood_water' | Out-Null
    Cmd 'tp @s -29.5 100 -29.5' | Out-Null
    Ctl wait 10 | Out-Null
    $doused = try { [int] (Cmd 'data get entity @s Fire').result } catch { -99 }
    Note "fire ticks after wading into flood water: $doused"
    $checks['flood water puts a burning player out'] = $fire -gt 0 -and $doused -le 0
} catch { Note "player: $_" }
Try-Cmd 'gamemode creative'
Try-Cmd 'effect clear @s'
Try-Cmd 'effect give @s minecraft:instant_health 1 4'
Try-Cmd 'gamerule natural_health_regeneration true'
Try-Cmd "tp @s $($sx + 0.5) 110 $($sz + 8.5)"
Cmd "summon minecraft:cow $($sx + 0.5) 100 $($sz + 0.5) {Tags:[`"inlava`"],NoAI:1b}" | Out-Null
Ctl wait 60 | Out-Null
$cow = try { (Cmd 'data get entity @e[tag=inlava,limit=1] Health').chat -join ' ' } catch { 'dead' }
Note "cow in the lava: $cow"
$checks['the lava burns a mob'] = $cow -eq 'dead' -or ($cow -match '([\d.]+)f' -and [double] $Matches[1] -lt 10)
Try-Cmd 'kill @e[tag=inlava]'

# Over the thin edge there is nothing to burn: a cow held above its surface stays whole.
try {
    $thin = @(Lava-Cells | Where-Object { $_[3] -match 'level=(6|7)\b' })[0]
    if ($thin) {
        $tx = [int] $thin[0]; $tz = [int] $thin[2]
        Cmd "summon minecraft:cow $($tx + 0.5) 100.6 $($tz + 0.5) {Tags:[`"over`"],NoAI:1b,NoGravity:1b}" | Out-Null
        Ctl wait 60 | Out-Null
        $over = try { (Cmd 'data get entity @e[tag=over,limit=1] Health').chat -join ' ' } catch { 'dead' }
        Note "cow over the thin edge at $tx $tz ($($thin[3])): $over"
        $checks['nothing burns over the thin edge'] = $over -match '10\.0f'
        Try-Cmd 'kill @e[tag=over]'
    } else { Note 'no thin edge cell' }
} catch { Note "thin edge: $_" }

# A colonist sent to the far side walks round it.
try {
    $cells = @(Lava-Cells)
    $xs = $cells | ForEach-Object { $_[0] } | Measure-Object -Minimum -Maximum
    $zs = $cells | ForEach-Object { $_[2] } | Measure-Object -Minimum -Maximum
    $west = [int] $xs.Minimum - 3; $east = [int] $xs.Maximum + 3; $mid = [int] (($zs.Minimum + $zs.Maximum) / 2)
    $who = $names[0]
    Cmd "tp $(Colonist $who) $($west + 0.5) 100 $($mid + 0.5)" | Out-Null
    Ctl wait 10 | Out-Null
    Note "move $who from $west to $east at z $mid`: $(Say "foundry move $who $east 100 $mid")"
    $checks['a colonist walks round it'] = Unhurt (Watch-Walk $who ($east + 0.5) ($mid + 0.5))
} catch { Note "colonist: $_" }

# Lava that comes onto the way of one already walking, 8 blocks ahead of them: first one source, as the event pours
# them, then a whole wall of sources.
foreach ($case in @(@($names[1], 30, 0, 'a colonist on the way walks round a new source'),
        @($names[2], 30, 3, 'a colonist on the way is not burned by a spreading wall'))) {
    $who, $row, $half, $check = $case
    try {
        Cmd "tp $(Colonist $who) -40.5 100 $($row + 0.5)" | Out-Null
        Ctl wait 10 | Out-Null
        Say "foundry move $who 10 100 $row" | Out-Null
        $px = -40.5
        foreach ($i in 1..40) {
            if ((Cmd "data get entity $(Colonist $who) Pos").chat -join ' ' -match '\[(-?[\d.]+)d,') { $px = [double] $Matches[1] }
            if ($px -gt -38) { break }
            Ctl wait 2 | Out-Null
        }
        $at = [int] [math]::Floor($px) + 8
        Cmd "fill $at 100 $($row - $half) $at 100 $($row + $half) $lava" | Out-Null
        Note "$who walking east at x $px when lava stood at x $at, z $($row - $half)..$($row + $half)"
        $checks[$check] = Unhurt (Watch-Walk $who 10.5 ($row + 0.5))
        # Gone before the next one walks here.
        Cmd "fill $($at - 4) 100 $($row - 7) $($at + 4) 100 $($row + 7) minecraft:air" | Out-Null
    } catch { Note "$check`: $_" }
}

# A hole beside it stays empty, a torch beside it stays, water beside it turns nothing to stone.
try {
    $edge = @(Lava-Cells | Where-Object { $p = $_; (Is-Block "$($p[0] + 1) 100 $($p[2])" 'minecraft:air') })[0]
    $ex = [int] $edge[0] + 1; $ez = [int] $edge[2]
    Cmd "setblock $ex 99 $ez minecraft:air" | Out-Null
    $north = @(Lava-Cells | Where-Object { Is-Block "$($_[0]) 100 $($_[2] - 1)" 'minecraft:air' })[0]
    Cmd "setblock $($north[0]) 100 $($north[2] - 1) minecraft:torch" | Out-Null
    $south = @(Lava-Cells | Where-Object { Is-Block "$($_[0]) 100 $($_[2] + 1)" 'minecraft:air' })[-1]
    Cmd "setblock $($south[0]) 100 $($south[2] + 1) minecraft:water" | Out-Null
    Ctl wait 200 | Out-Null
    $checks['it does not run into a hole'] = -not (Is-Block "$ex 99 $ez" $lava)
    $checks['a torch beside it stays'] = Is-Block "$($north[0]) 100 $($north[2] - 1)" 'minecraft:torch'
    Rejoin
    $turned = (Ctl blocks -52 99 -52 52 100 52 | ConvertFrom-Json).counts
    Note "cobblestone $($turned.'minecraft:cobblestone'), obsidian $($turned.'minecraft:obsidian')"
    $checks['water beside it makes no stone'] = -not $turned.'minecraft:cobblestone' -and -not $turned.'minecraft:obsidian'
} catch { Note "edges: $_" }

# Past the end: basalt where the sources were, no lava left, the player's own lava still there.
Pass-Ticks 14000
Rejoin
$end = (Ctl blocks -52 100 -52 52 100 52 | ConvertFrom-Json).counts
Note "after the end: event lava $($end.$lava), basalt $($end.'minecraft:basalt'), lava $($end.'minecraft:lava') ($((Game-Time) - $fired) ticks)"
$checks['no event lava left'] = -not $end.$lava
$checks['basalt where the sources were'] = [int] $end.'minecraft:basalt' -ge 4 -and (Is-Block "$sx 100 $sz" 'minecraft:basalt')
$checks['the player lava stays'] = Is-Block '-40 100 40' 'minecraft:lava'
Cmd 'gamemode spectator' | Out-Null
Go ($sx + 0.5) 110 ($sz + 8.5) 180 50
Evidence-Shot '30-cooled'

# Away while the sources fall due (#463): they still come one every 250 ticks, not all at once.
try {
    $fired2 = Game-Time
    function Rumbles { @(Get-Content "$env:APPDATA\sunrise\logs\latest.log" | Where-Object { $_ -match '\[CHAT\].*ground is rumbling' }).Count }
    $heard = Rumbles
    Note (Say 'foundry event fire lava_flow')
    # The flow is planned at the next pass, which needs the colony loaded: leave only after its letter.
    foreach ($i in 1..30) { if ((Rumbles) -gt $heard) { break }; Ctl wait 20 | Out-Null }
    Note "second flow announced: $((Rumbles) -gt $heard)"
    Cmd 'tp @s 600 110 600' | Out-Null
    Ctl wait 60 | Out-Null
    $near = Is-Block '0 99 0' 'minecraft:stone'
    Pass-Ticks ([math]::Max(1, 8200 - ((Game-Time) - $fired2)))
    Cmd "tp @s $($sx + 0.5) 110 $($sz + 8.5)" | Out-Null
    $back = Game-Time
    Rejoin
    $at0 = @(Sources).Count
    $t0 = Game-Time
    Pass-Ticks 1000
    Rejoin
    $at1 = @(Sources).Count
    $t1 = Game-Time
    Note "away: colony loaded from far off $near; came back after $($back - $fired2) ticks; sources $at0 at +$($t0 - $back), $at1 at +$($t1 - $back)"
    # Poured at once while away, or all on return, there would be no rise left to see.
    $checks['away: not all sources at once'] = -not $near -and $at0 -le (1 + [math]::Floor(($t0 - $back) / 250))
    $checks['away: then one every 250 ticks'] = $at1 -gt $at0 -and ($at1 - $at0) -le (1 + [math]::Floor(($t1 - $t0) / 250))
} catch { Note "away: $_" }

$bad = @(Get-Content "$env:APPDATA\sunrise\logs\latest.log" | Where-Object { $_ -match '(?i)callback.*(disabled|failed|panic)|disabled.*callback|panicked|/ERROR\].*foundry' })
$bad | Select-Object -First 8 | ForEach-Object { Note "log: $_" }
$checks['no disabled callback or error in the log'] = $bad.Count -eq 0
foreach ($k in $checks.Keys) { Note ("LAVA $k " + $(if ($checks[$k]) { 'PASS' } else { 'FAIL' })) }
$ok = -not ($checks.Values -contains $false)
