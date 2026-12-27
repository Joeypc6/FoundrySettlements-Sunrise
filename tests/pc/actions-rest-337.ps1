# The player actions no earlier script shows (#337): a trapdoor, vines, a minecart, worn armour, a bow, the switch from a
# crossbow to a sword, a falling crit, Drop and Hand over, and a barrel lid's sound as a subtitle. Fresh superflat
# world; every check reads the server, except the sound, which no script can read: its picture is for a person.

$evidence = Join-Path $PSScriptRoot '../evidence/actions'
New-Item -ItemType Directory -Force $evidence | Out-Null
$checks = [ordered]@{}
$deadline = (Get-Date).AddSeconds(520)

function Try-Cmd([string] $c) { try { Cmd $c | Out-Null } catch { Note "setup: $_" } }
function Evidence-Shot([string] $label) { Shot $label; Copy-Item "$log.$label.png" "$evidence/$label.png" -Force }
function Text([string] $c) { (Ctl command $c | ConvertFrom-Json).chat -join ' ' }
function Passes([string] $c) { (Text $c) -match 'Test passed' }
function Sel([string] $n) { "@e[type=foundry_settlements:colonist,name=$n,limit=1]" }
function Uuid([string] $n) {
    $t = Text "data get entity $(Sel $n) UUID"
    if ($t -notmatch '\[I; (-?\d+), (-?\d+), (-?\d+), (-?\d+)\]') { throw "No UUID: $t" }
    $m = $Matches
    $h = -join (1..4 | ForEach-Object { '{0:x8}' -f [BitConverter]::ToUInt32([BitConverter]::GetBytes([int] $m[$_]), 0) })
    '{0}-{1}-{2}-{3}-{4}' -f $h.Substring(0, 8), $h.Substring(8, 4), $h.Substring(12, 4), $h.Substring(16, 4), $h.Substring(20, 12)
}
function Nbt([string] $entity, [string] $path) { Text "data get entity $entity $path" }
function At([string] $entity) {
    $t = Nbt $entity 'Pos'
    if ($t -notmatch '\[([-\d.E]+)d, ([-\d.E]+)d, ([-\d.E]+)d\]') { throw "No position: $t" }
    , @([double] $Matches[1], [double] $Matches[2], [double] $Matches[3])
}
function Health([string] $entity) { if ((Nbt $entity 'Health') -match 'data: ([\d.]+)f') { [double] $Matches[1] } else { -1.0 } }
function Held([string] $entity) { Nbt $entity 'equipment.mainhand' }
function Until([int] $seconds, [scriptblock] $done) {
    $end = (Get-Date).AddSeconds($seconds)
    while ((Get-Date) -lt $end -and (Get-Date) -lt $deadline) {
        if (& $done) { return $true }
        Ctl wait 4 | Out-Null
    }
    $false
}
function Recruit([double] $x, [double] $z) {
    if ((Say 'foundry recruit') -notmatch '(\w+) joined') { throw 'No recruit' }
    $n = $Matches[1]
    Say "foundry needs $n 100 100" | Out-Null
    Say "foundry schedule $n day" | Out-Null
    Cmd "tp $(Sel $n) $x 100 $z" | Out-Null
    $n
}
function Send([string] $n, [int[]] $to) { Say "foundry move $n $($to -join ' ')" | Out-Null }
function Arrive([string] $n, [int[]] $to, [int] $seconds, [scriptblock] $each = {}) {
    Until $seconds {
        $p = At (Sel $n)
        & $each $p
        [math]::Abs($p[0] - $to[0] - 0.5) -lt 1.2 -and [math]::Abs($p[2] - $to[2] - 0.5) -lt 1.2 -and [math]::Abs($p[1] - $to[1]) -lt 0.6
    }
}
function Camera([double] $x, [int] $y, [double] $z, [int] $yaw, [int] $pitch) {
    Try-Cmd "setblock $([math]::Floor($x)) $($y - 1) $([math]::Floor($z)) minecraft:glass"
    Go $x $y $z $yaw $pitch
}
function Part([string] $label, [scriptblock] $body) { try { & $body } catch { Note "$label stopped: $_" } }
# The draft key on the colonist the player stands before.
function Draft([string] $n) {
    $near = @()
    foreach ($try in 1..8) {
        $p = At (Sel $n)
        Go $p[0] 100 ($p[2] - 2) 0 20
        $near = @((Ctl entities 8 'foundry_settlements:colonist' | ConvertFrom-Json).entities |
            Where-Object { [math]::Abs($_.pos[0] - $p[0]) -lt 1.5 -and [math]::Abs($_.pos[2] - $p[2]) -lt 1.5 })
        if ($near.Count) { break }
    }
    if (-not $near.Count) { throw "$n is not on screen: $(Ctl entities 40)" }
    Ctl look-at entity $near[0].id | Out-Null
    Ctl key r tap | Out-Null
    Ctl wait 10 | Out-Null
    $said = "$(Ctl messages 5)"
    if ($said -notmatch "$n is drafted") { throw "Not drafted: $said" }
}
function Fighter([double] $x, [double] $z) {
    foreach ($try in 1..6) {
        $n = Recruit $x $z
        if ((Text "foundry info $n") -notmatch 'needs two hands|Incapable of:[^|]*violence') { return $n }
        Cmd "tp $(Sel $n) $(22 - 2 * $try).5 100 22.5" | Out-Null
    }
    throw 'No recruit can fight'
}
# Armed and drafted. The info line does not list every reason to refuse the draft, so the next recruit is tried.
function Soldier([double] $x, [double] $z, [string] $weapon) {
    foreach ($try in 1..6) {
        $n = Fighter $x $z
        $u = Uuid $n
        Cmd "item replace entity $u weapon.mainhand with minecraft:$weapon" | Out-Null
        try { Draft $n; return $n } catch { Note "$n : $_" }
        Try-Cmd "item replace entity $u weapon.mainhand with minecraft:air"
        Cmd "tp $(Sel $n) $(22 - 2 * $try).5 100 22.5" | Out-Null
    }
    throw 'No recruit could be drafted'
}
# A barbarian that stands and takes it. An earlier one may outlive its kill command, so each new one gets its own tag.
$script:foes = 0
function Foe([string] $at) {
    Try-Cmd 'tag @e[type=foundry_settlements:barbarian] add fs337old'
    Try-Cmd 'tp @e[tag=fs337old] 300 100 300'
    Try-Cmd 'kill @e[tag=fs337old]'
    Say 'foundry debug raider barbarian melee' | Out-Null
    $script:foes++
    Try-Cmd "tag @e[type=foundry_settlements:barbarian,tag=!fs337old,limit=1] add fs337foe$script:foes"
    $foe = "@e[tag=fs337foe$script:foes,limit=1]"
    Try-Cmd "data merge entity $foe {NoAI:1b,PersistenceRequired:1b}"
    Try-Cmd "attribute $foe minecraft:max_health base set 1000"
    Try-Cmd "data merge entity $foe {Health:1000f}"
    Cmd "tp $foe $at 90 0" | Out-Null
    $foe
}
$chest = '-8 100 -12'
function Arrows([string] $at) { ([regex]::Matches((Text "data get block $at Items"), 'count: (\d+), Slot: \d+b, id: "minecraft:arrow"') | ForEach-Object { [int] $_.Groups[1].Value } | Measure-Object -Sum).Sum -as [int] }

