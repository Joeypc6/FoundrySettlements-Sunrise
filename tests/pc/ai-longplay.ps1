# Long play test of colonist behaviour (#680), dot-sourced by the maintainer's game driver.
# Same colony every time: 10 colonists, stocked chests, fields, one house order, one upgrade, a cave with
# monsters below, a cliff and a pit. One day, one night and the next morning, then the `/foundry debug ai` table.
# Played in parts of at most ten minutes on one saved world, the counts kept in the save:
#   FOUNDRY_AI_LABEL names the table. FOUNDRY_AI_PART is 1 (builds the colony), then 2, 3, ...
#   Parts 2 on take `-World <carry folder>\AiWorld`; the carry folder is fs-lead\ai-save\<label>.
# Run it again with the next part number until it says AI-LONGPLAY RAN.
# Part 1 with `-World normal` (seed 424242) plays on generated land: it picks a site, levels only what is built on
# and moves every place below there. The last part ends with a zombie in the open, by day, after the table.

if (-not $env:FOUNDRY_AI_LABEL) { throw 'Set FOUNDRY_AI_LABEL to name the table, for example wave26' }
$label = $env:FOUNDRY_AI_LABEL
$part = if ($env:FOUNDRY_AI_PART) { [int] $env:FOUNDRY_AI_PART } else { 1 }
$carry = Join-Path $drv.lead "ai-save\$label"
# The driver's tree is what was built, which is not always the tree this script lies in.
$built = if ($drv.tree) { $drv.tree } else { $PSScriptRoot }
$revision = "$(git -C $built rev-parse HEAD)$(if (git -C $built status --porcelain -- src data assets sunrise-mod.toml) { ' with local changes' })"
$evidence = Join-Path $PSScriptRoot '../evidence/ai-longplay'
New-Item -ItemType Directory -Force $evidence | Out-Null
$daySpan = 26000
# Where each part ends: before bedtime, before wake-up, then the morning. A slow part stops early and the next goes on.
$partEnds = @(10500, 22000, 26000)

function Try-Cmd([string] $c) { try { Cmd $c | Out-Null } catch { Note "setup: $_" } }
# Every place below is written for the flat site (grass at y 99 around 0 0); `$cx`, `$cz` and `$g` move it.
$cx = 0; $cz = 0; $g = 99
function At([int] $x, [int] $y, [int] $z) { "$($x + $script:cx) $($y - 99 + $script:g) $($z + $script:cz)" }
function Fill-Box($a, $b, [string] $block) { Cmd "fill $(At $a[0] $a[1] $a[2]) $(At $b[0] $b[1] $b[2]) minecraft:$block" | Out-Null }
function Stand([double] $x, [double] $y, [double] $z, [double] $yaw, [double] $pitch) { Go ($x + $script:cx) ($y - 99 + $script:g) ($z + $script:cz) $yaw $pitch }
function Chest-At([int] $x, [int] $z, [object[]] $items) {
    Cmd "setblock $(At $x 100 $z) minecraft:chest" | Out-Null
    for ($slot = 0; $slot -lt $items.Count; $slot++) {
        Cmd "item replace block $(At $x 100 $z) container.$slot with $(if ($items[$slot] -match ':') { $items[$slot] } else { "minecraft:$($items[$slot])" })" | Out-Null
    }
}
function Game-Tick {
    if (((Cmd 'time query gametime').chat -join ' ') -notmatch '(\d+)') { throw 'No game time' }
    [long] $Matches[1]
}
function Summon-Cave {
    foreach ($spot in @(@(8, 8), @(11, 12), @(14, 14))) {
        Cmd "summon minecraft:zombie $(At $spot[0] 92 $spot[1]) {PersistenceRequired:1b}" | Out-Null
    }
}
function Sampled-Ticks($table) {
    if (($table -join ' ') -match 'after (\d+) ticks') { return [long] $Matches[1] }
    -1
}

