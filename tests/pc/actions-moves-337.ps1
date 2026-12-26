# Colonists use the world like players (#337): crouching beside a drop, a ladder, a door, a button, a lever, a horse and
# a boat. Dot-sourced by actions-337.ps1 with FOUNDRY_PART=moves, in a fresh superflat world; every check reads the server.

$evidence = Join-Path $PSScriptRoot '../evidence/actions'
New-Item -ItemType Directory -Force $evidence | Out-Null
$checks = [ordered]@{}
$deadline = (Get-Date).AddSeconds(500)
$who = '@e[type=foundry_settlements:colonist,limit=1]'

function Try-Cmd([string] $c) { try { Cmd $c | Out-Null } catch { Note "setup: $_" } }
function Evidence-Shot([string] $label) { Shot $label; Copy-Item "$log.$label.png" "$evidence/$label.png" -Force }
function Passes([string] $c) { ((Ctl command $c | ConvertFrom-Json).chat -join ' ') -match 'Test passed' }
function Entity-Data([string] $entity, [string] $path) { (Ctl command "data get entity $entity $path" | ConvertFrom-Json).chat -join ' ' }
function At([string] $entity) {
    $text = Entity-Data $entity 'Pos'
    if ($text -notmatch '\[([-\d.E]+)d, ([-\d.E]+)d, ([-\d.E]+)d\]') { throw "No position: $text" }
    , @([double] $Matches[1], [double] $Matches[2], [double] $Matches[3])
}
function Tick-Now {
    $text = (Ctl command 'time query gametime' | ConvertFrom-Json).chat -join ' '
    if ($text -notmatch '(\d+)\D*$') { throw "No game time: $text" }
    [long] $Matches[1]
}
function Healthy { (Entity-Data $who 'Health') -match ':\s*20(\.0)?f' }
# Orders the colonist from one cell to another.
function Send([int[]] $from, [int[]] $to) {
    if ($from) {
        Cmd "tp $who $($from[0] + 0.5) $($from[1]) $($from[2] + 0.5)" | Out-Null
        Ctl wait 10 | Out-Null
    }
    Say "foundry move $name $($to -join ' ')" | Out-Null
}
# Watches until the colonist stands in `to` (or the limit); `each` sees every position on the way.
function Arrive([int[]] $to, [int] $seconds, [scriptblock] $each = {}) {
    $until = (Get-Date).AddSeconds($seconds)
    while ((Get-Date) -lt $until -and (Get-Date) -lt $deadline) {
        $p = At $who
        & $each $p
        if ([math]::Abs($p[0] - $to[0] - 0.5) -lt 1.2 -and [math]::Abs($p[2] - $to[2] - 0.5) -lt 1.2 -and [math]::Abs($p[1] - $to[1]) -lt 0.6) { return $true }
        Ctl wait 4 | Out-Null
    }
    $false
}
function Camera([double] $x, [int] $y, [double] $z, [int] $yaw, [int] $pitch) {
    Try-Cmd "setblock $([math]::Floor($x)) $($y - 1) $([math]::Floor($z)) minecraft:glass"
    Go $x $y $z $yaw $pitch
}
function Part([string] $label, [scriptblock] $body) {
    try { & $body } catch { Note "$label stopped: $_" }
}

foreach ($c in '1 crosses the narrow bridge', '1 goes slower on the bridge than on the platform', '1 nobody falls',
    '2 climbs the ladder', '2 climbs down unhurt', '3 opens the door and goes in', '3 the door is shut behind',
    '3 presses the button and gets through the iron door', '3 works the lever and gets through the iron door',
    '3 leaves a door that redstone holds open', '3 leaves an open gate open',
    '4 rides the horse', '4 gets down at the goal', '5 crosses the water by boat', '5 lands dry on the far shore') { $checks[$c] = $false }

foreach ($c in 'gamerule spawn_mobs false', 'gamerule advance_time false', 'time set 1000', 'weather clear', 'difficulty peaceful', 'gamemode creative') { Try-Cmd $c }
Cmd 'tp @s 0 101 0' | Out-Null
Ctl wait-ready | Out-Null
Ctl wait 40 | Out-Null
Cmd 'fill -24 99 -24 56 99 24 minecraft:stone' | Out-Null
# Two platforms far above the ground, joined by a bridge one block wide.
Try-Cmd 'fill -20 99 -44 -8 99 -32 minecraft:stone'
Try-Cmd 'fill -7 99 -38 7 99 -38 minecraft:stone'
Try-Cmd 'fill 8 99 -44 20 99 -32 minecraft:stone'
# A walkway to the west platform, so the colony hall stays reachable and the escape logic leaves the colonist alone.
Try-Cmd 'fill -18 99 -31 -16 99 -25 minecraft:stone'
Go 0.5 100 0.5 0 20
Say 'foundry found Moves' | Out-Null
if ((Say 'foundry recruit') -notmatch '(\w+) joined') { throw 'No recruit' }
$name = $Matches[1]
Say "foundry needs $name 100 100" | Out-Null