foreach ($c in '1 opens the trapdoor over a ladder and goes up', '1 shuts the trapdoor behind', '2 climbs vines',
    '5 shoots a bow with arrows from stock',
    '3 rides the minecart', '3 is at the goal after the ride', '4 wears the armour it was given', '4 armour takes wear and health lost is less',
    '5 shoots with the crossbow and takes the sword up close', '5 takes the crossbow back when the foe is away',
    '6 hops and lands a harder falling blow', '7 Drop puts a pack stack on the ground', '7 Hand over gives a pack stack to the player',
    '8 the barrel opens as a colonist stores') { $checks[$c] = $false }

foreach ($c in 'gamerule spawn_mobs false', 'gamerule advance_time false', 'time set 1000', 'weather clear', 'difficulty easy', 'gamemode creative') { Try-Cmd $c }
Cmd 'tp @s 0 101 0' | Out-Null
Ctl wait-ready | Out-Null
Ctl wait 40 | Out-Null
Cmd 'fill -24 99 -24 48 99 24 minecraft:stone' | Out-Null
Go 0.5 100 0.5 0 20
Say 'foundry found Rest' | Out-Null
$mover = Recruit 0.5 3.5

Part 'trapdoor' {
    # A closed room whose only way out is a ladder under a trapdoor in the roof.
    Cmd 'fill -18 99 -2 -14 103 2 minecraft:stone hollow' | Out-Null
    Cmd 'setblock -16 103 1 minecraft:oak_trapdoor[half=top,facing=north]' | Out-Null
    foreach ($y in 100, 101, 102) { Cmd "setblock -16 $y 1 minecraft:ladder[facing=north]" | Out-Null }
    Cmd "tp $(Sel $mover) -15.5 100 -0.5" | Out-Null
    Ctl wait 10 | Out-Null
    Camera -11.5 107 -4.5 45 40
    $seen = @{ open = $false }
    Send $mover @(-16, 104, -1)
    $up = Arrive $mover @(-16, 104, -1) 45 {
        param($p)
        if (-not $seen.open -and (Passes 'execute if block -16 103 1 minecraft:oak_trapdoor[open=true]')) { $seen.open = $true; Evidence-Shot 'r1-trapdoor-open' }
    }
    Ctl wait 60 | Out-Null
    Evidence-Shot 'r1-roof'
    Note "trapdoor: seen open $($seen.open), at $((At (Sel $mover)) -join ' ')"
    $checks['1 opens the trapdoor over a ladder and goes up'] = $seen.open -and $up
    $checks['1 shuts the trapdoor behind'] = $seen.open -and $up -and (Passes 'execute if block -16 103 1 minecraft:oak_trapdoor[open=false]')
}

