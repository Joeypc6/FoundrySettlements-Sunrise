# A faction colony's resident with hurt legs (#93, recipe injuries-93-218 step 9): a colony site is built on the flat
# world, one of its residents is hit on the legs with a stick, limps, and at last lies down. The limp is only a way of
# drawing the body, so the pictures are the evidence for it; the wounds are read from the overlay's chat lines.
$evidence = Join-Path $PSScriptRoot '../evidence/limp-93'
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
# How often the overlay has told of a blow on a leg or foot (the whole chat: nothing else here strikes).
function Leg-Hits { [regex]::Matches((Chat-Text), '(?i)Hit (left|right) (leg|foot)[^(]*\(organ:').Count }
$res = '@e[tag=fs_res,limit=1]'
# A downed unit loses its AI and lies (engine/raid_damage.rs pose).
function Lies { try { ((Cmd "data get entity $res NoAI").chat -join ' ') -match '1b' } catch { $false } }
# The resident is turned north, so its left side is west of its centre; the player strikes from two blocks north.
function Strike-Legs([double] $west) {
    $at = Entity-Pos $res
    if (-not $at) { return }
    Try-Cmd "tp $res $($at[0]) $($at[1]) $($at[2]) 180 0"
    Go $at[0] $at[1] ($at[2] - 2) 0 30
    Ctl look-at ($at[0] - $west) ($at[1] + 0.45) $at[2] | Out-Null
    # The server reads the aim from the last movement packet: an attack in the same tick lands where the old aim pointed.
    Ctl wait 3 | Out-Null
    Ctl attack | Out-Null
    Ctl wait 25 | Out-Null
}

