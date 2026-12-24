# Look at the weapon, animal and boss art in the game (#360, #388, #496, #237), dot-sourced by the maintainer's game
# driver in -Mode scenario. The checks prove the content loads; the shots are for a person to judge.

$evidence = Join-Path $PSScriptRoot '../evidence/art-360-388-496'
New-Item -ItemType Directory -Force $evidence | Out-Null
$checks = [ordered]@{}
$ns = 'foundry_settlements'
$weapons = 'knife', 'gladius', 'longsword', 'ikwa', 'spear', 'axe', 'breach_axe', 'club', 'mace', 'warhammer'
$bows = 'short_bow', 'recurve_bow', 'greatbow'
$materials = 'steel', 'plasteel', 'uranium', 'jade', 'gold'

# A Foundry bow is a vanilla bow with its own model and profile.
function Bow-Item([string] $name) { "minecraft:bow[minecraft:item_model=`"${ns}:$name`",minecraft:custom_data={${ns}:{weapon_profile:`"${ns}:$name`"}}]" }
function Try-Cmd([string] $c) { try { Cmd $c | Out-Null } catch { Note "setup: $_" } }
function Evidence-Shot([string] $label) { Shot $label; Copy-Item "$log.$label.png" "$evidence/$label.png" -Force }
function Placed([string] $pos, [string] $state) {
    try { Cmd "setblock $pos $state" | Out-Null; Cmd "execute if block $pos $state" | Out-Null; $true } catch { Note "$state at ${pos}: $_"; $false }
}
function Look-At([double] $x, [double] $y, [double] $z, [double] $yaw, [double] $pitch, [string] $label) {
    Go $x $y $z $yaw $pitch
    Ctl wait 10 | Out-Null
    Evidence-Shot $label
}

foreach ($c in 'gamerule spawn_mobs false', 'time set noon', 'gamerule advance_time false', 'weather clear', 'difficulty peaceful', 'gamemode creative') { Try-Cmd $c }
Cmd 'tp @s 0 101 0' | Out-Null
Ctl wait 40 | Out-Null
Ctl wait-ready | Out-Null
Try-Cmd 'fill -20 100 -20 20 108 20 minecraft:air'
Try-Cmd 'fill -20 99 -20 20 99 20 minecraft:smooth_stone'