Part 'vines' {
    Cmd 'fill 10 100 14 10 104 14 minecraft:stone' | Out-Null
    Cmd 'fill 10 105 13 12 105 15 minecraft:stone' | Out-Null
    foreach ($y in 100..105) { Cmd "setblock 9 $y 14 minecraft:vine[east=true]" | Out-Null }
    Cmd "tp $(Sel $mover) 5.5 100 14.5" | Out-Null
    Ctl wait 10 | Out-Null
    Camera 4.5 103 9.5 -45 0
    $seen = @{ mid = $false; vine = $false }
    Send $mover @(11, 106, 14)
    $up = Arrive $mover @(11, 106, 14) 45 {
        param($p)
        if (-not $seen.mid -and $p[1] -gt 102 -and $p[1] -lt 104.8) {
            $seen.mid = $true
            $seen.vine = $p[0] -ge 8.6 -and $p[0] -le 10.1
            Evidence-Shot 'r2-vines'
        }
    }
    $checks['2 climbs vines'] = $up -and $seen.mid -and $seen.vine
}

Part 'minecart' {
    Say 'foundry config vehicle_riding false' | Out-Null
    Cmd 'fill -20 100 20 30 100 20 minecraft:rail[shape=east_west]' | Out-Null
    Cmd 'summon minecraft:minecart -18.5 100 20.5 {Tags:[fs337cart]}' | Out-Null
    $cart = '@e[type=minecraft:minecart,tag=fs337cart,limit=1]'
    Camera 0.5 106 9.5 0 30
    Send $mover @(34, 100, 20)
    # Beside the cart only now, with the new order running: one failed plan puts the next on a 10 s cooldown.
    Cmd "tp $(Sel $mover) -20.5 100 18.5" | Out-Null
    Say 'foundry config vehicle_riding true' | Out-Null
    $ride = @{ on = $false; shot = $false; from = 0.0; to = 0.0 }
    $there = Arrive $mover @(34, 100, 20) 75 {
        param($p)
        if ((Nbt $cart 'Passengers[0].id') -match 'foundry_settlements:colonist') {
            $x = (At $cart)[0]
            if (-not $ride.on) { $ride.on = $true; $ride.from = $x }
            $ride.to = $x
            if (-not $ride.shot -and $x -gt -4) { $ride.shot = $true; Evidence-Shot 'r3-cart' }
        }
    }
    Note "minecart: ridden from x=$($ride.from) to x=$($ride.to), arrived $there"
    $checks['3 rides the minecart'] = $ride.on -and ($ride.to - $ride.from) -gt 24
    $checks['3 is at the goal after the ride'] = $checks['3 rides the minecart'] -and $there -and (Nbt $cart 'Passengers[0].id') -notmatch 'colonist'
}

