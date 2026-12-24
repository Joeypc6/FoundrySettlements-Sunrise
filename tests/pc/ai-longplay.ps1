# Long play test of colonist behaviour (#680), dot-sourced by the maintainer's game driver in -Mode scenario.
# Same colony every time: 10 colonists, stocked chests, fields, one house order, one upgrade, a cave with
# monsters below, a cliff and a pit. One day, one night and the next morning, then the `/foundry debug ai` table.

if (-not $env:FOUNDRY_AI_LABEL) { throw 'Set FOUNDRY_AI_LABEL to name the table, for example main or wave23' }
$label = $env:FOUNDRY_AI_LABEL
# The driver's tree is what was built, which is not always the tree this script lies in.
$built = if ($drv.tree) { $drv.tree } else { $PSScriptRoot }
$revision = "$(git -C $built rev-parse HEAD)$(if (git -C $built status --porcelain -- src data assets sunrise-mod.toml) { ' with local changes' })"
$evidence = Join-Path $PSScriptRoot '../evidence/ai-longplay'
New-Item -ItemType Directory -Force $evidence | Out-Null
$daySpan = 26000
$wallLimit = [TimeSpan]::FromMinutes(9)

function Try-Cmd([string] $c) { try { Cmd $c | Out-Null } catch { Note "setup: $_" } }
function Fill-Box($a, $b, [string] $block) { Cmd "fill $($a -join ' ') $($b -join ' ') minecraft:$block" | Out-Null }
function Chest-At([int] $x, [int] $z, [object[]] $items) {
    Cmd "setblock $x 100 $z minecraft:chest" | Out-Null
    for ($slot = 0; $slot -lt $items.Count; $slot++) {
        Cmd "item replace block $x 100 $z container.$slot with $(if ($items[$slot] -match ':') { $items[$slot] } else { "minecraft:$($items[$slot])" })" | Out-Null
    }
}
function Game-Tick {
    if (((Cmd 'time query gametime').chat -join ' ') -notmatch '(\d+)') { throw 'No game time' }
    [long] $Matches[1]
}

foreach ($c in 'gamerule spawn_mobs false', 'gamerule advance_time false', 'gamerule advance_weather false', 'weather clear', 'time set 1000', 'difficulty easy', 'gamemode creative') { Try-Cmd $c }
Cmd 'tp @s 0 101 0' | Out-Null
Ctl wait 40 | Out-Null
Ctl wait-ready | Out-Null

# Ground, with rock under it for the cave.
Fill-Box @(-24, 90, -24) @(24, 98, 24) 'stone'
Fill-Box @(-24, 99, -24) @(24, 99, 24) 'grass_block'
foreach ($y in 100, 104, 108) { Fill-Box @(-24, $y, -24) @(24, ($y + 3), 24) 'air' }

# The cave under the colony: sealed, lit by nothing, three monsters that stay.
Fill-Box @(6, 92, 6) @(16, 95, 16) 'air'
# The cliff: a plateau with a five block drop, reached by no stair.
Fill-Box @(-22, 100, 14) @(-14, 104, 22) 'stone'
# The pit beside the fields: three deep.
Fill-Box @(18, 97, -6) @(20, 99, -4) 'air'

# Fields: two strips of soil along water.
Fill-Box @(8, 99, -16) @(16, 99, -16) 'water'
# Stores.
Chest-At -4 -6 @('bread 64', 'bread 64', 'bread 64', 'wooden_hoe', 'wooden_hoe', 'iron_axe', 'iron_pickaxe', 'iron_shovel', 'iron_sword', 'iron_sword', 'wheat_seeds 64', 'torch 64')
Chest-At -2 -6 @('oak_log 64', 'oak_log 64', 'oak_planks 64', 'oak_planks 64', 'oak_planks 64', 'cobblestone 64', 'cobblestone 64', 'cobblestone 64', 'stone 64', 'glass 64', 'oak_stairs 64', 'oak_slab 64', 'oak_fence 64', 'oak_door 16', 'white_wool 64', 'dirt 64')
Chest-At 0 -6 @('oak_planks 64', 'oak_planks 64', 'cobblestone 64', 'cobblestone 64', 'stone_bricks 64', 'oak_log 64', 'spruce_log 64', 'spruce_planks 64', 'glass_pane 64', 'ladder 64', 'chest 16', 'coal 64')