Part 'bridge' {
    # Close and side on: the crouch shows in the body, which a far picture of a stride does not tell apart.
    Camera 0.5 100 -41 0 22
    Send @(-17, 100, -38) @(16, 100, -38)
    $samples = [System.Collections.Generic.List[object]]::new()
    $shots = @{ crouched = $false; moved = $false; upright = $false; low = 1000.0 }
    $arrived = Arrive @(16, 100, -38) 90 {
        param($p)
        $samples.Add([pscustomobject]@{ x = $p[0]; t = Tick-Now })
        $shots.low = [math]::Min($shots.low, $p[1])
        if ($p[0] -gt -1.5 -and $p[0] -lt 1.5 -and -not $shots.crouched) { $shots.crouched = $true; Evidence-Shot 'm1-crouched' }
        if ($p[0] -gt 3 -and -not $shots.moved) { $shots.moved = $true; Camera 13.5 100 -41 0 22 }
        if ($p[0] -gt 11.2 -and -not $shots.upright) { $shots.upright = $true; Evidence-Shot 'm1-upright' }
    }
    # Blocks per tick between samples lying wholly in a stretch.
    function Pace([double] $from, [double] $to) {
        $d = 0.0; $t = 0
        for ($i = 1; $i -lt $samples.Count; $i++) {
            $a = $samples[$i - 1]; $b = $samples[$i]
            if ($a.x -ge $from -and $b.x -le $to) { $d += $b.x - $a.x; $t += $b.t - $a.t }
        }
        if ($t) { $d / $t } else { 0.0 }
    }
    $wide = Pace -15.5 -10; $narrow = Pace -5 5
    Note ("bridge: platform {0:N3} blocks/tick, bridge {1:N3}, lowest y {2}" -f $wide, $narrow, $shots.low)
    $checks['1 crosses the narrow bridge'] = $arrived
    $checks['1 goes slower on the bridge than on the platform'] = $narrow -gt 0 -and $narrow -lt 0.6 * $wide
    $checks['1 nobody falls'] = $arrived -and $shots.low -gt 99.9 -and (Healthy)
}

Part 'ladder' {
    Cmd 'fill 10 100 14 10 104 14 minecraft:stone' | Out-Null
    Cmd 'fill 10 105 13 12 105 15 minecraft:stone' | Out-Null
    Cmd 'fill 9 100 14 9 105 14 minecraft:ladder[facing=west]' | Out-Null
    Camera 4.5 103 9.5 -45 0
    Send @(5, 100, 14) @(11, 106, 14)
    $seen = @{ mid = $false }
    $up = Arrive @(11, 106, 14) 45 { param($p) if ($p[1] -gt 103 -and $p[1] -lt 104.8 -and -not $seen.mid) { $seen.mid = $true; Evidence-Shot 'm2-climbing' } }
    Evidence-Shot 'm2-top'
    $checks['2 climbs the ladder'] = $up -and $seen.mid
    Say "foundry move $name 5 100 14" | Out-Null
    $down = $up -and (Arrive @(5, 100, 14) 45)
    $checks['2 climbs down unhurt'] = $down -and (Healthy)
}

# A shut 3x3 room with its door in the north wall.
function Room([int] $x, [string] $door) {
    Cmd "fill $($x - 2) 99 8 $($x + 2) 103 12 minecraft:stone hollow" | Out-Null
    Cmd "setblock $x 100 8 minecraft:$door[half=lower,facing=south]" | Out-Null
    Cmd "setblock $x 101 8 minecraft:$door[half=upper,facing=south]" | Out-Null
}
# Sends the colonist in from outside and says whether the door was seen open on the way.
function Enter([int] $x, [string] $door, [string] $label) {
    $seen = @{ open = $false }
    Camera ($x - 3.5) 102 3.5 -38 22
    Send @($x, 100, 4) @($x, 100, 10)
    $in = Arrive @($x, 100, 10) 45 { param($p) if (-not $seen.open -and (Passes "execute if block $x 100 8 minecraft:$door[open=true]")) { $seen.open = $true; Evidence-Shot "$label-open" } }
    Ctl wait 60 | Out-Null
    $states = foreach ($y in 100, 101) { foreach ($o in 'true', 'false') { "y$y open=$o $(Passes "execute if block $x $y 8 minecraft:$door[open=$o]")" } }
    Note "$label door after: $($states -join ', ')"
    Evidence-Shot "$label-after"
    [pscustomobject]@{ in = $in; open = $seen.open }
}

Part 'door' {
    Room -14 'oak_door'
    $r = Enter -14 'oak_door' 'm3-door'
    $checks['3 opens the door and goes in'] = $r.in -and $r.open
    $checks['3 the door is shut behind'] = $r.open -and (Passes 'execute if block -14 100 8 minecraft:oak_door[open=false]')
}
Part 'button' {
    Room -7 'iron_door'
    Cmd 'setblock -6 101 7 minecraft:stone_button[face=wall,facing=north]' | Out-Null
    $r = Enter -7 'iron_door' 'm3-button'
    $checks['3 presses the button and gets through the iron door'] = $r.in -and $r.open
}
Part 'lever' {
    Room 0 'iron_door'
    Cmd 'setblock 1 101 7 minecraft:lever[face=wall,facing=north]' | Out-Null
    $r = Enter 0 'iron_door' 'm3-lever'
    $on = Passes 'execute if block 1 101 7 minecraft:lever[powered=true]'
    Note "lever on after: $on"
    $checks['3 works the lever and gets through the iron door'] = $r.in -and $r.open
}

