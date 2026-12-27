# Colonists work the crafting stations (#337): crafting table, stonecutter, furnace, blast furnace, loom, anvil,
# smithing table, brewing stand and enchanting table, each from its own command. Fresh superflat world; every check reads
# the server: what the stockpile and the furnaces hold, and that a colonist stood at the station.

$evidence = Join-Path $PSScriptRoot '../evidence/actions'
New-Item -ItemType Directory -Force $evidence | Out-Null
$checks = [ordered]@{}
$started = Get-Date
$chest = '0 100 6'
# x, z and block. An arc far from the stockpile with 7 or more between neighbours, so a colonist comes within its 3.5-block
# working reach of a station only to work there; all within 16 of the centre, as far as the camp looks for one.
$stations = [ordered]@{
    crafting_table = @(-16, 6, 'minecraft:crafting_table'); stonecutter = @(-16, -2, 'minecraft:stonecutter'); furnace = @(-14, -10, 'minecraft:furnace')
    blast_furnace = @(-7, -15, 'minecraft:blast_furnace'); loom = @(0, -16, 'minecraft:loom'); anvil = @(7, -15, 'minecraft:anvil')
    smithing_table = @(14, -10, 'minecraft:smithing_table'); brewing_stand = @(16, -2, 'minecraft:brewing_stand'); enchanting_table = @(16, 6, 'minecraft:enchanting_table')
}
function Spot([string] $k) { "$($stations[$k][0]) 100 $($stations[$k][1])" }
function Station-Shot([string] $k) {
    $x = $stations[$k][0] + 0.5
    $z = $stations[$k][1] + 4.5
    Try-Cmd "setblock $($stations[$k][0]) 102 $($stations[$k][1] + 4) minecraft:glass"
    Cmd "tp @s $x 103 $z 180 35" | Out-Null
    Ctl tp $x 103 $z | Out-Null
    Ctl look 180 35 | Out-Null
    Ctl wait 2 | Out-Null
    Evidence-Shot "st-$k"
}

function Try-Cmd([string] $c) { try { Cmd $c | Out-Null } catch { Note "setup: $_" } }
function Evidence-Shot([string] $label) { Shot $label; Copy-Item "$log.$label.png" "$evidence/$label.png" -Force }
function Text([string] $c) { (Ctl command $c | ConvertFrom-Json).chat -join ' ' }
function Block-Items([string] $pos) { Text "data get block $pos Items" }
# How many of $item a container's data holds (1 for a compound that writes no count).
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

foreach ($c in 'gamerule spawn_mobs false', 'gamerule advance_time false', 'time set 1000', 'weather clear', 'difficulty peaceful', 'gamemode creative') { Try-Cmd $c }
Try-Cmd 'fill -24 100 -16 24 108 12 minecraft:air'
Cmd 'fill -24 99 -16 24 99 12 minecraft:stone' | Out-Null
Cmd 'tp @s 0 100 0' | Out-Null
Ctl wait 40 | Out-Null
Try-Cmd 'kill @e[type=minecraft:item]'
Cmd "setblock $chest minecraft:chest" | Out-Null
foreach ($k in $stations.Keys) { Cmd "setblock $(Spot $k) $($stations[$k][2])" | Out-Null }
# The brewer fills its bottles from water near the stand.
Cmd 'setblock 16 99 -4 minecraft:water' | Out-Null
$raw = 'oak_planks 8', 'andesite', 'cobblestone 8', 'coal 8', 'white_banner', 'red_dye', 'diamond_pickaxe[damage=1200]',
    'diamond 4', 'diamond_sword', 'netherite_ingot', 'netherite_upgrade_smithing_template', 'glass_bottle 3', 'nether_wart',
    'sugar', 'blaze_powder', 'iron_sword', 'lapis_lazuli 3'
for ($slot = 0; $slot -lt $raw.Count; $slot++) { Cmd "item replace block $chest container.$slot with minecraft:$($raw[$slot])" | Out-Null }

Say 'foundry found Stations' | Out-Null
$names = @()
foreach ($i in 1..3) {
    $joined = Say 'foundry recruit'
    if ($joined -notmatch '(\w+) joined') { throw "No recruit: $joined" }
    $names += $Matches[1]
}
Say "foundry zone stockpile $chest $chest" | Out-Null
foreach ($n in $names) {
    Say "foundry needs $n 100 100" | Out-Null
    foreach ($work in 'craft', 'tailor', 'smith') { Say "foundry priority $n $work 1" | Out-Null }
}
Cmd 'setblock 0 104 9 minecraft:barrier' | Out-Null
Cmd 'tp @s 0.5 105 9.5 180 35' | Out-Null
# The camp must have scanned its stores and stations, and the server must have captured its recipes.
Ctl wait 200 | Out-Null
Evidence-Shot 'st-setup'

