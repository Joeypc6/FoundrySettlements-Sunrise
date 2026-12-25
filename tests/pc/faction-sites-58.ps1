# Faction sites are built in the world, dot-sourced by the maintainer's game driver (flat world). A fast faction clock
# founds sites. On the nearest colony site the town hall stands and a growth house follows. On a second one a plank block
# lies on the first house slot: the town hall stands, and the slot is passed over with nothing written there.
# (A tier 0 colony holds 12 people at most, so its third piece, which needs 12, is not waited for.)
$evidence = Join-Path $PSScriptRoot '../evidence/faction-sites'
New-Item -ItemType Directory -Force $evidence | Out-Null
. (Join-Path $PSScriptRoot 'events-common.ps1')

function Sites {
    try { Ctl save-all | Out-Null } catch { Note "save-all: $($_.Exception.Message)" }
    Ctl wait 20 | Out-Null
    $files = @(Get-ChildItem "$instance\saves\$world\foundry_settlements\regions\*.json" -ErrorAction SilentlyContinue)
    foreach ($f in $files) { try { @((Get-Content -LiteralPath $f.FullName -Raw | ConvertFrom-Json).sites) } catch { } }
}
function Key-Of($site) { "$($site.name) $(ConvertTo-Json $site.key -Compress)" }
function Site-Named($key) { @(Sites | Where-Object { (Key-Of $_) -eq $key }) | Select-Object -First 1 }
# Whether anything but air is in the box: it is compared with the empty sky above it.
function Built([int] $x, [int] $z, [int] $r = 12, [int] $low = -60) {
    try { $said = (Cmd "execute if blocks $($x - $r) $low $($z - $r) $($x + $r) -48 $($z + $r) $($x - $r) 200 $($z - $r) all").chat -join ' ' } catch { $said = "$_" }
    if ($said -notmatch 'Test (passed|failed)') { Note "compare at $x ${z}: $said" }
    $said -match 'Test failed'
}
function View([int] $x, [int] $z, [string] $label) {
    Camera $x -20 ($z - 48) 0 40
    Ctl wait 100 | Out-Null
    Clean-Shot $label
}

foreach ($c in 'gamerule spawn_mobs false', 'difficulty peaceful', 'gamemode creative', 'foundry config events_enabled false') { Try-Cmd $c }
Camera 0 -59 0 0 0
foreach ($c in 'foundry config faction_expansion_percent 100', 'foundry config faction_expansion_days 1', 'foundry config debug_faction_speed 1000') { Say $c | Out-Null }
Ctl wait 100 | Out-Null
Say 'foundry config debug_faction_speed 1' | Out-Null
Say 'foundry config factions_enabled false' | Out-Null
$founded = Say 'foundry sites founded'
$all = @(Sites)
Note "sites in the region files: $($all.Count)"
$colony = 'medieval_birch', 'medieval_oak', 'medieval_spruce', 'medieval_dark_oak', 'asian', 'caledonia', 'lostmesacity', 'desertoasis', 'shire', 'incan', 'colonial', 'warpednetherlands'
$planned = @($all | Where-Object { $_.state -eq 'Planned' -and $_.style -in $colony -and $_.built -eq 0 } | Sort-Object { $_.pos[0] * $_.pos[0] + $_.pos[1] * $_.pos[1] })
Check 'two planned colony sites exist' ($planned.Count -ge 2)
# Loads the ground around a site, stands well off it, and lets the builder at it; returns once the town hall is up.
function Build-Town($s, [scriptblock] $before) {
    $key = Key-Of $s
    $x = [int] $s.pos[0]; $z = [int] $s.pos[1]
    Note "site: $($s.name), $($s.style), at $x $z, population $($s.population)"
    Say "forceload add $($x - 56) $($z - 56) $($x + 56) $($z + 56)" | Out-Null
    Camera ($x - 90) -40 ($z - 90) -45 25
    Ctl wait 100 | Out-Null
    if ($before) { & $before }
    Check "$($s.name): nothing stands on the town hall slot yet" (-not (Built $x $z))
    Say 'foundry config factions_enabled true' | Out-Null
    $first = Wait-Until { $now = Site-Named $key; $now -and $now.built -ge 1 -and $now.state -eq 'Inhabited' } 600 40
    Check "$($s.name): inhabited" $first
    Check "$($s.name): the town hall piece stands" (Built $x $z)
}
if ($planned.Count -ge 2) {
    $s = $planned[0]; $key = Key-Of $s; $x = [int] $s.pos[0]; $z = [int] $s.pos[1]
    Build-Town $s $null
    # Growth needs people (8 for the first house): the faction clock runs again.
    Say 'foundry config debug_faction_speed 1000' | Out-Null
    $grown = Wait-Until { $now = Site-Named $key; $now.built -ge 2 } 1200 100
    Say 'foundry config debug_faction_speed 1' | Out-Null
    $now = Site-Named $key
    Note "first site: state $($now.state) built $($now.built) population $($now.population)"
    Check 'a growth step was taken' $grown
    Check 'the growth piece stands on the first house slot' (Built ($x + 36) $z 6)
    View $x $z 'site'
    Say 'foundry config factions_enabled false' | Out-Null

    $s = $planned[1]; $key = Key-Of $s; $x = [int] $s.pos[0]; $z = [int] $s.pos[1]
    $marker = "$($x + 36) -60 $z"
    Build-Town $s {
        Try-Cmd "setblock $marker minecraft:oak_planks"
        Check 'the plank block is on the house slot' (Is-Block $marker 'minecraft:oak_planks')
    }
    Say 'foundry config debug_faction_speed 1000' | Out-Null
    $past = Wait-Until { $now = Site-Named $key; $now.built -ge 2 } 1200 100
    Say 'foundry config debug_faction_speed 1' | Out-Null
    $now = Site-Named $key
    Note "second site: state $($now.state) built $($now.built) population $($now.population)"
    Check 'the blocked house slot was passed' $past
    Check 'nothing was written above the planks' (-not (Built ($x + 36) $z 6 -59))
    Check 'the plank block on the house slot is untouched' (Is-Block $marker 'minecraft:oak_planks')
    View $x $z 'blocked'
    Say 'foundry config factions_enabled false' | Out-Null
}
Say 'foundry sites founded' | Out-Null