Part 'armour' {
    $bare = Recruit 2.5 -8.5
    $worn = Recruit 5.5 -8.5
    $b = Uuid $bare; $w = Uuid $worn
    foreach ($piece in @('head', 'diamond_helmet'), @('chest', 'diamond_chestplate'), @('legs', 'diamond_leggings'), @('feet', 'diamond_boots')) {
        Cmd "item replace entity $w armor.$($piece[0]) with minecraft:$($piece[1])" | Out-Null
    }
    Cmd 'summon minecraft:husk 3.5 100 -14.5 {NoAI:1b,Silent:1b,PersistenceRequired:1b,Tags:[fs337hit]}' | Out-Null
    Ctl wait 40 | Out-Null
    $pieces = (Nbt $w 'equipment')
    Note "armour on $worn after two seconds: $pieces"
    $checks['4 wears the armour it was given'] = $pieces -match 'diamond_helmet' -and $pieces -match 'diamond_chestplate' -and $pieces -match 'diamond_leggings' -and $pieces -match 'diamond_boots'
    Camera 4.0 101 -4.5 180 20
    Evidence-Shot 'r4-armour'
    $before = @((Health $b), (Health $w))
    # Each blow lands on a random part, so many light ones: a few could all miss the armour.
    foreach ($blow in 1..12) {
        foreach ($t in $b, $w) { Try-Cmd "damage $t 1.5 minecraft:mob_attack by @e[tag=fs337hit,limit=1]" }
        Ctl wait 16 | Out-Null
    }
    $lost = @(($before[0] - (Health $b)), ($before[1] - (Health $w)))
    $wear = Nbt $w 'equipment'
    Note "armour: bare $bare lost $($lost[0]) health, $worn lost $($lost[1]); $worn wears $wear"
    $checks['4 armour takes wear and health lost is less'] = $wear -match 'minecraft:damage"?: [1-9]' -and $lost[0] -gt 0 -and $lost[1] -lt $lost[0]
    Try-Cmd 'kill @e[tag=fs337hit]'
}

Part 'bow' {
    # Its own store beside the archer: from the other one, some thirty blocks off, no arrows were fetched.
    $near = '-4 100 12'
    Cmd "setblock $near minecraft:chest" | Out-Null
    Cmd "item replace block $near container.0 with minecraft:arrow 64" | Out-Null
    Say "foundry zone stockpile $near $near" | Out-Null
    # The camp must have scanned the new store before anyone is sent for its arrows.
    Ctl wait 200 | Out-Null
    $archer = Soldier -4.5 16.5 'bow'
    $a = Uuid $archer
    # A recruit may walk off before the draft key lands: the foe and the camera go by where it now stands.
    $p = At $a
    $foe = Foe "$($p[0] + 9) 100 $($p[2])"
    Camera ($p[0] + 4.5) 102 ($p[2] - 9) 0 20
    Note "bow: before $(Say "foundry info $archer")"
    # A new recruit's aim is loose: give it a full store of arrows and the time to hit.
    # A blow with the bow also hurts: only the wear on it shows it was shot.
    $shot = Until 60 { (Health $foe) -lt 1000 -and (Held $a) -match 'minecraft:damage' }
    Evidence-Shot 'r5-bow'
    $left = Arrows $near
    Note "bow: foe health $(Health $foe), holds $(Held $a), arrows left in stock $left"
    Note "bow: archer at $((At (Sel $archer)) -join ' '), foe at $((At $foe) -join ' '); $(Say "foundry debug pack $archer")"
    Note "bow: after $(Say "foundry info $archer")"
    $checks['5 shoots a bow with arrows from stock'] = $shot -and (Held $a) -match 'minecraft:bow' -and $left -lt 64
    Try-Cmd "kill $foe"
    # Kept alive, so no later recruit takes its name; without the bow it shoots nothing more.
    Try-Cmd "item replace entity $a weapon.mainhand with minecraft:air"
    Try-Cmd "setblock $near minecraft:air"
}

