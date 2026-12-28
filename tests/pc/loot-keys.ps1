# The loot tables in the keys 26.3 reads (modifier, condition, type): counts and conditions as the game drops them.
# Run by pc-driver.ps1 on a flat world, one run of under 10 minutes. The passing sniffer and the silver ore are
# mobs-46.ps1 part 2. Screenshots must be looked at.
# The silver ore's count is also set by a block_drops hook: its total shows hook and table don't add up.

$evidence = Join-Path $PSScriptRoot '../evidence/loot-keys'
New-Item -ItemType Directory -Force $evidence | Out-Null
$checks = [ordered]@{}
$cot = 'foundry_settlements:prisoner_cot'
$silver = 'foundry_settlements:silver'

function Try-Cmd([string] $c) { try { Cmd $c | Out-Null } catch { Note "setup: $_" } }
# A failing `execute if` is a failed command, so this asks with Ctl and returns the reply.
function Ask([string] $c) { (Ctl command $c | ConvertFrom-Json).chat -join ' ' }
function Evidence-Shot([string] $label) { Shot $label; Copy-Item "$log.$label.png" "$evidence/$label.png" -Force }
function Count-Of([string] $selector) {
    $answer = Ask "execute if entity $selector"
    if ($answer -match 'count: (\d+)') { return [int] $Matches[1] }
    if ($answer -match 'Test failed') { return 0 }
    throw "No count for ${selector}: $answer"
}
function Held-Count([string] $item) { $a = Ask "clear @s $item 0"; if ($a -match 'Found (\d+) ') { [int] $Matches[1] } else { 0 } }
# The stacks of one item lying on the ground, one count each. Each is tagged once read.
function Stacks([string] $id) {
    $nbt = "nbt={Item:{id:`"$id`"}}"
    foreach ($i in 1..40) {
        $next = "@e[type=minecraft:item,tag=!seen,$nbt,limit=1]"
        if (-not (Count-Of $next)) { break }
        $a = Ask "data get entity $next Item.count"
        Try-Cmd "tag $next add seen"
        if ($a -match 'entity data: (\d+)') { [int] $Matches[1] } else { throw "No count: $a" }
    }
}
# What a chest holds, by item id.
function Chest-Totals([string] $at) {
    $totals = @{}
    foreach ($entry in [regex]::Matches((Ask "data get block $at Items"), '\{[^{}]*id: "[^"]+"')) {
        if ($entry.Value -match 'count: (\d+)') { $n = [int] $Matches[1] } else { $n = 1 }
        if ($entry.Value -match 'id: "([^"]+)"') { $totals[$Matches[1]] += $n }
    }
    $totals
}
function Run-Group([string] $name, [scriptblock] $body) {
    try { & $body } catch { Note "group $name stopped: $_"; $checks["$name group ran to its end"] = $false }
    finally { try { Ctl close | Out-Null; Cmd 'gamemode creative' | Out-Null } catch { Note "group $name cleanup: $_" } }
}

foreach ($c in 'gamerule spawn_mobs false', 'gamerule advance_time false', 'time set 1000', 'weather clear', 'gamemode creative') { Try-Cmd $c }
Cmd 'tp @s 0 101 0' | Out-Null
Ctl wait 40 | Out-Null
Flat-Site
Go 0.5 100 0.5 0 0
# Raiders are monsters: they would leave a peaceful world.
Try-Cmd 'difficulty easy'
Try-Cmd 'effect give @s minecraft:resistance 600 4 true'
Try-Cmd 'effect give @s minecraft:night_vision 600 0 true'

# A bed drops by its head half only: the player breaks the foot of one cot and the head of another.
Run-Group 'prisoner cot' {
    foreach ($case in @(@('foot', -20), @('head', -12))) {
        $half = $case[0]; $x = $case[1]
        Cmd "setblock $x 100 -20 $cot[facing=north,part=foot]" | Out-Null
        Cmd "setblock $x 100 -21 $cot[facing=north,part=head]" | Out-Null
        Ctl wait 10 | Out-Null
        $both = (Ask "execute if block $x 100 -20 $cot") -match 'Test passed' -and (Ask "execute if block $x 100 -21 $cot") -match 'Test passed'
        Try-Cmd 'kill @e[type=minecraft:item]'
        Try-Cmd "clear @s $cot"
        Go ($x + 3) 100 -20 90 30
        Cmd 'gamemode survival' | Out-Null
        $z = if ($half -eq 'foot') { -20 } else { -21 }
        Ctl break $x 100 $z | Out-Null
        Ctl wait 30 | Out-Null
        $gone = (Ask "execute if block $x 100 -20 $cot") -match 'Test failed' -and (Ask "execute if block $x 100 -21 $cot") -match 'Test failed'
        $held = Held-Count $cot
        $lying = @(Stacks $cot)
        $total = $held + [int] ($lying | Measure-Object -Sum).Sum
        Note "cot, $half broken: both placed $both, both gone $gone, held $held, lying $($lying -join ',')"
        $checks["breaking the $half of a prisoner cot gives exactly one cot"] = $both -and $gone -and $total -eq 1
        Cmd 'gamemode creative' | Out-Null
        Evidence-Shot "10-cot-$half-broken"
    }
}

# By hand with a pickaxe and by command: 40 silver each time, all stacks counted.
Run-Group 'silver ore' {
    foreach ($way in 'by hand', 'by command') {
        Try-Cmd 'kill @e[type=minecraft:item]'
        Try-Cmd "clear @s $silver"
        Cmd 'setblock 10 100 -20 foundry_settlements:silver_ore' | Out-Null
        if ($way -eq 'by hand') {
            Go 10.5 100 -16.5 180 25
            Cmd 'item replace entity @s weapon.mainhand with minecraft:iron_pickaxe' | Out-Null
            Cmd 'gamemode survival' | Out-Null
            Ctl break 10 100 -20 | Out-Null
        } else {
            Cmd 'setblock 10 100 -20 minecraft:air destroy' | Out-Null
        }
        Ctl wait 5 | Out-Null
        $gone = (Ask 'execute if block 10 100 -20 minecraft:air') -match 'Test passed'
        $held = Held-Count $silver
        $lying = @(Stacks $silver)
        Note "silver ore $way`: gone $gone, held $held, lying $($lying -join ',')"
        $checks["a silver ore broken $way gives 40 silver"] = $gone -and $held + [int] ($lying | Measure-Object -Sum).Sum -eq 40
        Cmd 'gamemode creative' | Out-Null
        if ($way -eq 'by hand') { Ctl wait 20 | Out-Null; Evidence-Shot '15-silver-ore' }
        Try-Cmd 'clear @s minecraft:iron_pickaxe'
    }
}

