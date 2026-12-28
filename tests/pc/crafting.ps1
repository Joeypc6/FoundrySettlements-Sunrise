# Modded crafting proof (#713): ../recipes/crafting-713.md. Flat world with AE2 and Powah.

$evidence = Join-Path $PSScriptRoot '../evidence/crafting'
New-Item -ItemType Directory -Force $evidence | Out-Null
$mods = @((Get-Content -LiteralPath (Join-Path $build 'native-mods.json') -Raw | ConvertFrom-Json).libraries | ForEach-Object { $_.mod })
foreach ($mod in 'foundry_settlements', 'ae2', 'powah') { if ($mods -notcontains $mod) { throw "The build lacks $mod, it holds: $($mods -join ', ')" } }
$checks = [ordered]@{}
$chest = '2 100 0'
$inscriber = '-4 100 0'
$charger = '-4 100 3'
$orb = '4 100 3'
$rod = '4 100 5'
$cell = '4 100 6'
$started = Get-Date

function Expect([string[]] $names) { foreach ($n in $names) { $checks[$n] = $false } }
function Try-Cmd([string] $c) { try { Cmd $c | Out-Null } catch { Note "setup: $_" } }
function Block-Data([string] $pos) { (Cmd "data get block $pos").chat -join ' ' }
# How many of $item a block's data holds: the count of every item compound with that id (1 where it writes none).
function Count-Item([string] $data, [string] $item) {
    $total = 0
    foreach ($m in [regex]::Matches($data, "\bid: `"$([regex]::Escape($item))`"")) {
        $depth = 0
        for ($start = $m.Index - 1; $start -ge 0; $start--) {
            if ($data[$start] -eq '}') { $depth++ } elseif ($data[$start] -eq '{') { if (-not $depth) { break }; $depth-- }
        }
        $depth = 0
        $own = ''
        for ($i = $start + 1; $i -lt $data.Length; $i++) {
            if ($data[$i] -eq '{') { $depth++ } elseif ($data[$i] -eq '}') { if (-not $depth) { break }; $depth-- } elseif (-not $depth) { $own += $data[$i] }
        }
        $total += if ($own -match '\b[Cc]ount: (\d+)') { [int] $Matches[1] } else { 1 }
    }
    $total
}
function Count-In([string] $pos, [string] $item) { Count-Item (Block-Data $pos) $item }
function Stored([string] $item) { (Count-In $chest $item) -gt 0 }
function Evidence-Shot([string] $label) { Shot $label; Copy-Item "$log.$label.png" "$evidence/$label.png" -Force }
# Polls until the block is true or the run is $seconds old.
function Await([int] $seconds, [scriptblock] $done) {
    while (-not (& $done)) {
        if (((Get-Date) - $started).TotalSeconds -gt $seconds) { Note "gave up at $seconds s"; return }
        Ctl wait 10 | Out-Null
    }
}
# A craft order's answer; one still being worked out is followed to the chat line that comes later.
function Order([string] $item, [int] $count) {
    $answer = Say "foundry craft make $item $count"
    if ($answer -notmatch 'working out') { return $answer }
    for ($i = 0; $i -lt 60; $i++) {
        $line = Ctl logs | Where-Object { $_ -match "\[CHAT\] The colony will craft $count $([regex]::Escape($item))\." } | Select-Object -Last 1
        if ($line) { Note $line; return $line }
        Ctl wait 10 | Out-Null
    }
    $answer
}

foreach ($c in 'gamerule spawn_mobs false', 'time set 1000', 'gamerule advance_time false', 'weather clear', 'difficulty peaceful', 'effect give @s minecraft:instant_health 1 4', 'gamemode creative') { Try-Cmd $c }
# The floor comes first: a player sent into empty air falls and founds the colony far below.
Try-Cmd 'fill -12 100 -12 12 108 12 minecraft:air'
Cmd 'fill -12 99 -12 12 99 12 minecraft:stone' | Out-Null
Cmd 'tp @s 0 100 0' | Out-Null
Ctl wait 40 | Out-Null
Try-Cmd 'kill @e[type=minecraft:item]'
Cmd "setblock $chest minecraft:chest" | Out-Null
Cmd 'setblock 4 100 0 minecraft:crafting_table' | Out-Null
Cmd 'setblock -2 100 0 minecraft:furnace' | Out-Null
Cmd "setblock $inscriber ae2:inscriber" | Out-Null
Cmd 'setblock -5 100 0 ae2:creative_energy_cell' | Out-Null
Cmd "setblock $charger ae2:charger" | Out-Null
Cmd 'setblock -5 100 3 ae2:creative_energy_cell' | Out-Null
Cmd "setblock $orb powah:energizing_orb" | Out-Null
Cmd "setblock $rod powah:energizing_rod_starter" | Out-Null
Cmd "setblock $cell powah:energy_cell_creative" | Out-Null
$raw = 'ae2:silicon_press', 'ae2:logic_processor_press', 'ae2:certus_quartz_dust', 'minecraft:coal 4', 'minecraft:gold_ingot 3', 'minecraft:redstone', 'ae2:certus_quartz_crystal', 'minecraft:iron_ingot 2'
for ($slot = 0; $slot -lt $raw.Count; $slot++) { Cmd "item replace block $chest container.$slot with $($raw[$slot])" | Out-Null }

Say 'foundry found CraftTest' | Out-Null
$names = @()
foreach ($i in 1..2) {
    $joined = Say 'foundry recruit'
    if ($joined -notmatch '(\w+) joined') { throw "No recruit: $joined" }
    $names += $Matches[1]
}
Say "foundry zone stockpile $chest $chest" | Out-Null
# A recruit's traits may rule a job out; the other colonist does it then.
function Priority([string[]] $works) { foreach ($n in $names) { foreach ($work in $works) { try { Say "foundry priority $n $work 1" | Out-Null } catch { Note "setup: $_" } } } }
Priority 'operate', 'craft'
# The pictures are taken from a perch above the stations, high in the frame so chat does not cover them.
Cmd 'setblock 0 104 11 minecraft:barrier' | Out-Null
Cmd 'tp @s 0.5 105 11.5 180 45' | Out-Null
# The camp must have scanned its stores and the server must have captured its recipes.
Ctl wait 200 | Out-Null
Say 'foundry recipes stats' | Out-Null
Evidence-Shot '00-setup'

# Part 1: plan, gather, smelt, three inscriber steps with a press swap, deliver.
Expect 'order accepted', 'no processor before the order', 'silicon press used', 'logic press used', 'one processor in storage', 'both presses back in storage', 'the inscriber is left without presses'
try {
    $checks['no processor before the order'] = (Stored 'ae2:silicon_press') -and -not (Stored 'ae2:logic_processor')
    $answer = Order 'ae2:logic_processor' 1
    $checks['order accepted'] = $answer -match 'will craft'
    $seen = New-Object System.Collections.Generic.List[string]
    Await 220 {
        $inside = Block-Data $inscriber
        foreach ($press in 'ae2:silicon_press', 'ae2:logic_processor_press') {
            if ((Count-Item $inside $press) -and -not ($seen.Count -and $seen[$seen.Count - 1] -eq $press)) {
                $seen.Add($press)
                Note "inscriber now holds $press"
            }
        }
        (Stored 'ae2:logic_processor') -and (Stored 'ae2:silicon_press') -and (Stored 'ae2:logic_processor_press')
    }
    Note "press order: $($seen -join ', ')"
    $checks['silicon press used'] = $seen.Contains('ae2:silicon_press')
    $checks['logic press used'] = $seen.Contains('ae2:logic_processor_press')
    $checks['one processor in storage'] = (Count-In $chest 'ae2:logic_processor') -eq 1
    $checks['both presses back in storage'] = (Count-In $chest 'ae2:silicon_press') -eq 1 -and (Count-In $chest 'ae2:logic_processor_press') -eq 1
    $checks['the inscriber is left without presses'] = (Count-In $inscriber 'ae2:silicon_press') + (Count-In $inscriber 'ae2:logic_processor_press') -eq 0
    Note (Block-Data $chest)
    Note (Block-Data $inscriber)
    Say 'foundry roster' | Out-Null
    Evidence-Shot '10-processor'
} catch { Note "part 1 stopped: $_" }

# Part 2: one charger batch.
Expect 'charger batch queued', 'charged crystal in storage'
try {
    $answer = Say 'foundry machine run ae2:charger/charged_certus_quartz_crystal 1'
    $checks['charger batch queued'] = $answer -match 'queued'
    Await 280 { Stored 'ae2:charged_certus_quartz_crystal' }
    $checks['charged crystal in storage'] = (Count-In $chest 'ae2:charged_certus_quartz_crystal') -eq 1
    Note (Block-Data $chest)
    Note (Block-Data $charger)
    Say 'foundry roster' | Out-Null
    Evidence-Shot '20-charger'
} catch { Note "part 2 stopped: $_" }

# Part 3: the second mod. One energizing orb craft, one item to a slot, two steel out.
Expect 'steel order accepted', 'two energized steel in storage', 'the orb is left empty'
try {
    $answer = Order 'powah:steel_energized' 2
    $checks['steel order accepted'] = $answer -match 'will craft'
    Await 370 { (Count-In $chest 'powah:steel_energized') -ge 2 }
    $checks['two energized steel in storage'] = (Count-In $chest 'powah:steel_energized') -eq 2
    $inside = Block-Data $orb
    $checks['the orb is left empty'] = $checks['two energized steel in storage'] -and (Count-Item $inside 'powah:steel_energized') + (Count-Item $inside 'minecraft:iron_ingot') + (Count-Item $inside 'minecraft:gold_ingot') -eq 0
    Note (Block-Data $chest)
    Note $inside
    Note (Block-Data $rod)
    Evidence-Shot '30-orb'
} catch { Note "part 3 stopped: $_" }

# Part 4: cancel a batch in a dead orb. Its ingredients leave by no face, only by hand.
Expect 'one iron and one gold in the orb', 'both cancelled ingredients back in storage', 'the cancelled orb is empty'
try {
    Cmd "setblock $cell minecraft:air" | Out-Null
    Cmd "setblock $rod minecraft:air" | Out-Null
    $answer = Say 'foundry machine run powah:energizing/energized_steel 1'
    $run = if ($answer -match 'batch (\d+) queued') { $Matches[1] } else { throw "No batch: $answer" }
    Await 430 { $inside = Block-Data $orb; (Count-Item $inside 'minecraft:iron_ingot') -and (Count-Item $inside 'minecraft:gold_ingot') }
    $inside = Block-Data $orb
    Note $inside
    $checks['one iron and one gold in the orb'] = (Count-Item $inside 'minecraft:iron_ingot') -eq 1 -and (Count-Item $inside 'minecraft:gold_ingot') -eq 1
    if (-not $checks['one iron and one gold in the orb']) { throw 'The orb was not loaded' }
    $iron = Count-In $chest 'minecraft:iron_ingot'
    $gold = Count-In $chest 'minecraft:gold_ingot'
    Say "foundry machine cancel $run" | Out-Null
    Await 470 { (Count-In $chest 'minecraft:iron_ingot') -gt $iron -and (Count-In $chest 'minecraft:gold_ingot') -gt $gold }
    $checks['both cancelled ingredients back in storage'] = (Count-In $chest 'minecraft:iron_ingot') -eq $iron + 1 -and (Count-In $chest 'minecraft:gold_ingot') -eq $gold + 1
    $inside = Block-Data $orb
    $checks['the cancelled orb is empty'] = $checks['both cancelled ingredients back in storage'] -and (Count-Item $inside 'minecraft:iron_ingot') + (Count-Item $inside 'minecraft:gold_ingot') -eq 0
    Note (Block-Data $chest)
    Note $inside
    Say 'foundry roster' | Out-Null
    Evidence-Shot '40-cancelled'
} catch { Note "part 4 stopped: $_" }

# Part 5 (#706): an order for raw materials that are not stored (iron ore in a mine zone, a tree, no coal), and a
# netherite upgrade at a smithing table.
Expect 'pickaxe order waits for the miners', 'one iron pickaxe from mined ore and a felled tree', 'no coal anywhere in storage', 'upgrade order accepted', 'netherite sword keeps its enchantment', 'template used up'
try {
    Cmd "data remove block $chest Items" | Out-Null
    Cmd 'setblock -2 100 0 minecraft:air' | Out-Null
    Cmd 'setblock -2 100 0 minecraft:furnace' | Out-Null
    Try-Cmd 'kill @e[type=minecraft:item]'
    Cmd 'setblock 4 100 -3 minecraft:smithing_table' | Out-Null
    Cmd 'fill 8 100 8 10 100 8 minecraft:iron_ore' | Out-Null
    Cmd 'fill 7 102 -10 9 104 -8 minecraft:oak_leaves' | Out-Null
    Cmd 'fill 8 100 -9 8 103 -9 minecraft:oak_log' | Out-Null
    $stock = 'minecraft:stone_pickaxe', 'minecraft:wooden_axe', 'minecraft:netherite_upgrade_smithing_template', 'minecraft:diamond_sword[minecraft:enchantments={"minecraft:sharpness":3}]', 'minecraft:netherite_ingot'
    for ($slot = 0; $slot -lt $stock.Count; $slot++) { Cmd "item replace block $chest container.$slot with $($stock[$slot])" | Out-Null }
    Priority 'mine', 'lumber', 'smith'
    Ctl wait 120 | Out-Null
    # The order follows the zones at once, before the miners start.
    Say 'foundry zone mine 8 100 8 10 100 8' | Out-Null
    Say 'foundry zone forest 6 100 -11 10 100 -7' | Out-Null
    $answer = Order 'minecraft:iron_pickaxe' 1
    $checks['pickaxe order waits for the miners'] = $answer -match 'will craft' -and $answer -match '(raw.iron|iron.ingot)'
    $answer = Order 'minecraft:netherite_sword' 1
    $checks['upgrade order accepted'] = $answer -match 'will craft'
    $deadline = [int] ((Get-Date) - $started).TotalSeconds + 200
    Await $deadline { (Stored 'minecraft:iron_pickaxe') -and (Stored 'minecraft:netherite_sword') }
    $data = Block-Data $chest
    Note $data
    $checks['one iron pickaxe from mined ore and a felled tree'] = (Count-Item $data 'minecraft:iron_pickaxe') -eq 1
    $checks['no coal anywhere in storage'] = (Count-Item $data 'minecraft:coal') -eq 0
    $checks['netherite sword keeps its enchantment'] = (Count-Item $data 'minecraft:netherite_sword') -eq 1 -and $data -match 'sharpness"?: 3'
    $checks['template used up'] = $checks['netherite sword keeps its enchantment'] -and (Count-Item $data 'minecraft:netherite_upgrade_smithing_template') -eq 0
    Say 'foundry roster' | Out-Null
    Say 'foundry zones' | Out-Null
    Evidence-Shot '50-raw-and-smithing'
} catch { Note "part 5 stopped: $_" }

# Part 6 (#706): campfire cooking, a potion order that has its bottles and blaze powder crafted, and lava as fuel.
Expect 'kelp order accepted', 'two dried kelp off the campfire', 'bottles crafted for the potion order', 'blaze powder crafted for the potion order', 'iron order accepted', 'two iron ingots smelted on lava'
try {
    Cmd "data remove block $chest Items" | Out-Null
    # No furnace yet, so the kelp has only the campfire to go to.
    Cmd 'setblock -2 100 0 minecraft:air' | Out-Null
    Try-Cmd 'kill @e[type=minecraft:item]'
    Cmd 'setblock -4 100 -4 minecraft:campfire' | Out-Null
    Cmd 'setblock 0 100 -5 minecraft:brewing_stand' | Out-Null
    Cmd 'setblock 0 100 -7 minecraft:water_cauldron[level=3]' | Out-Null
    # Bread is stocked so nobody eats the kelp the check counts.
    $stock = 'minecraft:kelp 2', 'minecraft:bread 16', 'minecraft:glass 6', 'minecraft:blaze_rod'
    for ($slot = 0; $slot -lt $stock.Count; $slot++) { Cmd "item replace block $chest container.$slot with $($stock[$slot])" | Out-Null }
    Ctl wait 120 | Out-Null
    $answer = Order 'minecraft:dried_kelp' 2
    $checks['kelp order accepted'] = $answer -match 'will craft'
    Say 'foundry brew healing 2' | Out-Null
    $deadline = [int] ((Get-Date) - $started).TotalSeconds + 150
    Await $deadline { (Count-In $chest 'minecraft:dried_kelp') -ge 2 -and (Count-In $chest 'minecraft:glass_bottle') -ge 3 -and (Stored 'minecraft:blaze_powder') }
    $data = Block-Data $chest
    Note $data
    $checks['two dried kelp off the campfire'] = (Count-Item $data 'minecraft:dried_kelp') -eq 2
    $checks['bottles crafted for the potion order'] = (Count-Item $data 'minecraft:glass_bottle') -ge 3
    $checks['blaze powder crafted for the potion order'] = (Count-Item $data 'minecraft:blaze_powder') -ge 1
    Say 'foundry brew' | Out-Null
    Cmd 'setblock -2 100 0 minecraft:furnace' | Out-Null
    Cmd "item replace block $chest container.20 with minecraft:raw_iron 2" | Out-Null
    Cmd "item replace block $chest container.21 with minecraft:lava_bucket" | Out-Null
    # The camp looks around again before it knows the furnace.
    Ctl wait 120 | Out-Null
    $answer = Order 'minecraft:iron_ingot' 2
    $checks['iron order accepted'] = $answer -match 'will craft'
    $deadline = [int] ((Get-Date) - $started).TotalSeconds + 90
    Await $deadline { (Count-In $chest 'minecraft:iron_ingot') -ge 2 }
    $data = Block-Data $chest
    Note $data
    $furnace = Block-Data '-2 100 0'
    Note $furnace
    # 20000 ticks is a lava bucket's burn.
    $checks['two iron ingots smelted on lava'] = (Count-Item $data 'minecraft:iron_ingot') -eq 2 -and $furnace -match 'lit_total_time: 20000'
    Note (Block-Data '-4 100 -4')
    Say 'foundry roster' | Out-Null
    Evidence-Shot '60-campfire-potion-lava'
} catch { Note "part 6 stopped: $_" }

foreach ($k in $checks.Keys) { Note ("CRAFT $k " + $(if ($checks[$k]) { 'PASS' } else { 'FAIL' })) }
$ok = -not ($checks.Values -contains $false)
