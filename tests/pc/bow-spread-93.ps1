# Bow spread (#93): two colonists of one fixed skill (guard 5) shoot greatbows at once, one at a husk 8 blocks away,
# one at a husk 29 blocks away (the greatbow reaches 29.9; the short bow of recipe step 8 only 22.9). A hit is a drop
# in the husk's health, a miss is an arrow left stuck; each lane runs to 30 arrows. Flat world, op player.
# Expected from the rules (src/core/ranged.rs: the weapon's accuracy curve, then up to 5.6 degrees of spread at skill 5,
# simulated with vanilla arrow flight): 36 % of arrows hit at 8 blocks, 7 % at 29. The limits are about the 99 % range
# of 30 arrows round those. The first runs expected 63 % at 8: that gave an arrow 0.3 block of slack from the start, the
# engine gives none until its second tick. Those runs (40 to 43 % at 8, 0 of 60 at 29) showed that the two spread errors
# went together (fixed in ranged.rs aim_at); with them apart, hits at 29 happen.

$evidence = Join-Path $PSScriptRoot '../evidence/bow-spread-93'
New-Item -ItemType Directory -Force $evidence | Out-Null
function Try-Cmd([string] $c) { try { Cmd $c | Out-Null } catch { Note "setup: $_" } }
function Text([string] $c) { (Cmd $c).chat -join ' ' }
function Evidence-Shot([string] $label) { Shot $label; Copy-Item "$log.$label.png" "$evidence/$label.png" -Force }
function Count-Of([string] $selector) {
    try { $answer = Text "execute if entity $selector" } catch { if ("$_" -match 'Test failed') { return 0 }; throw }
    if ($answer -notmatch 'count: (\d+)') { throw "No count in: $answer" }
    [int] $Matches[1]
}
# What archer $who holds (the item and its profile) and where they stand: a command-given bow can be swapped away.
function Archer-Of([string] $who) {
    $self = "@e[type=foundry_settlements:colonist,name=$who,limit=1]"
    $hand = try { Text "data get entity $self equipment.mainhand" } catch { 'empty' }
    $item = [regex]::Match($hand, 'id: ?"([^"]+)"').Groups[1].Value
    $profile = [regex]::Match($hand, 'weapon_profile: ?"([^"]+)"').Groups[1].Value
    $at = [regex]::Match((Text "data get entity $self Pos"), '\[(-?[\d.]+)d, (-?[\d.]+)d, (-?[\d.]+)d\]')
    if (-not $at.Success) { throw "No position of $who" }
    @{ hand = "$item $profile".Trim(); x = [double] $at.Groups[1].Value; z = [double] $at.Groups[3].Value }
}
function Game-Time { try { Text 'time query gametime' } catch { 'time unknown' } }
function Health-Of([string] $tag) {
    $answer = Text "data get entity @e[tag=$tag,limit=1] Health"
    if ($answer -notmatch 'data: ([\d.]+)f') { throw "No health: $answer" }
    [double] $Matches[1]
}

foreach ($c in 'gamerule spawn_mobs false', 'time set 1000', 'gamerule advance_time false', 'weather clear', 'difficulty easy', 'effect give @s minecraft:resistance 600 4', 'gamemode creative') { Try-Cmd $c }
Cmd 'tp @s 0 101 20' | Out-Null
Ctl wait 40 | Out-Null
Try-Cmd 'fill -20 100 -8 40 107 48 minecraft:air'
Try-Cmd 'fill -20 108 -8 40 114 48 minecraft:air'
Cmd 'fill -20 99 -8 40 99 48 minecraft:grass_block' | Out-Null
Try-Cmd 'kill @e[type=minecraft:arrow]'

# The greatbow is the vanilla bow carrying the Foundry profile, as the recipe makes it.
$greatbow = 'minecraft:bow[minecraft:item_model="foundry_settlements:greatbow",minecraft:custom_data={foundry_settlements:{weapon_profile:"foundry_settlements:greatbow"}}]'

# A new camp watches 24 blocks each way round its hall (at x 0, z 20), so both husks stand inside that square.
$lanes = @(
    @{ name = 'near'; x = 0; z = 4; range = 8; tag = 't_near'; hits = 0; misses = 0; who = ''; hands = @{}; moved = 0.0 },
    @{ name = 'far'; x = -15; z = 36; range = 29; tag = 't_far'; hits = 0; misses = 0; who = ''; hands = @{}; moved = 0.0 })