# The rest of both bills, so that the table measures behaviour and not a missing block.
Chest-At 2 -6 @('foundry_settlements:shingles 64', 'foundry_settlements:shingles 64', 'foundry_settlements:timber_frame 64', 'foundry_settlements:timber_frame 64', 'foundry_settlements:hut_residence', 'foundry_settlements:single_bed 4', 'oak_stairs 64', 'oak_stairs 64', 'oak_stairs 64', 'cobblestone_stairs 64', 'cobblestone_slab 16', 'coarse_dirt 64', 'gravel 64', 'dirt 64', 'hay_block 16', 'campfire 4', 'furnace 4', 'crafting_table 4', 'composter 4', 'spruce_trapdoor 16', 'oak_trapdoor 16', 'oak_log 64', 'oak_log 64', 'oak_planks 64', 'oak_planks 64', 'oak_slab 64')
Cmd 'setblock 4 100 -8 minecraft:crafting_table' | Out-Null

# Ten beds in a row under a roof.
foreach ($i in 0..9) {
    $x = -12 + 2 * $i
    Cmd "setblock $x 100 8 minecraft:red_bed[facing=north,part=foot]" | Out-Null
    Cmd "setblock $x 100 7 minecraft:red_bed[facing=north,part=head]" | Out-Null
}
Fill-Box @(-13, 103, 6) @(7, 103, 9) 'oak_planks'
Fill-Box @(-12, 102, 6) @(-12, 102, 6) 'glowstone'
Fill-Box @(6, 102, 6) @(6, 102, 6) 'glowstone'

Go 0.5 100 0.5 0 0
Say 'foundry found AiTest' | Out-Null
# The starting cap is below ten colonists.
Say 'foundry learn outpost' | Out-Null
$names = @()
foreach ($i in 1..10) {
    $joined = Say 'foundry recruit'
    if ($joined -notmatch '(\w+) joined') { throw "Recruit $i failed: $joined" }
    $names += $Matches[1]
}
Say 'foundry zone stockpile -4 100 -6 2 100 -6' | Out-Null
Say 'foundry zone farm 8 99 -18 16 99 -14' | Out-Null
Say 'foundry learn masonry' | Out-Null
Say "foundry priority $($names[0]) guard 1" | Out-Null

# One workplace standing, so that there is something to upgrade, then one house order and the upgrade.
$hut = Say 'foundry build farm_hut -22 100 -20 0'
if ($hut -notmatch '#(\d+)') { throw "No farm hut order: $hut" }
Note "farm hut: $(Say "foundry debug complete $($Matches[1])")"
$house = Say 'foundry build medievaloak.residence1 10 100 4 0'
if ($house -notmatch 'Order #(\d+)') { throw "No house order: $house" }
$workplaces = Say 'foundry workplaces'
if ($workplaces -notmatch '#(\d+)') { throw "No workplace to upgrade: $workplaces" }
$upgrade = Say "foundry upgrade $($Matches[1])"
if ($upgrade -notmatch 'Order #(\d+)') { throw "No upgrade order: $upgrade" }

foreach ($spot in @(@(8, 8), @(11, 12), @(14, 14))) {
    Cmd "summon minecraft:zombie $($spot[0]) 92 $($spot[1]) {PersistenceRequired:1b}" | Out-Null
}
foreach ($n in $names) { Say "foundry needs $n 100 100" | Out-Null }
Cmd 'gamemode spectator' | Out-Null
Go 0.5 118 0.5 0 80
Ctl wait 100 | Out-Null
Shot 'ai-start'

Say 'foundry debug ai on' | Out-Null
Cmd 'gamerule advance_time true' | Out-Null
$clock = [Diagnostics.Stopwatch]::StartNew()
$start = Game-Tick
Cmd "tick sprint $daySpan" | Out-Null
$tick = $start
while ($tick - $start -lt $daySpan -and $clock.Elapsed -lt $wallLimit) {
    Ctl wait 100 | Out-Null
    $tick = Game-Tick
}
Try-Cmd 'tick sprint stop'
Cmd 'gamerule advance_time false' | Out-Null
$ran = $tick - $start

$table = @((Cmd 'foundry debug ai').chat)
$head = "label=$label revision=$revision ticks=$ran of $daySpan seconds=$([int] $clock.Elapsed.TotalSeconds)"
Note $head
$table | ForEach-Object { Note $_ }
@($head) + $table | Set-Content -Encoding utf8 (Join-Path $evidence "$label.txt")
Say 'foundry roster' | Out-Null
Shot 'ai-end'
Say 'foundry debug ai off' | Out-Null

# A broken limit is a valid measurement; a table without its limits line is not.
$limits = @($table | Where-Object { $_ -match 'All limits are met|Limits broken' })
$ok = $ran -ge $daySpan -and $table.Count -ge 14 -and $limits.Count -eq 1 -and $revision -match '^[0-9a-f]{40}'
Note ("AI-LONGPLAY " + $(if ($ok) { 'RAN' } else { 'INCOMPLETE' }))
