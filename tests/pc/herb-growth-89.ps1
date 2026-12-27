# Healing herbs growing by themselves (#89, FEATURES row NEW-MED1): a Farmer 4 plants them, random ticks run fast, no
# block state is set by command, and the harvest reaches stock. A flat world, one run, at most 10 minutes.

$evidence = Join-Path $PSScriptRoot '../evidence/herb-growth-89'
New-Item -ItemType Directory -Force $evidence | Out-Null
$store = '4 100 0'
$herbal = 'foundry_settlements:herbal_medicine'
function Try-Cmd([string] $c) { try { Cmd $c | Out-Null } catch { Note "setup: $_" } }
function Evidence-Shot([string] $label) { Shot $label; Copy-Item "$log.$label.png" "$evidence/$label.png" -Force }
function Chest-Text { (Cmd "data get block $store").chat -join ' ' }
function Put([int] $slot, [string] $item) { Cmd "item replace block $store container.$slot with $item" | Out-Null }
# The age of every herb standing in the field.
function Ages {
    @((Ctl blocks 8 100 -4 12 100 -3 | ConvertFrom-Json).blocks | Where-Object { $_[3] -match 'healing_herb' } |
        ForEach-Object { if ($_[3] -match 'age=(\d+)') { [int] $Matches[1] } else { 0 } })
}
function Oldest { $ages = @(Ages); if ($ages.Count) { ($ages | Measure-Object -Maximum).Maximum } else { -1 } }

foreach ($c in 'gamerule spawn_mobs false', 'gamerule advance_time false', 'gamerule advance_weather false', 'gamerule random_tick_speed 0', 'weather clear', 'time set 6000', 'difficulty peaceful', 'gamemode creative') { Try-Cmd $c }
Cmd 'tp @s 0 101 0' | Out-Null
Ctl wait 40 | Out-Null
foreach ($y in 100, 108) { Try-Cmd "fill -16 $y -16 20 $($y + 7) 16 minecraft:air" }
Try-Cmd 'fill -16 99 -16 20 99 16 minecraft:stone'
Go 0.5 100 0.5 0 0

Say 'foundry found HerbTest' | Out-Null
$farmer = $null
foreach ($try in 1..6) {
    if ((Say 'foundry recruit') -notmatch '(\w+) joined') { throw 'No recruit' }
    $name = $Matches[1]
    Say "foundry schedule $name day" | Out-Null
    # A backstory may refuse farm work.
    try { Cmd "foundry priority $name farm 1" | Out-Null; $farmer = $name; break } catch { Note "setup: $_" }
}
if (-not $farmer) { throw 'No recruit farms' }
function Fed { Say "foundry needs $farmer 100 100" | Out-Null }
Say "foundry skill set $farmer farm 4" | Out-Null
Cmd "setblock $store minecraft:chest" | Out-Null
Say "foundry zone stockpile $store $store" | Out-Null
Cmd 'fill 7 98 -6 13 98 -4 minecraft:stone' | Out-Null
Cmd 'fill 8 99 -5 12 99 -5 minecraft:water' | Out-Null
Cmd 'fill 8 99 -4 12 99 -3 minecraft:farmland' | Out-Null
Put 0 'minecraft:wooden_hoe'
Put 1 'foundry_settlements:healing_herb_seeds 16'
Say 'foundry zone farm 8 99 -4 12 99 -3' | Out-Null
Fed
$planted = Wait-Until { @(Ages).Count -ge 6 } 1200 20
Ctl wait 100 | Out-Null
$before = @(Ages)
Note "planted: $($before.Count) herbs, ages $($before -join ' ')"
Check 'a farmer 4 plants healing herbs, all at age 0' ($before.Count -ge 3 -and (Oldest) -eq 0)
Ctl wait 200 | Out-Null
Check 'with random ticks off nothing grows' ((Oldest) -eq 0)
Go 10.5 100 -9 0 25
Evidence-Shot 'herbs-planted'
Check 'nothing herbal is in stock before the growth' (-not (Chest-Text).Contains("`"$herbal`""))

# A hundred times the usual random tick speed: five game days of growth in about a minute.
Try-Cmd 'gamerule random_tick_speed 300'
$seen = [System.Collections.Generic.SortedSet[int]]::new()
$half = $false
foreach ($poll in 1..600) {
    Ctl wait 5 | Out-Null
    $ages = @(Ages)
    foreach ($age in $ages) { [void] $seen.Add($age) }
    if (-not $half -and (Oldest) -ge 3) { $half = $true; Note "half grown: ages $($ages -join ' ')"; Evidence-Shot 'herbs-half-grown' }
    if ($seen.Contains(7) -or (Seconds-Left) -lt 120) { break }
    if ($poll % 40 -eq 0) { Fed }
}
Try-Cmd 'gamerule random_tick_speed 0'
Note "ages seen while growing: $(@($seen) -join ' '); field now: $(@(Ages) -join ' ')"
Check 'the herbs grow by themselves through the ages' (@($seen | Where-Object { $_ -gt 0 -and $_ -lt 7 }).Count -ge 3)
Check 'a herb ripens by itself' ($seen.Contains(7))
Evidence-Shot 'herbs-ripe'
# The farmer harvests the ripe ones, then puts the harvest away when off farm work.
$left = Wait-Until { @(Ages | Where-Object { $_ -eq 7 }).Count -eq 0 } 900 20
Check 'the farmer harvests what ripened' $left
Say "foundry priority $farmer farm 0" | Out-Null
Fed
$stored = Wait-Until { (Chest-Text).Contains("`"$herbal`"") } 900 20
Note "stock after the harvest: $(Chest-Text)"
Check 'the grown herbs become herbal medicine in stock' $stored