$fighter = $null
Part 'switch' {
    Cmd "setblock $chest minecraft:chest" | Out-Null
    Cmd "item replace block $chest container.0 with minecraft:arrow 16" | Out-Null
    Say "foundry zone stockpile $chest $chest" | Out-Null
    # The camp must have scanned the store: with no arrows to be had it strikes with the crossbow instead.
    Ctl wait 200 | Out-Null
    $script:fighter = Soldier 14.5 -18.5 'crossbow'
    $f = Uuid $fighter
    $p = At $f
    $foe = Foe "$($p[0] + 9) 100 $($p[2])"
    Camera ($p[0] + 4.5) 101 ($p[2] + 6) 180 20
    # A blow with the crossbow also hurts: only its wear and the arrows gone show a shot.
    $shot = Until 45 { (Health $foe) -lt 1000 -and (Held $f) -match 'minecraft:damage' }
    $left = Arrows $chest
    $shot = $shot -and $left -lt 16
    Note "crossbow: fighter at $((At $f) -join ' '), foe health $(Health $foe), holds $(Held $f), arrows left in stock $left"
    # Sixty-three short of a full stack is one sword; the rest of the pack fills with cobblestone.
    Note (Say "foundry debug fillpack $fighter iron_sword 63")
    $p = At $f
    Cmd "tp $foe $($p[0] + 1.6) 100 $($p[2]) 90 0" | Out-Null
    $sword = Until 30 { (Held $f) -match 'iron_sword' }
    $p = At $f
    Camera $p[0] 101 ($p[2] + 4) 180 15
    Evidence-Shot 'r5-sword'
    $checks['5 shoots with the crossbow and takes the sword up close'] = $shot -and $sword
    # Blows: how high it goes, and what each takes from the foe.
    $hop = 100.0; $last = Health $foe; $drops = [System.Collections.Generic.List[double]]::new(); $hopShot = $false
    $end = (Get-Date).AddSeconds(25)
    while ($sword -and (Get-Date) -lt $end) {
        $y = (At $f)[1]
        if ($y -gt $hop) { $hop = $y }
        if (-not $hopShot -and $y -gt 100.35) { $hopShot = $true; Evidence-Shot 'r6-hop' }
        $h = Health $foe
        if ($h -lt $last - 0.05) { $drops.Add([math]::Round($last - $h, 2)) }
        $last = $h
    }
    $sorted = @($drops | Sort-Object)
    # An iron sword's plain blow is 6 at most: more than that only falls with a crit.
    Note "crits: highest y $hop, blows took $($drops -join ', ')"
    $checks['6 hops and lands a harder falling blow'] = $hop -gt 100.35 -and $sorted.Count -ge 1 -and $sorted[-1] -gt 6.5
    # Ten blocks off the fighter, wherever it has come to.
    $p = At $f
    Cmd "tp $foe $($p[0] + 10) 100 $($p[2]) 90 0" | Out-Null
    $back = $sword -and (Until 30 { (Held $f) -match 'crossbow' })
    $checks['5 takes the crossbow back when the foe is away'] = $back
    Try-Cmd "kill $foe"
}