$orders = 'foundry craft make minecraft:chest 1', 'foundry craft make minecraft:andesite_slab 2', 'foundry smelt minecraft:cobblestone 8',
    'foundry loom stripe_bottom red 1', 'foundry smith repair diamond_pickaxe 1', 'foundry smith upgrade diamond_sword 1',
    'foundry brew swiftness 1', 'foundry enchant iron_sword 1 1'
foreach ($o in $orders) { Say $o | Out-Null }

$near = @{}
foreach ($k in $stations.Keys) { $near[$k] = $false }
$seen = @{ furnace = $false; blast = $false; ordered = $false }
$done = [ordered]@{}
foreach ($c in 'crafting_table', 'stonecutter', 'furnace', 'blast_furnace', 'loom', 'anvil', 'smithing_table', 'brewing_stand', 'enchanting_table') { $done[$c] = $false }
while (((Get-Date) - $started).TotalSeconds -lt 430 -and ($done.Values -contains $false)) {
    foreach ($n in $names) {
        $t = Text "data get entity @e[type=foundry_settlements:colonist,name=$n,limit=1] Pos"
        if ($t -notmatch '\[([-\d.E]+)d, ([-\d.E]+)d, ([-\d.E]+)d\]') { continue }
        $x = [double] $Matches[1]; $z = [double] $Matches[3]
        foreach ($k in $stations.Keys) {
            $dx = $x - $stations[$k][0] - 0.5
            $dz = $z - $stations[$k][1] - 0.5
            if (-not $near[$k] -and [math]::Sqrt($dx * $dx + $dz * $dz) -le 3.5) {
                $near[$k] = $true
                Note "$n at $k, $([math]::Round($x, 1)) $([math]::Round($z, 1))"
                Station-Shot $k
            }
        }
    }
    $furnace = Block-Items (Spot 'furnace')
    $blast = Block-Items (Spot 'blast_furnace')
    if ($furnace -match 'minecraft:cobblestone') { $seen.furnace = $true }
    if ($blast -match 'minecraft:raw_iron') { $seen.blast = $true }
    # The furnace is busy with the cobblestone by now, so the iron, stocked only now, has only the blast furnace to go to.
    if ($seen.furnace -and -not $seen.ordered) {
        Cmd "item replace block $chest container.26 with minecraft:raw_iron" | Out-Null
        Say 'foundry smelt minecraft:raw_iron 1' | Out-Null
        $seen.ordered = $true
    }
    $data = Block-Items $chest
    $done.crafting_table = (Count-Item $data 'minecraft:chest') -ge 1 -and (Count-Item $data 'minecraft:oak_planks') -eq 0
    $done.stonecutter = (Count-Item $data 'minecraft:andesite_slab') -eq 2 -and (Count-Item $data 'minecraft:andesite') -eq 0
    $done.furnace = $seen.furnace -and (Count-Item $data 'minecraft:stone') -ge 1
    $done.blast_furnace = $seen.blast -and (Count-Item $data 'minecraft:iron_ingot') -ge 1
    $done.loom = $data -match 'banner_patterns'
    $damage = if ($data -match 'minecraft:damage"?: (\d+)') { [int] $Matches[1] } else { 0 }
    $done.anvil = (Count-Item $data 'minecraft:diamond_pickaxe') -eq 1 -and $damage -lt 1200 -and (Count-Item $data 'minecraft:diamond') -lt 4
    $done.smithing_table = (Count-Item $data 'minecraft:netherite_sword') -eq 1
    $done.brewing_stand = $data -match 'potion_contents[^}]*swiftness' -and (Count-Item $data 'minecraft:glass_bottle') -eq 0
    $done.enchanting_table = $data -match 'minecraft:sharpness' -and (Count-Item $data 'minecraft:lapis_lazuli') -lt 3
    Ctl wait 1 | Out-Null
}
Cmd 'tp @s 0.5 105 9.5 180 35' | Out-Null
Ctl wait 10 | Out-Null
Evidence-Shot 'st-end'
Note "stockpile at the end: $(Block-Items $chest)"
Note "furnace: $(Block-Items (Spot 'furnace')) | blast furnace: $(Block-Items (Spot 'blast_furnace'))"
Note "jobs: $(Say 'foundry jobs') | smelt: $(Say 'foundry smelt') | smith: $(Say 'foundry smith')"
foreach ($k in $done.Keys) {
    $checks["$k makes its item"] = $done[$k]
    $checks["$k has a colonist at it"] = $near[$k]
}
foreach ($k in $checks.Keys) { Note ("STATIONS337 $k " + $(if ($checks[$k]) { 'PASS' } else { 'FAIL' })) }
$ok = -not ($checks.Values -contains $false)
