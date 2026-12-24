# Part hits, damage types and raider bodies (#93, #218), dot-sourced by the maintainer's game driver in -Mode scenario,
# in a fresh superflat scratch world with an English locale. Outlines, limps and lying down are checked on screenshots.

$evidence = Join-Path $PSScriptRoot '../evidence/injuries'
New-Item -ItemType Directory -Force $evidence | Out-Null
$checks = [ordered]@{}

function Try-Cmd([string] $c) { try { Cmd $c | Out-Null } catch { Note "setup: $_" } }
function Evidence-Shot([string] $label) { Shot $label; Copy-Item "$log.$label.png" "$evidence/$label.png" -Force }
function Chat { "$(Ctl messages 60)" }
function Hits([string] $part) { ([regex]::Matches((Chat), "(?i)Hit $part[^(]*\(organ:")).Count }
function Sel([string] $n) { "@e[type=foundry_settlements:colonist,name=$n,limit=1]" }
function Pos-Of([string] $selector) {
    $text = (Cmd "data get entity $selector Pos").chat -join ' '
    if ($text -notmatch '\[(-?[\d.E-]+)d, (-?[\d.E-]+)d, (-?[\d.E-]+)d\]') { throw "No position: $text" }
    , @([double] $Matches[1], [double] $Matches[2], [double] $Matches[3])
}
# The target faces north, so its left side is west of its centre.
function Strike-At([double[]] $at, [double] $west, [double] $up) {
    Ctl look-at ($at[0] - $west) ($at[1] + $up) $at[2] | Out-Null
    Ctl attack | Out-Null
    Ctl wait 25 | Out-Null
}

foreach ($c in 'gamerule spawn_mobs false', 'gamerule advance_time false', 'time set 1000', 'weather clear', 'difficulty easy', 'gamemode creative', 'effect give @s minecraft:instant_health 1 4') { Try-Cmd $c }
Cmd 'tp @s 0 101 0' | Out-Null
Ctl wait 40 | Out-Null
Try-Cmd 'fill -20 99 -20 20 99 40 minecraft:stone'
Try-Cmd 'fill -20 100 -20 20 112 40 minecraft:air'
Go 0.5 100 0.5 0 15
Say 'foundry found Wounds' | Out-Null
Cmd 'effect give @s minecraft:resistance 600 4 true' | Out-Null
if ((Say 'foundry recruit') -notmatch '(\w+) joined') { throw 'No recruit' }
$ada = $Matches[1]
Say "foundry needs $ada 100 100" | Out-Null
Try-Cmd "data merge entity $(Sel $ada) {NoAI:1b}"
Cmd "tp $(Sel $ada) 0.5 100 3.5 180 0" | Out-Null
Try-Cmd "item replace entity $(Sel $ada) armor.head with minecraft:iron_helmet"
Try-Cmd 'summon minecraft:cow 3.5 100 4.5 {NoAI:1b}'
Say 'foundry debug hitboxes on' | Out-Null
Ctl wait 30 | Out-Null
Evidence-Shot '01-outlines-helmet'

Try-Cmd 'item replace entity @s weapon.mainhand with minecraft:stick'
Go 0.5 100 1.5 0 15
$ada0 = Pos-Of (Sel $ada)
$before = Hits 'left arm'
Strike-At $ada0 0.31 1.18
Evidence-Shot '02-left-arm'
$checks['a punch on the left arm is reported on the left arm'] = (Hits 'left arm') -gt $before
$checks['the body sheet shows the wound on that arm'] = (Say "foundry body list $ada") -match 'Arm Left:'

Try-Cmd "item replace entity $(Sel $ada) armor.head with minecraft:air"
Ctl wait 20 | Out-Null
$before = Hits 'left eye'
Strike-At $ada0 0.09 1.76
$checks['a punch on the face lands on that eye'] = (Hits 'left eye') -gt $before

Say "foundry body hit $ada frostbite 10 left_hand" | Out-Null
Say "foundry body hit $ada bomb 60 left_arm" | Out-Null
$sheet = Say "foundry body list $ada"
Note $sheet
$checks['frostbite shows on the hand or a finger'] = $sheet -match '(Hand|Finger) Left: Frostbite'
$checks['the bomb tears the arm off or cracks it'] = $sheet -match 'stump|Arm Left: Bomb'
Evidence-Shot '03-frostbite-bomb'
Cmd "tp $(Sel $ada) -12 100 -12" | Out-Null
Try-Cmd 'kill @e[type=minecraft:cow]'

$spawned = Say 'foundry debug raider barbarian melee'
Note $spawned
$foe = '@e[tag=foundry_raid_probe,limit=1]'
Try-Cmd "data merge entity $foe {NoAI:1b,PersistenceRequired:1b}"
Cmd "tp $foe 0.5 100 3.5 180 0" | Out-Null
Go 0.5 100 1.5 0 30
$at = Pos-Of $foe
$before = (Hits '(left|right) (leg|foot)')
foreach ($n in 1..6) { Strike-At $at 0.11 0.45 }
Note (Chat)
$checks['blows on a raider name its legs or feet'] = (Hits '(left|right) (leg|foot)') -gt $before
Try-Cmd "data merge entity $foe {NoAI:0b}"
Ctl wait 30 | Out-Null
Evidence-Shot '04-raider-limp-or-down'
$checks['the raider lives on with wounded legs'] = ((Cmd "data get entity $foe Health").chat -join ' ') -match '[1-9][\d.]*f'

$before = Hits ''
$at = Pos-Of $foe
Cmd "tp $foe $($at[0]) $($at[1] + 8) $($at[2])" | Out-Null
Ctl wait 60 | Out-Null
$checks['an eight block fall wounds the raider body'] = (Hits '') -gt $before

Try-Cmd "data merge entity $foe {NoAI:1b}"
Cmd "tp $foe 0.5 100 6.5 180 0" | Out-Null
Try-Cmd 'item replace entity @s weapon.mainhand with minecraft:bow[minecraft:enchantments={"minecraft:flame":1}]'
Try-Cmd 'give @s minecraft:arrow 16'
Go 0.5 100 0.5 0 5
$at = Pos-Of $foe
$before = Hits ''
Ctl look-at $at[0] ($at[1] + 1.2) $at[2] | Out-Null
Ctl mouse right down | Out-Null
Ctl wait 25 | Out-Null
Ctl mouse right up | Out-Null
Ctl wait 30 | Out-Null
Evidence-Shot '05-burning-arrow'
$checks['a burning arrow names the struck part'] = (Hits '') -gt $before
Try-Cmd "kill $foe"

foreach ($n in 1..23) { Say 'foundry recruit' | Out-Null }
$raid = Say 'foundry debug raid now 24'
Note $raid
Ctl wait 400 | Out-Null
$tick = (Cmd 'tick query').chat -join ' '
Note $tick
Evidence-Shot '06-raid-24'
$checks['a raid on 24 colonists keeps 20 ticks a second'] = $raid -match 'started' -and $tick -match 'per tick: ([\d.]+) ?ms' -and [double] $Matches[1] -lt 50
Say 'foundry debug hitboxes off' | Out-Null

foreach ($k in $checks.Keys) { Note ("INJURIES $k " + $(if ($checks[$k]) { 'PASS' } else { 'FAIL' })) }
$ok = -not ($checks.Values -contains $false)