# The colonist window on its Inventory tab, scrolled to the bag (GUI 640x360: the tab, then the page-down arrow).
function Open-Bag([string] $n) {
    Say "foundry menu $n gear" | Out-Null
    Ctl wait 10 | Out-Null
    Ctl click-at 302 78 | Out-Null
    Ctl wait 10 | Out-Null
    foreach ($page in 1..3) { Ctl click-at 496 248 | Out-Null; Ctl wait 4 | Out-Null }
    Ctl wait 10 | Out-Null
}
Part 'drop' {
    if (-not $fighter) { throw 'No packed colonist' }
    $f = Uuid $fighter
    # A drop is refused beyond six blocks, so first the colonist has to be back at its post.
    $spot = @{ last = At $f }
    $still = Until 40 { Ctl wait 30 | Out-Null; $now = At $f; $same = [math]::Abs($now[0] - $spot.last[0]) + [math]::Abs($now[2] - $spot.last[2]) -lt 0.1; $spot.last = $now; $same }
    Try-Cmd 'kill @e[type=minecraft:item]'
    $p = At $f
    Camera $p[0] 101 ($p[2] + 2.5) 180 20
    Open-Bag $fighter
    Note "drop: the colonist stood still $still, at $((At $f) -join ' ')"
    $before = Say "foundry debug pack $fighter"
    $said = Text 'foundry debug press CargoDrop 0'
    Ctl wait 20 | Out-Null
    $after = Say "foundry debug pack $fighter"
    $dropped = Passes 'execute if entity @e[type=minecraft:item]'
    Note "drop: $said; item on the ground $dropped"
    $checks['7 Drop puts a pack stack on the ground'] = $said -match 'Pressed' -and $dropped -and $after -ne $before
    Try-Cmd 'kill @e[type=minecraft:item]'
    Try-Cmd 'clear @s'
    $p = At $f
    Camera $p[0] 101 ($p[2] + 2.5) 180 20
    Open-Bag $fighter
    Evidence-Shot 'r7-inventory'
    $before = Say "foundry debug pack $fighter"
    # Hand over is the right-hand button of the last bag row.
    Ctl click-at 390 230 | Out-Null
    Ctl wait 20 | Out-Null
    Evidence-Shot 'r7-handed'
    $after = Say "foundry debug pack $fighter"
    $mine = Text 'data get entity @s Inventory'
    Note "hand over: player inventory $mine"
    $checks['7 Hand over gives a pack stack to the player'] = $mine -match 'id: "minecraft:' -and $after -ne $before
    Ctl close | Out-Null
}

Part 'barrel' {
    $barrel = '-8 100 8'
    Cmd "setblock $barrel minecraft:barrel[facing=up]" | Out-Null
    Say "foundry zone stockpile $barrel $barrel" | Out-Null
    $hauler = $null
    foreach ($try in 1..6) {
        $n = Recruit -8.5 5.5
        if ((Text "foundry priority $n haul 1") -notmatch 'never work') { $hauler = $n; break }
        Cmd "tp $(Sel $n) $(22 - 2 * $try).5 100 -22.5" | Out-Null
    }
    if (-not $hauler) { throw 'No recruit will haul' }
    Ctl options-set showSubtitles true | Out-Null
    Camera -7.5 101 5.5 0 25
    # Beyond the barrel, out of the watching player's own reach.
    Cmd 'summon minecraft:item -7.5 100.1 11.5 {Item:{id:"minecraft:diamond",count:3},Age:200}' | Out-Null
    $open = Until 45 { Passes "execute if block $barrel minecraft:barrel[open=true]" }
    Evidence-Shot 'r8-barrel'
    $checks['8 the barrel opens as a colonist stores'] = $open
}

foreach ($k in $checks.Keys) { Note ("REST337 $k " + $(if ($checks[$k]) { 'PASS' } else { 'FAIL' })) }
$ok = -not ($checks.Values -contains $false)
