# Hands (#582) and legs (#583) proof, dot-sourced by the maintainer's game driver in -Mode scenario, in a fresh
# superflat scratch world with an English locale. The limp, the hop, the crawl and a sword held in the left hand
# are checked by eye on the screenshots; everything else prints PASS or FAIL.

$evidence = Join-Path $PSScriptRoot '../evidence/legs-hands'
New-Item -ItemType Directory -Force $evidence | Out-Null
$checks = [ordered]@{}

function Try-Cmd([string] $c) { try { Cmd $c | Out-Null } catch { Note "setup: $_" } }
function Evidence-Shot([string] $label) { Shot $label; Copy-Item "$log.$label.png" "$evidence/$label.png" -Force }
# A colonist who is down or crawling carries that word in its name, so it is selected by a tag set while it stood.
function Sel([string] $n) { "@e[tag=fs_$n,limit=1]" }
function Add-Tag([string] $n) { Cmd "tag @e[type=foundry_settlements:colonist,name=$n,limit=1] add fs_$n" | Out-Null }
function Pos-Of([string] $n) {
    $text = (Cmd "data get entity $(Sel $n) Pos").chat -join ' '
    if ($text -notmatch '\[(-?[\d.E-]+)d, (-?[\d.E-]+)d, (-?[\d.E-]+)d\]') { throw "No position for ${n}: $text" }
    , @([double] $Matches[1], [double] $Matches[2], [double] $Matches[3])
}
function Game-Tick { if (((Cmd 'time query gametime').chat -join ' ') -match '(\d+)') { [long] $Matches[1] } else { 0 } }
# `execute if` answers with a failure when nothing matches.
function Dropped([string] $item) {
    try { $text = (Cmd "execute if entity @e[type=minecraft:item,nbt={Item:{id:`"minecraft:$item`"}}]").chat -join ' ' } catch {
        if ("$_" -notmatch 'Test failed') { throw }
        return 0
    }
    if ($text -notmatch '(?i)count:\s*(\d+)') { throw "No count in: $text" }
    [int] $Matches[1]
}
function Recruit {
    if ((Say 'foundry recruit') -notmatch '(\w+) joined') { throw 'No recruit' }
    $n = $Matches[1]
    Add-Tag $n
    $n
}
function Fed([string] $n) { Say "foundry needs $n 100 100" | Out-Null }
function Arm-Up([string] $n, [string] $main) {
    Try-Cmd "item replace entity $(Sel $n) weapon.mainhand with minecraft:$main"
    Try-Cmd "item replace entity $(Sel $n) weapon.offhand with minecraft:shield"
}
# Ticks until `done` accepts the position, or -1.
function Wait-Pos([string] $n, [scriptblock] $done, [int] $limit) {
    $start = Game-Tick
    while ((Game-Tick) - $start -lt $limit) {
        if (& $done (Pos-Of $n)) { return (Game-Tick) - $start }
        Ctl wait 10 | Out-Null
    }
    -1
}
# Blocks a tick while running at a zombie that stands still.
function Charge-Speed([string] $n, [string] $label) {
    Try-Cmd 'kill @e[type=minecraft:zombie]'
    Cmd "tp $(Sel $n) -10 100 -10" | Out-Null
    Fed $n
    Ctl wait 10 | Out-Null
    Cmd 'summon minecraft:zombie 4 100 -10 {NoAI:1b,PersistenceRequired:1b,Invulnerable:1b}' | Out-Null
    Ctl wait 20 | Out-Null
    $a = Pos-Of $n; $t = Game-Tick
    Ctl wait 30 | Out-Null
    $b = Pos-Of $n
    $speed = [math]::Sqrt([math]::Pow($b[0] - $a[0], 2) + [math]::Pow($b[2] - $a[2], 2)) / [math]::Max(1, (Game-Tick) - $t)
    Note ("charge $label speed={0:F4} from {1:F1} {2:F1} to {3:F1} {4:F1}" -f $speed, $a[0], $a[2], $b[0], $b[2])
    Try-Cmd 'kill @e[type=minecraft:zombie]'
    $speed
}
# The fastest blocks a tick over any 20 ticks or more while fleeing a zombie that stands still. One short step reads
# far too fast, as the position and the clock are asked for one after the other.
function Flee-Speed([string] $n, [string] $label) {
    Try-Cmd 'kill @e[type=minecraft:zombie]'
    Cmd "tp $(Sel $n) -4 100 -10" | Out-Null
    Fed $n
    Ctl wait 10 | Out-Null
    Cmd 'summon minecraft:zombie -6 100 -10 {NoAI:1b,PersistenceRequired:1b,Invulnerable:1b}' | Out-Null
    $seen = @()
    foreach ($i in 1..16) {
        $p = Pos-Of $n; $seen += , @($p[0], $p[2], (Game-Tick))
        Ctl wait 4 | Out-Null
    }
    $speed = 0.0
    foreach ($a in $seen) {
        foreach ($b in $seen) {
            $dt = $b[2] - $a[2]
            if ($dt -ge 20) { $speed = [math]::Max($speed, [math]::Sqrt([math]::Pow($b[0] - $a[0], 2) + [math]::Pow($b[1] - $a[1], 2)) / $dt) }
        }
    }
    Note ("flee $label fastest={0:F4}, ended at {1:F1} {2:F1}" -f $speed, $seen[-1][0], $seen[-1][1])
    Try-Cmd 'kill @e[type=minecraft:zombie]'
    $speed
}
# A downed colonist takes no move order: a monster at its side is what makes it crawl. Two pictures on the way.
function Crawl-Speed([string] $n) {
    Try-Cmd 'kill @e[type=minecraft:zombie]'
    Cmd "tp $(Sel $n) -6 100 6" | Out-Null
    Fed $n
    Go -3.5 101 10.5 180 20
    Cmd 'summon minecraft:zombie -7.5 100 6 {NoAI:1b,PersistenceRequired:1b,Invulnerable:1b}' | Out-Null
    Ctl wait 30 | Out-Null
    $a = Pos-Of $n; $t = Game-Tick
    Evidence-Shot '22-crawl-a'
    Ctl wait 40 | Out-Null
    $b = Pos-Of $n
    $speed = [math]::Sqrt([math]::Pow($b[0] - $a[0], 2) + [math]::Pow($b[2] - $a[2], 2)) / [math]::Max(1, (Game-Tick) - $t)
    Note ("crawl speed={0:F4} from {1:F1} {2:F1} to {3:F1} {4:F1}" -f $speed, $a[0], $a[2], $b[0], $b[2])
    Note "crawler: $((Cmd "data get entity $(Sel $n) CustomName").chat -join ' ')"
    Evidence-Shot '22-crawl-b'
    Try-Cmd 'kill @e[type=minecraft:zombie]'
    $speed
}
# Blocks a tick on an ordinary move order.
function Walk-Speed([string] $n, [string] $label) {
    Fed $n
    Cmd "tp $(Sel $n) -10 100 12" | Out-Null
    Say "foundry move $n 8 100 12" | Out-Null
    Ctl wait 10 | Out-Null
    $a = Pos-Of $n; $t = Game-Tick
    Ctl wait 30 | Out-Null
    $b = Pos-Of $n
    $speed = [math]::Abs($b[0] - $a[0]) / [math]::Max(1, (Game-Tick) - $t)
    Note ("walk $label speed={0:F4}" -f $speed)
    Say "foundry release $n" | Out-Null
    $speed
}
# Walks past the camera and takes two pictures of the gait.
function Gait-Shots([string] $n, [string] $label) {
    Fed $n
    Cmd "tp $(Sel $n) -6 100 6" | Out-Null
    Ctl wait 10 | Out-Null
    Say "foundry move $n 6 100 6" | Out-Null
    Go 0.5 101 10.5 180 15
    Ctl wait 25 | Out-Null
    Evidence-Shot "$label-a"
    Ctl wait 7 | Out-Null
    Evidence-Shot "$label-b"
    Say "foundry release $n" | Out-Null
}

# A healthy colonist walks beside the hurt one; the game is held for each moment and pictured from the side and from behind.
function Walk-Frames([string] $well, [string] $hurt, [string] $label) {
    Fed $well
    Fed $hurt
    Cmd "tp $(Sel $well) -11 100 4" | Out-Null
    Cmd "tp $(Sel $hurt) -8 100 7" | Out-Null
    Go -6 100 13 180 10
    Say "foundry move $well 12 100 4" | Out-Null
    Say "foundry move $hurt 12 100 7" | Out-Null
    Ctl wait 10 | Out-Null
    foreach ($frame in 1..3) {
        Ctl wait 7 | Out-Null
        Cmd 'tick freeze' | Out-Null
        $w = Pos-Of $well; $h = Pos-Of $hurt
        Go (($w[0] + $h[0]) / 2) 100 13 180 10
        Evidence-Shot "4-$label-$frame-side"
        Go ([math]::Min($w[0], $h[0]) - 5) 100 5.5 -90 10
        Evidence-Shot "4-$label-$frame-behind"
        Cmd 'tick unfreeze' | Out-Null
    }
    Say "foundry release $well" | Out-Null
    Say "foundry release $hurt" | Out-Null
}

foreach ($c in 'gamerule spawn_mobs false', 'gamerule advance_time false', 'time set 1000', 'weather clear', 'difficulty easy', 'gamemode creative', 'effect give @s minecraft:instant_health 1 4') { Try-Cmd $c }
Cmd 'tp @s 0 101 0' | Out-Null
Ctl wait 40 | Out-Null
Try-Cmd 'fill -24 96 -14 14 99 14 minecraft:stone'
Try-Cmd 'fill -24 100 -14 14 104 14 minecraft:air'
Go 0.5 100 0.5 0 15
Say 'foundry found Limbs' | Out-Null
Say 'foundry learn outpost' | Out-Null
Cmd 'effect give @s minecraft:resistance 600 4 true' | Out-Null

# LEGS_PART=walk: only the look of the limp and the hop.
if ($env:LEGS_PART -eq 'walk') {
    $well = Recruit
    $hurt = Recruit
    Say "foundry body hit $hurt stab 18 left_leg" | Out-Null
    Walk-Frames $well $hurt 'limp'
    Say "foundry body set $hurt left_leg missing" | Out-Null
    Walk-Frames $well $hurt 'hop'
    $ok = $true
    return
}

# 1. Hands: a full pack, so what a broken arm drops lies on the ground. Nobody else is there to pick it up.
$b = Recruit
Fed $b
Cmd 'gamemode spectator' | Out-Null
Say "foundry debug fillpack $b" | Out-Null
Arm-Up $b 'bow'
Say "foundry body set $b left_arm missing" | Out-Null
Ctl wait 30 | Out-Null
$pack = Say "foundry debug pack $b"
Note $pack
Note "on the ground: bow $(Dropped 'bow'), shield $(Dropped 'shield')"
$checks['full pack: bow and shield lie on the ground once'] = (Dropped 'bow') -eq 1 -and (Dropped 'shield') -eq 1
$checks['full pack: none of them left on the colonist'] = $pack -match 'main - off -' -and $pack -notmatch 'minecraft:(bow|shield)='
Try-Cmd 'kill @e[type=minecraft:item]'
Cmd 'gamemode creative' | Out-Null

# 2. Hands: the same with room in the pack.
$a = Recruit
Fed $a
Arm-Up $a 'bow'
Say "foundry body set $a left_arm missing" | Out-Null
Ctl wait 30 | Out-Null
$pack = Say "foundry debug pack $a"
Note $pack
$checks['room in the pack: bow and shield go into it once'] = $pack -match 'main - off -' -and $pack -match 'minecraft:bow=1\b' -and $pack -match 'minecraft:shield=1\b'
$checks['room in the pack: nothing on the ground'] = (Dropped 'bow') -eq 0 -and (Dropped 'shield') -eq 0

# 3. Hands: the main arm gone, a sword stays and is drawn in the left hand.
$c = Recruit
Fed $c
Try-Cmd "item replace entity $(Sel $c) weapon.mainhand with minecraft:iron_sword"
Say "foundry body set $c right_arm missing" | Out-Null
# Held still and turned to the camera, which stands off the side of the arm that holds the sword.
Try-Cmd "data merge entity $(Sel $c) {NoAI:1b}"
Cmd "tp $(Sel $c) 0.5 100 3.5 180 0" | Out-Null
Go -1.2 100 1.2 -37 15
Ctl wait 10 | Out-Null
$pack = Say "foundry debug pack $c"
Note $pack
$checks['one hand keeps the sword'] = $pack -match 'main minecraft:iron_sword'
Evidence-Shot '10-sword-left-hand'
Try-Cmd "data merge entity $(Sel $c) {NoAI:0b}"
foreach ($n in $a, $b, $c) { Cmd "tp $(Sel $n) 10 100 12" | Out-Null; Say "foundry move $n 10 100 12" | Out-Null }

# 4. Legs: sprinting stops with a hurt leg and comes back when it heals.
$d = Recruit
$well = Charge-Speed $d 'healthy'
$sprint = $well
Say "foundry body hit $d stab 18 left_leg" | Out-Null
$hurt = Charge-Speed $d 'hurt leg'
Say "foundry body heal $d" | Out-Null
$healed = Charge-Speed $d 'healed'
$checks['a hurt leg does not sprint'] = $hurt -gt 0 -and $hurt -lt $well * 0.8
$checks['a healed leg sprints again'] = $healed -gt $hurt * 1.2

# Fleeing: with no arms a colonist runs from a zombie, and on a hurt leg it only walks.
$f = Recruit
Say "foundry body set $f left_arm missing" | Out-Null
Say "foundry body set $f right_arm missing" | Out-Null
$well = Flee-Speed $f 'healthy'
Say "foundry body hit $f stab 18 left_leg" | Out-Null
$hurt = Flee-Speed $f 'hurt leg'
$checks['a hurt leg does not sprint when fleeing'] = $hurt -gt 0 -and $hurt -lt [math]::Min($well, $sprint) * 0.8
Say "foundry body heal $f" | Out-Null
Cmd "tp $(Sel $f) 10 100 -12" | Out-Null

# 5. Legs: limp, hop, crawl (pictures).
Say "foundry body hit $d stab 18 left_leg" | Out-Null
Gait-Shots $d '20-limp'
Say "foundry body set $d left_leg missing" | Out-Null
Gait-Shots $d '21-hop'
Say "foundry body set $d right_leg missing" | Out-Null
$crawl = Crawl-Speed $d
Say "foundry body heal $d" | Out-Null
$walk = Walk-Speed $d 'healthy'
$checks['a crawl is much slower than a walk'] = $crawl -gt 0 -and $crawl -lt $walk * 0.6
Cmd "tp $(Sel $d) 10 100 12" | Out-Null

# 6. Water: a walled lane with a moat three blocks wide, one deep and then two deep.
Try-Cmd 'fill -13 100 -5 -13 102 1 minecraft:glass'
Try-Cmd 'fill 1 100 -5 1 102 1 minecraft:glass'
Try-Cmd 'fill -13 100 -5 1 102 -5 minecraft:glass'
Try-Cmd 'fill -13 100 1 1 102 1 minecraft:glass'
$e = Recruit
foreach ($depth in 1, 2) {
    Try-Cmd "fill -7 $(100 - $depth) -4 -5 99 0 minecraft:water"
    Fed $e
    Cmd "tp $(Sel $e) -10 100 -2" | Out-Null
    Ctl wait 10 | Out-Null
    # The camera hangs over the lane, so the colonist is pictured while in the water.
    Cmd 'gamemode spectator' | Out-Null
    Go -6 105 3 180 50
    Say "foundry move $e -2 100 -2" | Out-Null
    $start = Game-Tick
    $wet = Wait-Pos $e { param($p) $p[0] -gt -6.8 -and $p[0] -lt -4.5 } 600
    if ($wet -ge 0) { Evidence-Shot "30-moat-$depth" }
    $took = Wait-Pos $e { param($p) $p[0] -gt -3.5 -and $p[1] -gt 99.8 } 600
    if ($took -ge 0) { $took = (Game-Tick) - $start }
    Note "moat depth $depth crossed after $took ticks, at $((Pos-Of $e) -join ' ')"
    $checks["a healthy colonist crosses a moat $depth deep"] = $took -ge 0
    Say "foundry release $e" | Out-Null
    Cmd 'gamemode creative' | Out-Null
}

# A hurt colonist that falls in makes for a bank; a sound one dropped to the bottom gets its head out.
Say "foundry body set $e left_arm missing" | Out-Null
Say "foundry body set $e right_arm missing" | Out-Null
Say "foundry body set $e left_leg missing" | Out-Null
Cmd "tp $(Sel $e) -5.5 99 -2" | Out-Null
Say "foundry move $e -2 100 -2" | Out-Null
$took = Wait-Pos $e { param($p) ($p[0] -le -7 -or $p[0] -ge -4) -and $p[1] -gt 99.8 } 600
Note "hurt colonist out after $took ticks"
$checks['a hurt colonist that fell in gets back to a bank'] = $took -ge 0
Say "foundry body heal $e" | Out-Null
Try-Cmd 'fill -7 96 -4 -5 99 0 minecraft:water'
Cmd "tp $(Sel $e) -5.5 96 -2" | Out-Null
Say "foundry move $e -2 100 -2" | Out-Null
Ctl wait 300 | Out-Null
$air = (Cmd "data get entity $(Sel $e) Air").chat -join ' '
$health = (Cmd "data get entity $(Sel $e) Health").chat -join ' '
Note "after the deep drop: $air | $health | at $((Pos-Of $e) -join ' ')"
$checks['a colonist under water comes up before it drowns'] = $air -match 'data: (\d+)s' -and [int] $Matches[1] -gt 0 -and $health -match 'data: (1\d|20)(\.\d+)?f'

foreach ($k in $checks.Keys) { Note ("LIMBS $k " + $(if ($checks[$k]) { 'PASS' } else { 'FAIL' })) }
$ok = -not ($checks.Values -contains $false)