function Summon-Husk($lane) {
    Cmd "summon minecraft:husk $($lane.x + $lane.range + 0.5) 100 $($lane.z + 0.5) {Tags:[`"$($lane.tag)`"],NoAI:1b,PersistenceRequired:1b,attributes:[{id:`"minecraft:max_health`",base:1024}],Health:1024f}" | Out-Null
}
# The mod gives a mob a body of its own: a few arrows kill it by bleeding or a vital part, whatever its health (run
# x-bow93-6). So each hit is followed by a fresh husk; the old one goes to the void.
function Fresh-Husk($lane) {
    Try-Cmd "tp @e[tag=$($lane.tag)] 0 -500 0"
    Try-Cmd "tag @e[tag=$($lane.tag)] remove $($lane.tag)"
    Summon-Husk $lane
}

# A backstory can rule Guard out (run x-bow93-2 drew a Temple Novice): such a recruit is stood still in a far corner.
# (A glass pen did not hold one: the mod frees a trapped colonist, who then walked through a lane, run x-bow93-12.)
function Join-Guard {
    foreach ($try in 1..6) {
        $joined = Say 'foundry recruit'
        if ($joined -notmatch '(\w+) joined') { throw "No recruit: $joined" }
        $who = $Matches[1]
        try { Say "foundry priority $who guard 1" | Out-Null } catch {
            if ("$_" -notmatch 'will never work as') { throw }
            Note "setup: $who cannot be a guard and waits in the corner"
            Cmd "tp @e[type=foundry_settlements:colonist,name=$who,limit=1] -18.5 100 -6.5" | Out-Null
            Cmd "data merge entity @e[type=foundry_settlements:colonist,name=$who,limit=1] {NoAI:1b}" | Out-Null
            continue
        }
        Say "foundry priority $who guard 0" | Out-Null
        return $who
    }
    throw 'No recruit can be a guard'
}