foreach ($c in 'gamerule spawn_mobs false', 'difficulty peaceful', 'gamemode creative', 'foundry config events_enabled false', 'time set 6000', 'gamerule advance_time false') { Try-Cmd $c }
Camera 0 -59 0 0 0
foreach ($c in 'foundry config faction_expansion_percent 100', 'foundry config faction_expansion_days 1', 'foundry config debug_faction_speed 1000') { Say $c | Out-Null }
Ctl wait 100 | Out-Null
Say 'foundry config debug_faction_speed 1' | Out-Null
Say 'foundry config factions_enabled false' | Out-Null
Say 'foundry sites founded' | Out-Null
$colony = 'medieval_birch', 'medieval_oak', 'medieval_spruce', 'medieval_dark_oak', 'asian', 'caledonia', 'lostmesacity', 'desertoasis', 'shire', 'incan', 'colonial', 'warpednetherlands'
$planned = @(Sites | Where-Object { $_.state -eq 'Planned' -and $_.style -in $colony -and $_.built -eq 0 } | Sort-Object { $_.pos[0] * $_.pos[0] + $_.pos[1] * $_.pos[1] })
if (-not $planned.Count) { throw 'No planned colony site' }
$s = $planned[0]; $key = Key-Of $s; $x = [int] $s.pos[0]; $z = [int] $s.pos[1]
Note "site: $($s.name), $($s.style), at $x $z, population $($s.population)"
Say "forceload add $($x - 56) $($z - 56) $($x + 56) $($z + 56)" | Out-Null
# The builder places no piece with a player within 48 blocks of it (core/colony_build.rs): stand well off.
Camera ($x - 90) -40 ($z - 90) -45 25
Ctl wait 100 | Out-Null
Say 'foundry config factions_enabled true' | Out-Null
$selector = '@e[tag=foundry_faction_npc,type=foundry_settlements:colonist]'
$up = Wait-Until { $now = Site-Named $key; $now -and $now.built -ge 1 -and $now.state -eq 'Inhabited' } 1500 40
Note "the town hall is up and the site inhabited: $up"
$there = $up -and (Wait-Until { (Count-Entity $selector) -ge 1 } 600 20)
$checks = [ordered]@{ 'a resident stands in the built colony' = $there; 'a blow lands on a resident''s leg' = $false; 'the hurt resident lives' = $false; 'the hurt resident walks on for the pictures' = $false; 'the hurt resident lies down after more blows' = $false }
if ($there) {
    Cmd "tag @e[tag=foundry_faction_npc,type=foundry_settlements:colonist,limit=1,sort=nearest] add fs_res" | Out-Null
    Try-Cmd 'kill @e[tag=foundry_faction_npc,tag=!fs_res]'
    # Out of the town hall onto open grass north of it, where nothing stands between the player and its legs.
    Cmd "tp $res $x -60 $($z - 30) 180 0" | Out-Null
    Ctl wait 20 | Out-Null
    Say 'foundry debug hitboxes' | Out-Null
    Cmd 'item replace entity @s weapon.mainhand with minecraft:stick' | Out-Null
    Cmd 'attribute @s minecraft:attack_damage base set 4' | Out-Null
    Note "resident at $(Entity-Pos $res)"
    foreach ($west in 0.11, -0.11, 0.11, -0.11) { Strike-Legs $west; if ((Leg-Hits) -ge 2) { break } }
    $checks['a blow lands on a resident''s leg'] = (Leg-Hits) -ge 1
    Note "blows told on legs or feet: $(Leg-Hits); $(Chat-Text | Select-String -Pattern 'Hit [^,]*' -AllMatches | ForEach-Object { $_.Matches.Value } | Select-Object -Last 4)"
    $checks['the hurt resident lives'] = (Count-Entity $res) -eq 1
    # A limp is a way of walking: photograph it from the side only while it is on the move.
    # A villager's brain stays in panic while whoever struck it is within 6 blocks: step well away until it strolls.
    $p = Entity-Pos $res
    if ($p) { Go ($p[0] - 14) ([math]::Floor($p[1])) $p[2] -90 10 }
    Ctl wait 100 | Out-Null
    $walked = 0
    foreach ($look in 1..90) {
        $from = Entity-Pos $res
        Ctl wait 6 | Out-Null
        $to = Entity-Pos $res
        if (-not $from -or -not $to) { continue }
        $dx = $to[0] - $from[0]; $dz = $to[2] - $from[2]
        if ([math]::Sqrt($dx * $dx + $dz * $dz) -lt 0.3) { continue }
        $walked++
        $eye = if ([math]::Abs($dx) -gt [math]::Abs($dz)) { @($to[0], ($to[2] - 4)) } else { @(($to[0] - 4), $to[2]) }
        Aim $eye[0] ([math]::Floor($to[1])) $eye[1] @($to[0], ($to[1] + 0.8), $to[2])
        Evidence-Shot "limp-$walked"
        Note "walking from $from to $to"
        if ($walked -ge 4) { break }
    }
    $checks['the hurt resident walks on for the pictures'] = $walked -ge 1
    # Harder blows of the same stick, with its health topped up: the body must put it down, not the loss of health.
    Cmd 'attribute @s minecraft:attack_damage base set 6' | Out-Null
    foreach ($i in 1..30) {
        if ((Count-Entity $res) -ne 1 -or (Lies)) { break }
        Try-Cmd "data merge entity $res {Health:20f}"
        Strike-Legs $(if ($i % 2) { -0.11 } else { 0.11 })
    }
    $p = Entity-Pos $res
    if ($p) {
        Aim ($p[0] - 3.5) ([math]::Floor($p[1]) + 1) $p[2] @($p[0], ($p[1] + 0.2), $p[2])
        Ctl wait 20 | Out-Null
        Evidence-Shot 'down'
        # From straight above, with the hit boxes: head and body must lie where the boxes are.
        Cmd 'gamemode spectator' | Out-Null
        Aim $p[0] ($p[1] + 1.2) ($p[2] + 0.05) @($p[0], $p[1], $p[2])
        Ctl wait 40 | Out-Null
        Clean-Shot 'down-top'
        Cmd 'gamemode creative' | Out-Null
    }
    $down = (Count-Entity $res) -eq 1 -and (Lies)
    Note "after the blows: lying $down; blows on legs or feet $(Leg-Hits)"
    $checks['the hurt resident lies down after more blows'] = $down
    if ($down) {
        # Turned to 0 its head is to the south (+z): the feet to the north, its left to the west (-x).
        $p = Entity-Pos $res
        # Where it lies: `~ ~ ~` would be the player's place, not the resident's.
        Try-Cmd "tp $res $($p[0]) $($p[1]) $($p[2]) 0 0"
        Ctl wait 40 | Out-Null
        Cmd 'gamemode spectator' | Out-Null
        Aim $p[0] ($p[1] + 1.2) ($p[2] + 0.05) @($p[0], $p[1], $p[2])
        Ctl wait 40 | Out-Null
        Clean-Shot 'down-top-0'
        Cmd 'gamemode creative' | Out-Null
        # A blow from beside at a point of the drawn body (`side` -1 from the west, 1 from the east); what was told.
        function Poke([int] $side, [double] $dx, [double] $dz) {
            # No health top-up here: `data merge` reloads the entity, which stands it up for a moment.
            # On a block of its own: the ground round the colony site is uneven.
            Aim ($p[0] + 2 * $side) $p[1] ($p[2] + $dz) @(($p[0] + $dx), ($p[1] + 0.15), ($p[2] + $dz))
            Ctl wait 10 | Out-Null
            $mark = Mark-Chat
            Ctl attack | Out-Null
            Ctl wait 25 | Out-Null
            foreach ($part in 'Left arm', 'Right arm', 'Left hand', 'Right hand', 'Left leg', 'Right leg', 'Left foot', 'Right foot', 'Torso', 'Head', 'Neck') {
                if (Told-Since $mark "Hit $part") { return $part }
            }
            'nothing'
        }
        $left = Poke -1 -0.31 0.1
        $right = Poke 1 0.31 0.1
        $foot = Poke -1 -0.11 -0.75
        Note "a blow at the drawn left arm: $left; at the right arm: $right; at the left foot, past the 0.6 pick box: $foot"
        $checks['a blow at the drawn left arm is told on the left arm or hand'] = $left -in 'Left arm', 'Left hand'
        $checks['a blow at the drawn right arm is told on the right arm or hand'] = $right -in 'Right arm', 'Right hand'
    }
}
foreach ($k in $checks.Keys) { Note ("LIMP93 $k " + $(if ($checks[$k]) { 'PASS' } else { 'FAIL' })) }
$ok = -not ($checks.Values -contains $false)