# #496, the inventory: a chest for each material, its last seven slots the vanilla tools for size and angle.
$vanilla = 'iron_sword', 'iron_axe', 'iron_spear', 'trident', 'mace', 'bow', 'diamond_sword'
for ($m = 0; $m -lt $materials.Count; $m++) {
    $x = 2 * $m - 4
    Cmd "setblock $x 100 -4 minecraft:chest[facing=south]" | Out-Null
    $slot = 0
    foreach ($weapon in $weapons) { Cmd "item replace block $x 100 -4 container.$slot with ${ns}:$($materials[$m])_$weapon" | Out-Null; $slot++ }
    foreach ($bow in $bows) { Cmd "item replace block $x 100 -4 container.$slot with $(Bow-Item $bow)" | Out-Null; $slot++ }
    $slot = 18
    foreach ($item in $vanilla) { Try-Cmd "item replace block $x 100 -4 container.$slot with minecraft:$item"; $slot++ }
    $data = (Cmd "data get block $x 100 -4").chat -join ' '
    $checks["#496 ten $($materials[$m]) weapons"] = @($weapons | Where-Object { -not $data.Contains("`"${ns}:$($materials[$m])_$_`"") }).Count -eq 0
    $checks["#237 three bows beside the $($materials[$m]) weapons"] = @($bows | Where-Object { -not $data.Contains("${ns}:$_") }).Count -eq 0
    Go $x 100 -2 180 40
    Ctl interact $x 100 -4 | Out-Null
    Ctl wait 10 | Out-Null
    Evidence-Shot "10-inventory-$($materials[$m])"
    Ctl close | Out-Null
}

# #496, the hand: every shape once, a new material each time, then the vanilla sword and axe.
Go 0 100 8 0 0
$held = @(for ($i = 0; $i -lt $weapons.Count; $i++) { "${ns}:$($materials[$i % $materials.Count])_$($weapons[$i])" }) + 'minecraft:iron_sword', 'minecraft:iron_axe'
foreach ($item in $held) {
    Cmd "item replace entity @s weapon.mainhand with $item" | Out-Null
    Ctl wait 15 | Out-Null
    Evidence-Shot "20-hand-$($item.Split(':')[1])"
}

# #237: the bows at rest and drawn, first the vanilla one.
Cmd 'item replace entity @s weapon.offhand with minecraft:arrow 16' | Out-Null
foreach ($bow in @('bow') + $bows) {
    $item = if ($bow -eq 'bow') { 'minecraft:bow' } else { Bow-Item $bow }
    Cmd "item replace entity @s weapon.mainhand with $item" | Out-Null
    Ctl wait 15 | Out-Null
    Evidence-Shot "25-$bow-rest"
    Ctl mouse right down | Out-Null
    Ctl wait 25 | Out-Null
    Evidence-Shot "26-$bow-drawn"
    # Another item in hand lets the bow down without a shot.
    Cmd 'item replace entity @s weapon.mainhand with minecraft:stick' | Out-Null
    Ctl mouse right up | Out-Null
}
Try-Cmd 'item replace entity @s weapon.offhand with minecraft:air'

# #237: the damage types of the table; a breach axe cuts, so gold's sharp factor applies.
Cmd "item replace entity @s weapon.mainhand with ${ns}:gold_breach_axe" | Out-Null
Ctl wait 10 | Out-Null
$attack = (Cmd 'attribute @s minecraft:attack_damage get').chat -join ' '
Note $attack
$checks['#237 the gold breach axe has the sharp factor'] = $attack -match '\b1\.46'

# #496, others: armour stands hold every shape in a row beside a vanilla sword.
Try-Cmd 'item replace entity @s weapon.mainhand with minecraft:air'
$row = @($weapons | ForEach-Object { "${ns}:steel_$_" }) + 'minecraft:iron_sword'
for ($i = 0; $i -lt $row.Count; $i++) {
    Cmd "summon minecraft:armor_stand $($i - 5).5 100 14.5 {ShowArms:1b,Rotation:[180f,0f],equipment:{mainhand:{id:`"$($row[$i])`",count:1}}}" | Out-Null
}
$row = @('minecraft:bow') + @($bows | ForEach-Object { Bow-Item $_ })
for ($i = 0; $i -lt $row.Count; $i++) {
    Cmd "summon minecraft:armor_stand $(2 * $i - 3).5 100 18.5 {ShowArms:1b,Rotation:[180f,0f],Tags:[`"bow$i`"]}" | Out-Null
    Cmd "item replace entity @e[tag=bow$i,limit=1] weapon.mainhand with $($row[$i])" | Out-Null
}
Look-At -2 100 10.5 0 5 '30-stands-left'
Look-At 3 100 10.5 0 5 '31-stands-right'
Look-At 0.5 100 15.5 0 5 '32-stands-bows'
Try-Cmd 'kill @e[type=minecraft:armor_stand]'

# #360: the animal blocks, with prison furniture and hay as neighbours.
$animal = [ordered]@{
    'feed trough' = "-6 100 14 ${ns}:feed_trough"; 'feeding spot' = "-4 100 14 ${ns}:feeding_spot"; 'sleeping spot' = "-2 100 14 ${ns}:animal_sleeping_spot"
    'small animal bed' = "0 100 14 ${ns}:animal_bed"; 'food trough' = "2 100 14 ${ns}:food_trough"
}
foreach ($name in $animal.Keys) {
    $words = $animal[$name].Split(' ')
    $checks["#360 $name stands"] = Placed ($words[0..2] -join ' ') $words[3]
}
Cmd 'setblock 4 100 14 minecraft:hay_block' | Out-Null
# The big beds are laid by their items, cell by cell, as a player lays them.
foreach ($bed in @{ item = 'medium_animal_bed'; x = -10; cells = 4 }, @{ item = 'large_animal_bed'; x = 10; cells = 9 }) {
    Go $bed.x 100 9 0 45
    Cmd "item replace entity @s weapon.mainhand with ${ns}:$($bed.item)" | Out-Null
    Ctl wait 5 | Out-Null
    Ctl interact $bed.x 99 12 | Out-Null
    Ctl wait 10 | Out-Null
    $cells = 0
    foreach ($dx in -3..3) { foreach ($z in 9..16) { if ((Ctl block ($bed.x + $dx) 100 $z) -match "${ns}:$($bed.item)") { $cells++ } } }
    $checks["#360 $($bed.item) lies on $($bed.cells) blocks"] = $cells -eq $bed.cells
    Look-At $bed.x 102 7 0 40 "40-$($bed.item)"
}
Look-At -5 101 11 0 35 '41-feeding-blocks'
Look-At 0 101 11 0 35 '42-beds-and-troughs'
Look-At -4 102 14.5 0 90 '43-from-above'

# #360 and #388, the items: oil, guano, jelly and the page icons in one chest.
Cmd 'setblock 8 100 -4 minecraft:chest[facing=south]' | Out-Null
$slot = 0
foreach ($item in 'volatile_oil', 'guano', 'hive_jelly', 'medicine', 'steel') { Cmd "item replace block 8 100 -4 container.$slot with ${ns}:$item" | Out-Null; $slot++ }
Go 8 100 -2 180 40
Ctl interact 8 100 -4 | Out-Null
Ctl wait 10 | Out-Null
Evidence-Shot '50-items'
Ctl close | Out-Null

# #388: the remains from the front, the side and behind.
$x = -14
foreach ($boss in 'dragon', 'wither', 'warden') {
    $checks["#388 $boss remains stand"] = Placed "$x 100 -14" "${ns}:boss_remains[boss=$boss]"
    Look-At ($x + 0.5) 100.5 -16.5 0 35 "60-$boss-front"
    Look-At ($x + 2.5) 100.5 -15.5 45 35 "61-$boss-side"
    Look-At ($x + 0.5) 100.5 -10.5 180 35 "62-$boss-back"
    $x += 6
}

# #388: the page icons, in the Animals tab and on the golem page, and #237: a guard takes up a spear.
Go 0 100 0 180 0
Say 'foundry found ArtTest' | Out-Null
$joined = Say 'foundry recruit'
if ($joined -notmatch '(\w+) joined') { throw "No recruit: $joined" }
$who = $Matches[1]
Cmd 'setblock 0 100 4 minecraft:chest' | Out-Null
Cmd "item replace block 0 100 4 container.0 with ${ns}:steel_spear" | Out-Null
Say 'foundry zone stockpile 0 100 4 0 100 4' | Out-Null
Say "foundry priority $who guard 1" | Out-Null
foreach ($page in 'herd', 'golems') {
    Cmd "foundry menu $page" | Out-Null
    Ctl wait 20 | Out-Null
    $open = Ctl screen
    $checks["#388 the $page page opens"] = $open -match 'foundry|Foundry'
    Evidence-Shot "70-page-$page"
    Ctl close | Out-Null
}
$armed = $false
foreach ($poll in 1..60) {
    try { $armed = ((Cmd "data get entity @e[type=${ns}:colonist,limit=1] equipment.mainhand.id").chat -join ' ').Contains("${ns}:steel_spear") } catch { }
    if ($armed) { break }
    Ctl wait 20 | Out-Null
}
$checks['#237 a guard takes the spear from stock'] = $armed
$at = (Cmd "data get entity @e[type=${ns}:colonist,limit=1] Pos").chat -join ' '
if ($at -match '\[(-?[\d.]+)d?, (-?[\d.]+)d?, (-?[\d.]+)d?\]') { Look-At ([double] $Matches[1]) ([double] $Matches[2]) ([double] $Matches[3] + 2.5) 180 10 '80-guard' }

# A texture or model the game cannot find is named in its log.
$missing = @(Get-Content "$env:APPDATA\sunrise\logs\latest.log" | Where-Object { $_ -match 'foundry_settlements' -and $_ -match 'texture|model|sprite' -and $_ -match 'missing|not found|cannot|could not|failed' })
$missing | Select-Object -First 10 | ForEach-Object { Note "log: $_" }
$checks['no missing Foundry texture or model'] = $missing.Count -eq 0

foreach ($k in $checks.Keys) { Note ("ART $k " + $(if ($checks[$k]) { 'PASS' } else { 'FAIL' })) }
Note 'LOOK the shots in evidence/art-360-388-496 are for a person: shapes, shading, size beside vanilla.'
$ok = -not ($checks.Values -contains $false)