Go 0.5 100 20.5 0 0
Say 'foundry found BowTest' | Out-Null
# Husks count as animals the mod can knock out (run x-bow93-5): a knocked-out one is finished by hand, not shot.
Say 'foundry config animal_downed false' | Out-Null
foreach ($lane in $lanes) {
    $who = Join-Guard
    $lane.who = $who
    foreach ($work in 'haul', 'ranch', 'farm') { Say "foundry priority $who $work 0" | Out-Null }
    Say "foundry needs $who 100 100" | Out-Null
    Say "foundry skill set $who guard 5" | Out-Null
    Say "foundry skill set $who hunt 0" | Out-Null
}
foreach ($lane in $lanes) {
    $z = $lane.z
    Cmd "tp @e[type=foundry_settlements:colonist,name=$($lane.who),limit=1] $($lane.x + 0.5) 100 $($z + 0.5)" | Out-Null
    # Held on the mark: a free guard walked up to 38 blocks between shots (run x-bow93-7), so no distance was fixed.
    Cmd "data merge entity @e[type=foundry_settlements:colonist,name=$($lane.who),limit=1] {NoAI:1b}" | Out-Null
    # Arrows in the off hand, so the archer never walks to a store and the distance stays.
    Cmd "item replace entity @e[type=foundry_settlements:colonist,name=$($lane.who),limit=1] weapon.offhand with minecraft:arrow 64" | Out-Null
    Cmd "item replace entity @e[type=foundry_settlements:colonist,name=$($lane.who),limit=1] weapon.mainhand with $greatbow" | Out-Null
    # A wall close behind the husk catches what misses it.
    $wall = $lane.x + $lane.range + 4
    Cmd "fill $wall 100 $($z - 8) $wall 114 $($z + 8) minecraft:oak_planks" | Out-Null
    Summon-Husk $lane
    Say "foundry priority $($lane.who) guard 1" | Out-Null
}
$pictured = $false
$polls = 0
while ((Seconds-Left) -gt 45 -and @($lanes | Where-Object { $_.hits + $_.misses -lt 30 }).Count) {
    Ctl wait 40 | Out-Null
    $polls++
    foreach ($lane in $lanes) {
        # Thirty arrows a lane: what is shot after that is not counted.
        if ($lane.hits + $lane.misses -ge 30) { continue }
        if ($polls % 20 -eq 0) { Cmd "item replace entity @e[type=foundry_settlements:colonist,name=$($lane.who),limit=1] weapon.offhand with minecraft:arrow 64" | Out-Null }
        if ($polls % 5 -eq 1) {
            $now = Archer-Of $lane.who
            $off = [math]::Round([math]::Abs($now.x - $lane.x - 0.5) + [math]::Abs($now.z - $lane.z - 0.5), 1)
            if ($off -gt $lane.moved) { $lane.moved = $off }
            if (-not $lane.hands.ContainsKey($now.hand)) { Note "$($lane.name) archer holds '$($now.hand)', $off blocks from the mark, $(Game-Time)" }
            $lane.hands[$now.hand] = 1 + $lane.hands[$now.hand]
        }
        # A husk that is gone was killed outright by the arrow.
        $health = try { Health-Of $lane.tag } catch { if ("$_" -notmatch 'No entity was found') { throw }; 0.0 }
        if ($health -lt 1024) {
            $lane.hits++
            Note "$($lane.name) hit $($lane.hits): health 1024 -> $health, $(Game-Time)"
            Fresh-Husk $lane
        }
        $box = "x=-20,y=99,z=$($lane.z - 10),dx=60,dy=30,dz=20"
        $stuck = Count-Of "@e[type=minecraft:arrow,$box,nbt={inGround:1b}]"
        if ($stuck) {
            $lane.misses += $stuck
            Note "$($lane.name) miss $($lane.misses), $(Game-Time)"
            Cmd "kill @e[type=minecraft:arrow,$box,nbt={inGround:1b}]" | Out-Null
        }
    }
    if (-not $pictured -and ($lanes[1].hits + $lanes[1].misses) -ge 2) {
        $pictured = $true
        Go 0 112 20 -90 55
        Evidence-Shot 'look-lanes'
        Go 0.5 100 20.5 0 0
    }
}
Say 'foundry roster' | Out-Null
foreach ($lane in $lanes) {
    $shots = $lane.hits + $lane.misses
    Note "SPREAD93 $($lane.name) $($lane.range) blocks: $($lane.hits) hits of $shots arrows"
    Note "SPREAD93 $($lane.name) held: $(($lane.hands.GetEnumerator() | ForEach-Object { "'$($_.Key)' x$($_.Value)" }) -join ', '); furthest from the mark $($lane.moved)"
}
$near, $far = $lanes
# #93: the overlay draws no box for a lost limb (pictures 03 and 03a of run r-injuries-5 still showed them). The
# archer stands still, facing the camera, with both arms first and then without the left one.
Say "foundry priority $($near.who) guard 0" | Out-Null
Try-Cmd 'kill @e[type=minecraft:husk]'
Try-Cmd 'kill @e[type=minecraft:arrow]'
$archer = "@e[type=foundry_settlements:colonist,name=$($near.who),limit=1]"
Go 0.5 100 -5.5 0 15
Cmd "tp $archer 0.5 100 -2.5 180 0" | Out-Null
Say 'foundry debug hitboxes' | Out-Null
Ctl wait 60 | Out-Null
Evidence-Shot 'both-arms-outline'
Say "foundry body set $($near.who) left_arm missing" | Out-Null
Cmd "tp $archer 0.5 100 -2.5 180 0" | Out-Null
Ctl wait 60 | Out-Null
Evidence-Shot 'lost-arm-outline'
$enough = ($near.hits + $near.misses) -ge 30 -and ($far.hits + $far.misses) -ge 30
$nearShare = if ($enough) { $near.hits / ($near.hits + $near.misses) } else { -1 }
$farShare = if ($enough) { $far.hits / ($far.hits + $far.misses) } else { -1 }
$closer = $enough -and $nearShare -gt $farShare
$nearRight = $enough -and $nearShare -ge 0.13 -and $nearShare -le 0.59
$farRight = $enough -and $farShare -le 0.20
$stood = $near.moved -le 1 -and $far.moved -le 1
Note ("SPREAD93 both archers stood on their marks " + $(if ($stood) { 'PASS' } else { 'FAIL' }))
Note ("SPREAD93 30 arrows at each distance " + $(if ($enough) { 'PASS' } else { 'FAIL' }))
Note ("SPREAD93 a greater share hits at 8 than at 29 blocks " + $(if ($closer) { 'PASS' } else { 'FAIL' }))
Note ("SPREAD93 the share at 8 blocks is near the rules' 36 % " + $(if ($nearRight) { 'PASS' } else { 'FAIL' }))
Note ("SPREAD93 the share at 29 blocks is near the rules' 7 % " + $(if ($farRight) { 'PASS' } else { 'FAIL' }))
$ok = $stood -and $enough -and $closer -and $nearRight -and $farRight