Run-Group 'hive' {
    Try-Cmd 'kill @e[type=minecraft:item]'
    Cmd 'setblock 0 100 -20 foundry_settlements:hive' | Out-Null
    Cmd 'setblock 0 100 -20 minecraft:air destroy' | Out-Null
    Ctl wait 5 | Out-Null
    $jelly = @(Stacks 'foundry_settlements:hive_jelly')
    Note "hive: jelly $($jelly -join ',')"
    $checks['a broken hive drops its 30 jelly'] = ($jelly | Measure-Object -Sum).Sum -eq 30
}

# Eight raiders stand apart so their stacks don't merge; a silver stack of this table is 5 to 20.
Run-Group 'raider drops' {
    Try-Cmd 'kill @e[type=minecraft:item]'
    foreach ($i in 0..7) { Cmd "summon foundry_settlements:barbarian $(-21 + 6 * $i) 100 14 {NoAI:1b,PersistenceRequired:1b}" | Out-Null }
    Go 0 101 30 180 20
    Ctl wait 20 | Out-Null
    $stood = Count-Of '@e[type=foundry_settlements:barbarian]'
    Cmd 'kill @e[type=foundry_settlements:barbarian]' | Out-Null
    Ctl wait 30 | Out-Null
    $stacks = @(Stacks $silver)
    # The death smoke has cleared: look at one of the silver stacks from two blocks away.
    if ($stacks.Count) {
        $answer = Ask "data get entity @e[type=minecraft:item,nbt={Item:{id:`"$silver`"}},limit=1] Pos"
        if ($answer -match '\[(-?[\d.E-]+)d, (-?[\d.E-]+)d, (-?[\d.E-]+)d\]') {
            Go ([double] $Matches[1]) 100 ([double] $Matches[3] + 2.5) 180 30
            Ctl wait 20 | Out-Null
        }
    }
    Evidence-Shot '20-barbarian-drops'
    Note "barbarians $stood; silver stacks $($stacks -join ',')"
    $checks['barbarians drop silver in stacks of 5 to 20'] = $stood -eq 8 -and $stacks.Count -gt 0 -and -not ($stacks | Where-Object { $_ -lt 5 -or $_ -gt 20 })

    Try-Cmd 'kill @e[type=minecraft:item]'
    Cmd 'summon foundry_settlements:chiefbarbarian 0 100 22 {NoAI:1b,PersistenceRequired:1b}' | Out-Null
    Ctl wait 20 | Out-Null
    Cmd 'kill @e[type=foundry_settlements:chiefbarbarian]' | Out-Null
    Ctl wait 30 | Out-Null
    $stacks = @(Stacks $silver)
    $sum = [int] ($stacks | Measure-Object -Sum).Sum
    Note "chief: silver stacks $($stacks -join ',') = $sum"
    $checks['a barbarian chief drops 30 to 80 silver'] = $sum -ge 30 -and $sum -le 80
}

# The vault chest: 3 to 5 rolls, each with its own count range.
Run-Group 'ruin vault' {
    $at = '20 100 -20'
    Cmd "setblock $at minecraft:chest[facing=south]" | Out-Null
    Cmd "loot insert $at loot foundry_settlements:chests/ruin_vault" | Out-Null
    $held = Chest-Totals $at
    $most = @{ plasteel = 9; steel = 16; silver = 60; uranium = 4; jade = 6; medicine = 4; advanced_medicine = 2 }
    $bad = @(); $counted = 0
    foreach ($id in $held.Keys) {
        $name = $id -replace '^foundry_settlements:', ''
        if ($most.ContainsKey($name)) {
            if ($held[$id] -gt 5 * $most[$name]) { $bad += $id }
            if ($held[$id] -gt 1) { $counted++ }
        } elseif ($held[$id] -ne 1) { $bad += $id }
    }
    Note "vault: $(($held.Keys | ForEach-Object { "$_ $($held[$_])" }) -join '; ')"
    $checks['the ruin vault chest holds counted stacks within the table'] = $counted -ge 1 -and $bad.Count -eq 0
    Go 20 100 -16.5 180 25
    Ctl interact 20 100 -20 south | Out-Null
    Ctl wait 30 | Out-Null
    Evidence-Shot '30-ruin-vault'
}

foreach ($k in $checks.Keys) { Note ("LOOT $k " + $(if ($checks[$k]) { 'PASS' } else { 'FAIL' })) }
$ok = -not ($checks.Values -contains $false)