Part 'held' {
    Room 7 'oak_door'
    Cmd 'setblock 8 100 8 minecraft:redstone_block' | Out-Null
    $lit = Passes 'execute if block 7 100 8 minecraft:oak_door[open=true,powered=true]'
    $r = Enter 7 'oak_door' 'm3-held'
    Note "held door lit before: $lit"
    $checks['3 leaves a door that redstone holds open'] = $lit -and $r.in -and (Passes 'execute if block 7 100 8 minecraft:oak_door[open=true]')
}
Part 'gate' {
    # A gate somebody left open, in the wall of the same room.
    Cmd 'fill 12 99 8 16 103 12 minecraft:stone hollow' | Out-Null
    Cmd 'setblock 14 101 8 minecraft:air' | Out-Null
    Cmd 'setblock 14 100 8 minecraft:oak_fence_gate[facing=south,open=true]' | Out-Null
    $r = Enter 14 'oak_fence_gate' 'm3-gate'
    $checks['3 leaves an open gate open'] = $r.in -and (Passes 'execute if block 14 100 8 minecraft:oak_fence_gate[open=true]')
}

Part 'horse' {
    Say 'foundry config horse_riding false' | Out-Null
    Say 'foundry config vehicle_riding false' | Out-Null
    Cmd 'summon minecraft:horse -12.5 100 -9.5 {Tags:[fs337]}' | Out-Null
    $horse = '@e[type=minecraft:horse,tag=fs337,limit=1]'
    Cmd "item replace entity $horse saddle with minecraft:saddle" | Out-Null
    Cmd 'tp @s -12 101 -12' | Out-Null
    Say 'foundry animal tame' | Out-Null
    Camera 16.5 106 -20.5 0 30
    Send @(-18, 100, -10) @(48, 100, -10)
    # On only now: at the tp the last door order still ran, and a ride for it would cool down the next for 60 s.
    Say 'foundry config horse_riding true' | Out-Null
    $ride = @{ on = $false }
    $there = Arrive @(48, 100, -10) 60 {
        param($p)
        if (-not $ride.on -and (Entity-Data $horse 'Passengers[0].id') -match 'foundry_settlements:colonist') { $ride.on = $true }
        if ($ride.on -and -not $ride.shot -and $p[0] -gt 8) { $ride.shot = $true; Evidence-Shot 'm4-riding' }
    }
    Ctl wait 40 | Out-Null
    Camera 44.5 104 -16.5 -20 30
    Evidence-Shot 'm4-arrived'
    $checks['4 rides the horse'] = $ride.on -and $ride.shot
    $checks['4 gets down at the goal'] = $ride.on -and $there -and (Entity-Data $horse 'Passengers[0].id') -notmatch 'colonist' -and (Healthy)
    Try-Cmd "kill $horse"
}

Part 'boat' {
    Cmd 'fill 20 98 -24 27 98 24 minecraft:stone' | Out-Null
    Cmd 'fill 20 99 -24 27 99 24 minecraft:water' | Out-Null
    Say 'foundry config vehicle_riding false' | Out-Null
    Cmd 'summon minecraft:oak_boat 20.8 100 0.5 {Tags:[fs337boat]}' | Out-Null
    $boat = '@e[type=minecraft:oak_boat,tag=fs337boat,limit=1]'
    Camera 23.5 105 -9.5 0 30
    Send @(8, 100, 0) @(44, 100, 0)
    # On only now: at the tp the horse order still ran, and a boat trip for it puts the next plan on a 10 s cooldown.
    Say 'foundry config vehicle_riding true' | Out-Null
    $sail = @{ on = $false; shot = $false }
    $there = Arrive @(44, 100, 0) 90 {
        param($p)
        if (-not $sail.on -and (Entity-Data $boat 'Passengers[0].id') -match 'foundry_settlements:colonist') { $sail.on = $true }
        if ($sail.on -and -not $sail.shot -and $p[0] -gt 22) { $sail.shot = $true; Evidence-Shot 'm5-sailing' }
    }
    Camera 33.5 104 -7.5 0 30
    Evidence-Shot 'm5-landed'
    $checks['5 crosses the water by boat'] = $sail.on -and $sail.shot
    $checks['5 lands dry on the far shore'] = $sail.on -and $there -and (Healthy)
}

foreach ($k in $checks.Keys) { Note ("MOVES337 $k " + $(if ($checks[$k]) { 'PASS' } else { 'FAIL' })) }
$ok = -not ($checks.Values -contains $false)
