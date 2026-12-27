# Colonists use things like players (#337): a splash potion, a totem, food, a crossbow, a shield and breeding.
# Dot-sourced by actions-337.ps1 with FOUNDRY_PART=deeds, in a fresh superflat world; every check reads the server.

$evidence = Join-Path $PSScriptRoot '../evidence/actions'
New-Item -ItemType Directory -Force $evidence | Out-Null
$checks = [ordered]@{}
$deadline = (Get-Date).AddSeconds(500)
$chest = '6 100 6'
$foe = '@e[tag=foundry_raid_probe,limit=1]'

function Try-Cmd([string] $c) { try { Cmd $c | Out-Null } catch { Note "setup: $_" } }
function Evidence-Shot([string] $label) { Shot $label; Copy-Item "$log.$label.png" "$evidence/$label.png" -Force }
function Text([string] $c) { (Ctl command $c | ConvertFrom-Json).chat -join ' ' }
function Until([int] $seconds, [scriptblock] $done) {
    $end = (Get-Date).AddSeconds($seconds)
    while ((Get-Date) -lt $end -and (Get-Date) -lt $deadline) {
        if (& $done) { return $true }
        Ctl wait 5 | Out-Null
    }
    $false
}
function Sel([string] $n) { "@e[type=foundry_settlements:colonist,name=$n,limit=1]" }
function Alive([string] $n) { (Text "execute if entity $(Sel $n)") -match 'Test passed' }
function Pack([string] $n) { Text "foundry debug pack $n" }
function Food([string] $n) { if ((Text "foundry info $n") -match 'food (\d+)') { [int] $Matches[1] } else { -1 } }
function Chest-Count([string] $item) {
    $total = 0
    foreach ($entry in [regex]::Matches((Text "data get block $chest"), "\{[^{}]*`"minecraft:$item`"[^{}]*\}")) {
        if ($entry.Value -match 'count: (\d+)') { $total += [int] $Matches[1] }
    }
    $total
}
function New-Colonist([int] $x, [int] $z) {
    if ((Say 'foundry recruit') -notmatch '(\w+) joined') { throw 'No recruit' }
    $n = $Matches[1]
    Say "foundry needs $n 100 100" | Out-Null
    Say "foundry schedule $n day" | Out-Null
    Cmd "tp $(Sel $n) $($x + 0.5) 100 $($z + 0.5)" | Out-Null
    $n
}
function Uuid([string] $n) {
    $t = Text "data get entity $(Sel $n) UUID"
    if ($t -notmatch '\[I; (-?\d+), (-?\d+), (-?\d+), (-?\d+)\]') { throw "No UUID: $t" }
    $m = $Matches
    $h = -join (1..4 | ForEach-Object { '{0:x8}' -f [BitConverter]::ToUInt32([BitConverter]::GetBytes([int] $m[$_]), 0) })
    '{0}-{1}-{2}-{3}-{4}' -f $h.Substring(0, 8), $h.Substring(8, 4), $h.Substring(12, 4), $h.Substring(16, 4), $h.Substring(20, 12)
}
# A recruit who can be drafted and has both hands: pasts and lost hands rule some out.
function New-Fighter([int] $x, [int] $z) {
    foreach ($try in 1..8) {
        $n = New-Colonist $x $z
        if ((Text "foundry info $n") -notmatch 'needs two hands|Incapable of:[^|]*violence') { return $n }
        Cmd "tp $(Sel $n) $(22 - 2 * $try).5 100 22.5" | Out-Null
    }
    throw 'Eight recruits in a row cannot fight'
}
# A camera north of the spot, looking south and down.
function Camera([double] $x, [double] $z) {
    Try-Cmd "setblock $([math]::Floor($x)) 100 $([math]::Floor($z) - 4) minecraft:glass"
    Go $x 101 ($z - 3.5) 0 22
}
# Where the colonist stands, as x and z.
function At([string] $n) {
    $p = Text "data get entity $(Sel $n) Pos"
    if ($p -notmatch '\[([-\d.E]+)d, ([-\d.E]+)d, ([-\d.E]+)d\]') { throw "No position: $p" }
    [double] $Matches[1]; [double] $Matches[3]
}
# The colonist has walked to the block it was sent to.
function Arrive([string] $n, [int] $x, [int] $z) {
    Until 30 { $p = At $n; [math]::Abs($p[0] - $x - 0.5) -lt 1.5 -and [math]::Abs($p[1] - $z - 0.5) -lt 1.5 }
}
# At the colonist's right side, so what the main hand holds shows.
function Side-Camera([string] $n) {
    $p = At $n
    if ((Text "data get entity $(Sel $n) Rotation") -notmatch '\[([-\d.E]+)f') { throw "No rotation of $n" }
    $yaw = [double] $Matches[1]; $r = $yaw * [math]::PI / 180
    Go ($p[0] - 3 * [math]::Cos($r)) 100 ($p[1] - 3 * [math]::Sin($r)) ($yaw - 90) 15
}
# A companion wanders out of a throw's reach while the thrower is drafted, so it is held three blocks off.
function Hold-Near([string] $n, [string] $thrower) {
    $p = At $thrower
    Cmd "tp $(Sel $n) $($p[0]) 100 $($p[1] + 3)" | Out-Null
    Cmd "data merge entity $(Sel $n) {NoAI:1b}" | Out-Null
    Camera $p[0] ($p[1] + 1.5)
}
# The draft key on the colonist the player stands before.
function Draft([string] $n) {
    # The list names no colonist, so take the one standing where the server says this one does; it may be walking.
    $near = @()
    foreach ($try in 1..8) {
        $p = At $n; $x = $p[0]; $z = $p[1]
        $near = @((Ctl entities 8 'foundry_settlements:colonist' | ConvertFrom-Json).entities |
            Where-Object { [math]::Abs($_.pos[0] - $x) -lt 1.5 -and [math]::Abs($_.pos[2] - $z) -lt 1.5 })
        if ($near.Count) { break }
        Go $x 100 ($z - 2) 0 20
    }
    if (-not $near.Count) { throw "$n is not on screen at $x $z : $(Ctl entities 40)" }
    Ctl look-at entity $near[0].id | Out-Null
    Ctl key r tap | Out-Null
    Ctl wait 10 | Out-Null
    $said = "$(Ctl messages 5)"
    if ($said -notmatch "$n is drafted") { throw "Not drafted: $said" }
}
# A dropped item old enough for a passing colonist to pick up.
function Drop([double] $x, [double] $z, [string] $stack) { Cmd "summon minecraft:item $x 100.1 $z {Item:$stack,Age:200,PickupDelay:0}" | Out-Null }
function Part([string] $label, [scriptblock] $body) { try { & $body } catch { Note "$label stopped: $_" } }

foreach ($c in '6 a raised shield takes a raider blow', '7 loads a crossbow with arrows from stock and shoots a raider',
    '8 takes bread from stock and eats it when hungry', '9 drafted, throws a splash potion from its pack and a mob beside the companion gets it',
    '9 a lingering potion it throws gives the companion the effect',
    '10 an unhurt colonist with a totem survives deadly blows and the totem is used', '10 the same blows kill one without, by its body',
    '11 breeds two colony cows with wheat from stock') { $checks[$c] = $false }

foreach ($c in 'gamerule spawn_mobs false', 'gamerule advance_time false', 'time set 1000', 'weather clear', 'difficulty easy', 'gamemode creative') { Try-Cmd $c }
Cmd 'tp @s 0 101 0' | Out-Null
Ctl wait-ready | Out-Null
Ctl wait 40 | Out-Null
Cmd 'fill -24 99 -24 24 99 24 minecraft:stone' | Out-Null
Go 0.5 100 0.5 0 20
Say 'foundry found Deeds' | Out-Null

# Potion and totem come first: with no stockpile yet, what a colonist picks up stays in its pack.
Part 'potion' {
    $a = New-Fighter -12 -12
    Drop -8.5 -11.5 '{id:"minecraft:splash_potion",count:1,components:{"minecraft:potion_contents":{potion:"minecraft:swiftness"}}}'
    Say "foundry move $a -4 100 -12" | Out-Null
    $got = Until 40 { (Pack $a) -match 'splash_potion=1' }
    # A throw reaches a few blocks, so the thrower is drafted only where it was sent.
    $got = $got -and (Arrive $a -4 -12)
    $b = New-Colonist -4 -9
    Draft $a
    Hold-Near $b $a
    $ua = Uuid $a; $ub = Uuid $b
    $p = At $b
    # A vanilla mob beside the companion: the engine's splash reaches it, and no mod mob (the companion).
    Cmd "summon minecraft:pig $($p[0] + 1.4) 100 $($p[1]) {NoAI:1b,Tags:['foundry_potion_pig']}" | Out-Null
    $queued = $false
    foreach ($slot in 0..14) { if ((Text "foundry potion $ua $ub $slot") -match 'queued') { $queued = $true; break } }
    $pig = 'data get entity @e[tag=foundry_potion_pig,limit=1] active_effects'
    $hit = $queued -and (Until 20 { (Text $pig) -match 'minecraft:speed' })
    Evidence-Shot 'd4-potion'
    $spent = (Pack $a) -notmatch 'splash_potion'
    $companion = (Text "data get entity $(Sel $b) active_effects") -match 'minecraft:speed'
    Note "potion picked up $got, queued $queued, spent $spent, pig $(Text $pig)"
    Note "the companion itself gets the effect: not possible on Sunrise 206002f7 (splash skips every mod mob); it has speed: $companion"
    $checks['9 drafted, throws a splash potion from its pack and a mob beside the companion gets it'] = $got -and $hit -and $spent
    Try-Cmd 'kill @e[tag=foundry_potion_pig]'
}

# A lingering potion's cloud looks at every entity, so this one does reach a colonist.
Part 'linger' {
    $a = New-Fighter 1 -18
    Drop 4.5 -17.5 '{id:"minecraft:lingering_potion",count:1,components:{"minecraft:potion_contents":{potion:"minecraft:swiftness"}}}'
    Say "foundry move $a 9 100 -18" | Out-Null
    $got = Until 40 { (Pack $a) -match 'lingering_potion=1' }
    $got = $got -and (Arrive $a 9 -18)
    $b = New-Colonist 9 -15
    Draft $a
    Hold-Near $b $a
    $ua = Uuid $a; $ub = Uuid $b
    $queued = $false
    foreach ($slot in 0..14) { if ((Text "foundry potion $ua $ub $slot") -match 'queued') { $queued = $true; break } }
    $hit = $queued -and (Until 20 { (Text "data get entity $(Sel $b) active_effects") -match 'minecraft:speed' })
    Evidence-Shot 'd4-lingering'
    $spent = (Pack $a) -notmatch 'lingering_potion'
    Note "lingering: picked up $got, queued $queued, spent $spent, companion $(Text "data get entity $(Sel $b) active_effects")"
    $checks['9 a lingering potion it throws gives the companion the effect'] = $got -and $hit -and $spent
}

Part 'totem' {
    $c = New-Colonist -12 12
    Drop -8.5 12.5 '{id:"minecraft:totem_of_undying",count:1}'
    Say "foundry move $c -4 100 12" | Out-Null
    $got = Until 40 { (Pack $c) -match 'totem_of_undying=1' }
    $d = New-Colonist 0 12
    Camera -3.5 12.5
    # The body takes each blow cut to what leaves the entity alive, so it may take several; iframes between.
    # A downed colonist's name tag changes, so both are held by UUID.
    $u = Uuid $c; $v = Uuid $d
    function Blow([string] $id) { Try-Cmd "damage $id 100 minecraft:generic"; Ctl wait 30 | Out-Null }
    function Up([string] $id) { (Text "execute if entity $id") -match 'Test passed' }
    Blow $u
    $first = Up $u
    Evidence-Shot 'd5-totem'
    $blows = 1
    while ($blows -lt 30 -and (Up $u) -and (Pack $c) -match 'totem_of_undying') { Blow $u; $blows++ }
    $saved = (Up $u) -and (Pack $c) -notmatch 'totem_of_undying'
    Note "totem picked up $got, alive after one blow $first, alive and totem gone after $blows blows $saved : $(Say "foundry info $c")"
    $others = 0
    while ($others -lt 40 -and (Up $v)) { Blow $v; $others++ }
    $said = "$(Ctl messages 30)"
    $byBody = -not (Up $v) -and $said -match "$d (died of|was finished off)"
    Note "without a totem: dead after $others blows, the body's death line $byBody"
    Evidence-Shot 'd5-without'
    $checks['10 an unhurt colonist with a totem survives deadly blows and the totem is used'] = $got -and $first -and $saved
    $checks['10 the same blows kill one without, by its body'] = $byBody
}

Cmd "setblock $chest minecraft:chest" | Out-Null
foreach ($stock in @(0, 'bread 8'), @(1, 'arrow 16'), @(2, 'wheat 8')) { Cmd "item replace block $chest container.$($stock[0]) with minecraft:$($stock[1])" | Out-Null }
Try-Cmd "foundry zone stockpile $chest $chest"

Part 'eat' {
    $e = New-Colonist 3 6
    Camera 6.5 6.5
    Say "foundry needs $e 10 100" | Out-Null
    $before = Food $e
    $took = Until 60 { (Chest-Count 'bread') -lt 8 }
    Try-Cmd 'tick freeze'
    # It faces the chest to the east, so this is its side.
    $p = At $e
    Camera $p[0] $p[1]
    Evidence-Shot 'd3-eating'
    Try-Cmd 'tick unfreeze'
    $fed = $took -and (Until 20 { (Food $e) -gt 40 })
    Note "eat: food $before -> $(Food $e), bread left $(Chest-Count 'bread')"
    $checks['8 takes bread from stock and eats it when hungry'] = $took -and $fed
}

Part 'crossbow' {
    $g = New-Fighter 10 -8
    Cmd "item replace entity $(Sel $g) weapon.mainhand with minecraft:crossbow" | Out-Null
    # A loaded crossbow is shot within a tick, so the raider starts walled off: unseen, the load stays on it.
    $walls = '18 100 -9 20 102 -9', '18 100 -7 20 102 -7', '18 100 -8 18 102 -8', '20 100 -8 20 102 -8'
    foreach ($wall in $walls) { Cmd "fill $wall minecraft:stone" | Out-Null }
    Draft $g
    Cmd 'tp @s 10 101 6' | Out-Null
    Say 'foundry debug raider barbarian melee' | Out-Null
    Try-Cmd "data merge entity $foe {NoAI:1b,PersistenceRequired:1b}"
    Try-Cmd "attribute $foe minecraft:max_health base set 1000"
    Try-Cmd "data merge entity $foe {Health:1000f}"
    Cmd "tp $foe 19.5 100 -7.5 90 0" | Out-Null
    Camera 12.5 -5.5
    $loaded = Until 40 { (Text "data get entity $(Sel $g) equipment.mainhand") -match 'charged_projectiles.*arrow' }
    Try-Cmd 'tick freeze'
    Side-Camera $g
    Evidence-Shot 'd2-crossbow-loaded'
    Try-Cmd 'tick unfreeze'
    $unhurt = (Text "data get entity $foe Health") -match 'data: 1000'
    foreach ($wall in $walls) { Cmd "fill $wall minecraft:air" | Out-Null }
    $hit = Until 30 { (Text "data get entity $foe Health") -match 'data: (\d+)' -and [int] $Matches[1] -lt 1000 }
    Camera 15.5 -6.5
    Evidence-Shot 'd2-crossbow-hit'
    Note "crossbow: loaded $loaded, raider unhurt behind walls $unhurt, hurt after $hit, arrows left in stock $(Chest-Count 'arrow'); $(Pack $g)"
    $checks['7 loads a crossbow with arrows from stock and shoots a raider'] = $loaded -and $unhurt -and $hit -and (Chest-Count 'arrow') -lt 16
    Try-Cmd "kill @e[tag=foundry_raid_probe]"
    Cmd "tp $(Sel $g) 20.5 100 -20.5" | Out-Null
}

Part 'shield' {
    # The colonists of the parts before are done with: left alive they draw the chief's blows.
    Try-Cmd 'kill @e[type=foundry_settlements:colonist]'
    # A dying raider still draws a brawler to it, and idle colonists run to fetch what lies about.
    Ctl wait 60 | Out-Null
    foreach ($kind in 'item', 'arrow', 'experience_orb') { Try-Cmd "kill @e[type=minecraft:$kind]" }
    $f = New-Fighter -10 -2
    Cmd "item replace entity $(Sel $f) weapon.offhand with minecraft:shield" | Out-Null
    Draft $f
    $p = At $f
    Note "shield colonist drafted at $($p -join ' ')"
    Cmd "tp @s $($p[0]) 101 $($p[1] + 6)" | Out-Null
    # A shield takes no wear from a blow under 3: a raider's own is 2, a chief's is 3.
    Say 'foundry debug raider barbarian chief' | Out-Null
    Try-Cmd "attribute $foe minecraft:max_health base set 1000"
    Try-Cmd "data merge entity $foe {Health:1000f,PersistenceRequired:1b}"
    Cmd "tp $foe $($p[0]) 100 $($p[1] + 3) 180 0" | Out-Null
    # Seen from the side, so the shield arm shows.
    Try-Cmd "setblock $([math]::Floor($p[0] - 3.5)) 100 $([math]::Floor($p[1] + 1)) minecraft:glass"
    Go ($p[0] - 3.5) 101 ($p[1] + 1) -90 22
    $wear = { if ((Text "data get entity $(Sel $f) equipment.offhand") -match 'minecraft:damage"?: (\d+)') { [int] $Matches[1] } else { 0 } }
    $worn = Until 45 { (& $wear) -gt 0 }
    Evidence-Shot 'd1-shield'
    Note "shield wear $(& $wear); $(Say "foundry info $f")"
    $checks['6 a raised shield takes a raider blow'] = $worn -and (Alive $f)
    Try-Cmd "kill @e[tag=foundry_raid_probe]"
    Cmd "tp $(Sel $f) -20.5 100 -20.5" | Out-Null
}

Part 'breed' {
    Say 'foundry learn husbandry' | Out-Null
    foreach ($wall in '10 100 10 18 100 10', '10 100 18 18 100 18', '10 100 11 10 100 17', '18 100 11 18 100 17') { Cmd "fill $wall minecraft:oak_fence" | Out-Null }
    Cmd 'fill 11 99 11 17 99 17 minecraft:grass_block' | Out-Null
    Cmd 'setblock 10 100 14 minecraft:oak_fence_gate[facing=east]' | Out-Null
    Say 'foundry zone pasture 11 100 11 17 100 17' | Out-Null
    foreach ($x in 13, 15) {
        Cmd "summon minecraft:cow $x.5 100 13.5" | Out-Null
        Cmd "tp @s $x.5 100 13" | Out-Null
        Say 'foundry animal tame' | Out-Null
    }
    $h = New-Colonist 7 14
    Say "foundry priority $h ranch 1" | Out-Null
    Say "foundry skill set $h ranch 20" | Out-Null
    Camera 14.5 13.5
    $herd = 'execute if entity @e[type=minecraft:cow,x=10,y=99,z=10,dx=8,dy=2,dz=8]'
    $born = Until 80 { (Text $herd) -match 'count: 3' }
    Ctl wait 10 | Out-Null
    # From above, so the calf is not hidden behind the cows.
    Go 14.5 103 10 0 40
    Evidence-Shot 'd6-calf'
    Note "breed: $(Text $herd), wheat left $(Chest-Count 'wheat')"
    $checks['11 breeds two colony cows with wheat from stock'] = $born -and (Chest-Count 'wheat') -lt 8
}

foreach ($k in $checks.Keys) { Note ("DEEDS337 $k " + $(if ($checks[$k]) { 'PASS' } else { 'FAIL' })) }
$ok = -not ($checks.Values -contains $false)
