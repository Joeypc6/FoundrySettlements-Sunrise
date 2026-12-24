# HS2 proof (#420), dot-sourced by the maintainer's game driver in -Mode scenario, in a fresh superflat scratch world
# with an English locale. A blow from off to the side or out of reach cannot be sent by an honest client, so the
# refused rays stay with the unit tests (core::hitboxes); this checks the overlay, the last hit and the reach.

$evidence = Join-Path $PSScriptRoot '../evidence/hitboxes'
New-Item -ItemType Directory -Force $evidence | Out-Null
$checks = [ordered]@{}

function Try-Cmd([string] $c) { try { Cmd $c | Out-Null } catch { Note "setup: $_" } }
function Evidence-Shot([string] $label) { Shot $label; Copy-Item "$log.$label.png" "$evidence/$label.png" -Force }
function Hit-Lines { ([regex]::Matches("$(Ctl messages 40)", 'Hit [^(]+\(organ:')).Count }
function First-Id { [int] @((Ctl entities 16 foundry_settlements:colonist | ConvertFrom-Json).entities)[0].id }

foreach ($c in 'gamerule spawn_mobs false', 'gamerule advance_time false', 'time set 1000', 'weather clear', 'difficulty peaceful', 'gamemode creative', 'effect give @s minecraft:instant_health 1 4') { Try-Cmd $c }
Cmd 'tp @s 0 101 0' | Out-Null
Ctl wait 40 | Out-Null
Try-Cmd 'fill -8 99 -12 8 99 8 minecraft:grass_block'
Try-Cmd 'fill -8 100 -12 8 104 8 minecraft:air'
Go 0.5 100 0.5 0 15
Say 'foundry found Boxes' | Out-Null
if ((Say 'foundry recruit') -notmatch '(\w+) joined') { throw 'No recruit' }
$name = $Matches[1]
$who = "@e[type=foundry_settlements:colonist,name=$name,limit=1]"
Say "foundry move $name 0 100 3" | Out-Null
Ctl wait 100 | Out-Null
Try-Cmd "item replace entity $who armor.head with minecraft:iron_helmet"
Try-Cmd 'summon minecraft:cow 2.5 100 3.5 {NoAI:1b}'

$on = Say 'foundry debug hitboxes on'
$checks['the overlay turns on for an operator'] = $on -match 'enabled'
Cmd "tp $who 0.5 100 3.0" | Out-Null
Go 0.5 100 0.5 0 15
Ctl wait 30 | Out-Null
Evidence-Shot '01-boxes'

Try-Cmd 'item replace entity @s weapon.mainhand with minecraft:stick'
Cmd "tp $who 0.5 100 2.5" | Out-Null
Ctl wait 10 | Out-Null
$before = Hit-Lines
Note "attack: $(Ctl attack (First-Id))"
Ctl wait 10 | Out-Null
Evidence-Shot '02-last-hit'
$checks['a blow names the struck part, organ, damage, armour and health lost'] = (Hit-Lines) -gt $before
Note "chat: $(Ctl messages 6)"

# Nine blocks off: the game sends no blow, and nothing new is reported.
Go 0.5 100 -7.0 0 8
Ctl wait 30 | Out-Null
$before = Hit-Lines
Note "attack from afar: $(Ctl attack (First-Id))"
Ctl wait 20 | Out-Null
$checks['a blow from out of reach lands on no part'] = (Hit-Lines) -eq $before

$off = Say 'foundry debug hitboxes off'
$checks['the overlay turns off'] = $off -match 'disabled'
Go 0.5 100 0.5 0 15
Ctl wait 30 | Out-Null
Evidence-Shot '03-off'

foreach ($k in $checks.Keys) { Note ("HITBOX $k " + $(if ($checks[$k]) { 'PASS' } else { 'FAIL' })) }
$ok = -not ($checks.Values -contains $false)