# The first free height over `$x $z` by a heightmap of the game.
function Height([string] $kind, $x, $z) {
    Cmd "execute positioned $x 0 $z positioned over $kind run summon minecraft:marker ~ ~ ~ {Tags:[`"fsheight`"]}" | Out-Null
    $out = (Cmd 'data get entity @e[tag=fsheight,limit=1] Pos').chat -join ' '
    Cmd 'kill @e[tag=fsheight]' | Out-Null
    if ($out -notmatch ',\s*(-?\d+(\.\d+)?)d?\s*,') { throw "No height at $x $z : $out" }
    [int] [Math]::Floor([double] $Matches[1])
}
# Water is the only thing `motion_blocking` stops at and `ocean_floor` does not; both stop at leaves.
function Wet($x, $z) { (Height 'motion_blocking' $x $z) -ne (Height 'ocean_floor' $x $z) }
# Dry under everything the plan builds, water near by, and as little height to level as there is: the first
# spot outward from 0 0 that differs by 7 blocks or less, else the best of those looked at.
function Find-Site {
    Cmd 'gamemode spectator' | Out-Null
    $spots = @(@{ x = 0; z = 0 })
    foreach ($r in 80, 160, 240, 320) { foreach ($d in @(@(1, 0), @(0, 1), @(-1, 0), @(0, -1), @(1, 1), @(-1, 1), @(-1, -1), @(1, -1))) { $spots += @{ x = $r * $d[0]; z = $r * $d[1] } } }
    $best = $null; $looked = 0
    foreach ($at in $spots) {
        # Leave time for the colony and some of the day.
        if ((Seconds-Left) -lt 380) { break }
        Cmd "tp @s $($at.x) 200 $($at.z)" | Out-Null
        Ctl wait 40 | Out-Null
        Ctl wait-ready | Out-Null
        $looked++
        $heights = @(); $wet = 0
        foreach ($s in @(@(-22, -20), @(0, -6), @(-12, 8), @(5, 8), @(14, 2), @(20, 13), @(12, -16), @(0, 0))) {
            if (Wet ($at.x + $s[0]) ($at.z + $s[1])) { $wet++; break }
            $heights += Height 'motion_blocking_no_leaves' ($at.x + $s[0]) ($at.z + $s[1])
        }
        if ($wet) { Note "site $($at.x) $($at.z): water under a plot"; continue }
        $near = 0
        foreach ($s in @(@(36, 0), @(-36, 0), @(0, 36), @(0, -36), @(30, 30), @(-30, -30))) { if (Wet ($at.x + $s[0]) ($at.z + $s[1])) { $near++ } }
        $sorted = @($heights | Sort-Object)
        $range = $sorted[6] - $sorted[1]
        $score = $range + $(if ($near) { 0 } else { 8 })
        Note "site $($at.x) $($at.z): ground $($sorted[0] - 1) to $($sorted[7] - 1), water points around $near of 6, score $score"
        if ($null -eq $best -or $score -lt $best.score) { $best = @{ cx = $at.x; cz = $at.z; g = $sorted[3] - 1; score = $score; low = $sorted[0] - 1; high = $sorted[7] - 1; near = $near } }
        if ($score -le 7) { break }
    }
    if ($null -eq $best) { throw "No dry site among the $looked looked at" }
    $script:cx = $best.cx; $script:cz = $best.cz; $script:g = $best.g
    Note "site taken: centre $($best.cx) $($best.cz), ground y $($best.g) (natural $($best.low) to $($best.high)), water points around $($best.near) of 6, $looked looked at"
    Cmd "tp @s $($best.cx) 200 $($best.cz)" | Out-Null
    Ctl wait 40 | Out-Null
    Ctl wait-ready | Out-Null
    Cmd 'gamemode creative' | Out-Null
}
# Only what is built on is levelled: the hut, the stores, the beds, the fields and the house.
function Level-Plots {
    foreach ($plot in @(@(-26, -24, -16, -14, 16), @(-6, -10, 6, 3, 16), @(-13, 5, 7, 10, 16), @(7, -19, 17, -13, 16), @(7, -2, 22, 14, 19))) {
        $x0, $z0, $x1, $z1, $up = $plot
        Fill-Box @($x0, 96, $z0) @($x1, 98, $z1) 'dirt'
        Fill-Box @($x0, 99, $z0) @($x1, 99, $z1) 'grass_block'
        Fill-Box @($x0, 100, $z0) @($x1, (99 + $up), $z1) 'air'
    }
    # The cave under the colony, in its own shell of stone.
    Fill-Box @(5, 91, 5) @(17, 96, 17) 'stone'
}

function Build-Colony {
    foreach ($c in 'gamerule spawn_mobs false', 'gamerule advance_time false', 'gamerule advance_weather false', 'weather clear', 'time set 1000', 'difficulty easy', 'gamemode creative') { Try-Cmd $c }
    if ($natural) { Find-Site }
    Cmd "tp @s $(At 0 101 0)" | Out-Null
    Ctl wait 40 | Out-Null
    Ctl wait-ready | Out-Null

    if ($natural) { Level-Plots } else {
        # Ground, with rock under it for the cave.
        Fill-Box @(-24, 90, -24) @(24, 98, 24) 'stone'
        Fill-Box @(-24, 99, -24) @(24, 99, 24) 'grass_block'
        foreach ($y in 100, 104, 108) { Fill-Box @(-24, $y, -24) @(24, ($y + 3), 24) 'air' }
    }

    # The cave under the colony: sealed, lit by nothing, three monsters that stay.
    Fill-Box @(6, 92, 6) @(16, 95, 16) 'air'
    if (-not $natural) {
        # The cliff: a plateau with a five block drop, reached by no stair.
        Fill-Box @(-22, 100, 14) @(-14, 104, 22) 'stone'
        # The pit beside the fields: three deep.
        Fill-Box @(18, 97, -6) @(20, 99, -4) 'air'
    }

    # Fields: two strips of soil along water.
    Fill-Box @(8, 99, -16) @(16, 99, -16) 'water'
    # Stores.
    Chest-At -4 -6 @('bread 64', 'bread 64', 'bread 64', 'wooden_hoe', 'wooden_hoe', 'iron_axe', 'iron_pickaxe', 'iron_shovel', 'iron_sword', 'iron_sword', 'wheat_seeds 64', 'torch 64')
    Chest-At -2 -6 @('oak_log 64', 'oak_log 64', 'oak_planks 64', 'oak_planks 64', 'oak_planks 64', 'cobblestone 64', 'cobblestone 64', 'cobblestone 64', 'stone 64', 'glass 64', 'oak_stairs 64', 'oak_slab 64', 'oak_fence 64', 'oak_door 16', 'white_wool 64', 'dirt 64')
    Chest-At 0 -6 @('oak_planks 64', 'oak_planks 64', 'cobblestone 64', 'cobblestone 64', 'stone_bricks 64', 'oak_log 64', 'spruce_log 64', 'spruce_planks 64', 'glass_pane 64', 'ladder 64', 'chest 16', 'coal 64', 'foundry_settlements:single_bed', 'foundry_settlements:single_bed', 'foundry_settlements:single_bed', 'foundry_settlements:single_bed')

    # The rest of both bills, so that the table measures behaviour and not a missing block.
    Chest-At 2 -6 @('foundry_settlements:shingles 64', 'foundry_settlements:shingles 64', 'foundry_settlements:timber_frame 64', 'foundry_settlements:timber_frame 64', 'foundry_settlements:hut_residence', 'oak_stairs 64', 'oak_stairs 64', 'oak_stairs 64', 'cobblestone_stairs 64', 'cobblestone_slab 16', 'coarse_dirt 64', 'gravel 64', 'dirt 64', 'hay_block 16', 'campfire 4', 'furnace 4', 'crafting_table 4', 'composter 4', 'spruce_trapdoor 16', 'oak_trapdoor 16', 'oak_log 64', 'oak_log 64', 'oak_planks 64', 'oak_planks 64', 'oak_slab 64')
    Cmd "setblock $(At 4 100 -8) minecraft:crafting_table" | Out-Null

    # Ten beds in a row under a roof. Foundry's own: a vanilla bed inside the claim is nobody's home.
    foreach ($i in 0..9) {
        $x = -12 + 2 * $i
        Cmd "setblock $(At $x 100 8) foundry_settlements:single_bed[facing=north,part=foot]" | Out-Null
        Cmd "setblock $(At $x 100 7) foundry_settlements:single_bed[facing=north,part=head]" | Out-Null
    }
    Fill-Box @(-13, 103, 6) @(7, 103, 9) 'oak_planks'
    Fill-Box @(-12, 102, 6) @(-12, 102, 6) 'glowstone'
    Fill-Box @(6, 102, 6) @(6, 102, 6) 'glowstone'

    Stand 0.5 100 0.5 0 0
    Say 'foundry found AiTest' | Out-Null
    # The starting cap is below ten colonists.
    Say 'foundry learn outpost' | Out-Null
    $names = @()
    foreach ($i in 1..10) {
        $joined = Say 'foundry recruit'
        if ($joined -notmatch '(\w+) joined') { throw "Recruit $i failed: $joined" }
        $names += $Matches[1]
    }
    Say "foundry zone stockpile $(At -4 100 -6) $(At 2 100 -6)" | Out-Null
    Say "foundry zone farm $(At 8 99 -18) $(At 16 99 -14)" | Out-Null
    Say 'foundry learn masonry' | Out-Null
    # Traits are rolled: the first recruit who will fight stands guard.
    $guard = $null
    foreach ($n in $names) { try { Say "foundry priority $n guard 1" | Out-Null; $guard = $n; break } catch { Note "no guard: $_" } }
    if (-not $guard) { throw 'Nobody will stand guard' }

    # One workplace standing, so that there is something to upgrade, then one house order and the upgrade.
    $hut = Say "foundry build farm_hut $(At -22 100 -20) 0"
    if ($hut -notmatch '#(\d+)') { throw "No farm hut order: $hut" }
    Note "farm hut: $(Say "foundry debug complete $($Matches[1])")"
    $house = Say "foundry build medievaloak.residence1 $(At 10 100 4) 0"
    if ($house -notmatch 'Order #(\d+)') { throw "No house order: $house" }
    $workplaces = Say 'foundry workplaces'
    if ($workplaces -notmatch '#(\d+)') { throw "No workplace to upgrade: $workplaces" }
    $upgrade = Say "foundry upgrade $($Matches[1])"
    if ($upgrade -notmatch 'Order #(\d+)') { throw "No upgrade order: $upgrade" }

    Summon-Cave
    foreach ($n in $names) { Say "foundry needs $n 100 100" | Out-Null }
    Cmd 'gamemode spectator' | Out-Null
    Stand 0.5 $(if ($natural) { 124 } else { 118 }) 0.5 0 80
    Ctl wait 100 | Out-Null
    Shot 'ai-start'
    Say 'foundry debug ai on' | Out-Null
}

$ok = $true
if ($part -eq 1) {
    $done = 0; $sampled = 0
    $natural = $drv.worldKind -eq 'normal'
    Build-Colony
} else {
    if ($world -ne 'AiWorld') { throw "Part $part needs -World $carry\AiWorld" }
    $state = Get-Content -Raw (Join-Path $carry 'state.json') | ConvertFrom-Json
    if ($state.part -ne $part - 1) { throw "The saved world is from part $($state.part), not part $($part - 1)" }
    if ($state.revision -ne $revision) { Note "the earlier parts ran on $($state.revision)" }
    $done = [long] $state.done; $sampled = [long] $state.sampled
    $natural = [bool] $state.natural
    if ($natural) { $cx = [int] $state.cx; $cz = [int] $state.cz; $g = [int] $state.g }
    # The driver sets noon and peaceful on every load: put the clock and the cave back.
    Cmd "time set $(1000 + $done)" | Out-Null
    Try-Cmd 'difficulty easy'
    Try-Cmd 'kill @e[type=minecraft:zombie]'
    Summon-Cave
    Ctl wait-ready | Out-Null
    $now = @((Cmd 'foundry debug ai').chat)
    Check "part $part starts with the counts of the parts before ($(Sampled-Ticks $now) of $sampled ticks sampled)" ((Sampled-Ticks $now) -ge $sampled)
}

$end = if ($part -le $partEnds.Count) { $partEnds[$part - 1] } else { $daySpan }
if ($end -le $done) { $end = $daySpan }
$count = $end - $done
Note "part $part plays day ticks $done to $end"
Cmd 'gamerule advance_time true' | Out-Null
$clock = [Diagnostics.Stopwatch]::StartNew()
$start = Game-Tick
Cmd "tick sprint $count" | Out-Null
$ran = 0
# Leave time for the table, the save and the copy before the driver's cap.
while ($ran -lt $count -and (Seconds-Left) -gt 100) {
    Ctl wait 100 | Out-Null
    $ran = (Game-Tick) - $start
}
Try-Cmd 'tick sprint stop'
Cmd 'gamerule advance_time false' | Out-Null
$ran = (Game-Tick) - $start
$done += $ran

# Reading the table also marks the mod's save dirty.
$table = @((Cmd 'foundry debug ai').chat)
$sampled = Sampled-Ticks $table
$breaches = @((Cmd 'foundry debug ai breaches').chat)
$head = "label=$label part=$part revision=$revision dayTicks=$done of $daySpan sampled=$sampled seconds=$([int] $clock.Elapsed.TotalSeconds)"
Note $head
$table | ForEach-Object { Note $_ }
@($head) + $table | Set-Content -Encoding utf8 (Join-Path $evidence "$label.txt")
$breaches | Set-Content -Encoding utf8 (Join-Path $evidence "$label-breaches.txt")
$roster = Say 'foundry roster'
# Without a bed each, the table's bedtime column would measure nothing.
if ($part -eq 2) { Check 'every colonist has a bed at night' ($roster -notmatch 'No Bed') }
Say 'foundry orders' | Out-Null
Say 'foundry workplaces' | Out-Null
Shot "ai-part$part"

Check "part $part has ten colonists in the table" ($table.Count -ge 14)
Check "part $part added to the counts" ($sampled -gt 0 -and $ran -gt 0)

# A zombie that can be walked to, in the open by day: someone goes and fights it. After the table, so it counts
# in none of the figures above. It wears a cap, or the sun would do the work.
if ($done -ge $daySpan) {
    Cmd "summon minecraft:zombie $(At 0 100 1) {PersistenceRequired:1b,Tags:[`"fsopen`"],equipment:{head:{id:`"minecraft:leather_helmet`",count:1}}}" | Out-Null
    $fought = $null; $dead = $false
    foreach ($look in 1..30) {
        Ctl wait 20 | Out-Null
        $status = (Cmd 'foundry roster').chat -join ' | '
        if (-not $fought -and $status -match '([A-Z][a-z]+) \(lv \d+, [^)]*\): (Fighting a Zombie)') { $fought = "$($Matches[1]) after $($look * 20) ticks"; Shot 'ai-zombie' }
        # The game fails the command once the zombie is gone.
        try { Cmd 'data get entity @e[tag=fsopen,limit=1] Health' | Out-Null } catch { if ("$_" -notmatch 'No entity') { throw }; $dead = $true; break }
    }
    Note "zombie in the open: fought by $fought, dead $dead after $($look * 20) ticks"
    Check 'a colonist goes and fights a zombie in the open' ([bool] $fought)
    Check 'the zombie in the open dies' $dead
    $ok = $ok -and [bool] $fought -and $dead
}

# Keep the world for the next part.
Ctl wait 20 | Out-Null
Ctl pause | Out-Null
Ctl click-button 'Save and Quit' | Out-Null
Ctl wait-for screen title --timeout 60 | Out-Null
Ctl sleep 3 | Out-Null
New-Item -ItemType Directory -Force $carry | Out-Null
if (Test-Path -LiteralPath "$carry\AiWorld") { Remove-Item -LiteralPath "$carry\AiWorld" -Recurse -Force }
Copy-Item -LiteralPath "$instance\saves\$world" "$carry\AiWorld" -Recurse
Check "part $part kept the world" (Test-Path -LiteralPath "$carry\AiWorld\level.dat")
@{ part = $part; done = $done; sampled = $sampled; revision = $revision; natural = $natural; cx = $cx; cz = $cz; g = $g } | ConvertTo-Json | Set-Content -Encoding utf8 (Join-Path $carry 'state.json')

if ($done -ge $daySpan) {
    # A broken limit is a valid measurement; a table without its limits line is not.
    $limits = @($table | Where-Object { $_ -match 'All limits are met|Limits broken' })
    $ok = $ok -and $limits.Count -eq 1 -and $revision -match '^[0-9a-f]{40}'
    Note ("AI-LONGPLAY " + $(if ($ok) { 'RAN' } else { 'INCOMPLETE' }))
} else {
    Note "AI-LONGPLAY part $part done: run part $($part + 1) with -World $carry\AiWorld"
}
