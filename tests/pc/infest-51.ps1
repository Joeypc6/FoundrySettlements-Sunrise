# Infestation proof (#51), dot-sourced by the maintainer's game driver: a fresh creative superflat world with a
# hand-built cave (tests/recipes/infest-i0.md, specs/INFESTATION.md). Run with Frontier (and Jade) as extra mods.
# Set INFEST51_PART to 1 (spot, hive, insects, ageing, window, map) or 2 (guards clear it).

$part = if ($env:INFEST51_PART) { $env:INFEST51_PART } else { '1' }
if ($part -notin '1', '2') { throw "INFEST51_PART is 1 or 2, not '$part'" }
$evidence = Join-Path $PSScriptRoot '../evidence/infest-51'
New-Item -ItemType Directory -Force $evidence | Out-Null
$checks = [ordered]@{}
. (Join-Path $PSScriptRoot 'events-common.ps1')
$mods = @((Get-Content -LiteralPath (Join-Path $build 'native-mods.json') -Raw | ConvertFrom-Json).libraries | ForEach-Object { $_.mod })
Note "mods in the build: $($mods -join ', ')"

function At-Text($p) { "$($p[0]) $($p[1]) $($p[2])" }
function Hives($camp) { @(@($camp.infest_sites) | Where-Object { $_.kind -match 'hive' }) }
function Jelly { Count-Entity '@e[type=item,nbt={Item:{id:"foundry_settlements:hive_jelly"}}]' }
function Insects { Count-Entity '@e[tag=foundry.hive]' }
function Widgets($pattern) { @((Ctl ui | ConvertFrom-Json).widgets | Where-Object { $_.label -match $pattern }) }
# Stand inside the room, four blocks from the hive towards the room's middle, and look at it. No barrier: the floor is stone.
function Face-Hive($p, [double] $back = 4) {
    $hx = $p[0] + 0.5; $hz = $p[2] + 0.5
    $dx = 33.5 - $hx; $dz = 0.5 - $hz; $d = [math]::Sqrt($dx * $dx + $dz * $dz)
    if ($d -lt 1) { $dx = -1; $dz = 0; $d = 1 }
    $x = $hx + $dx / $d * $back; $z = $hz + $dz / $d * $back
    $yaw = [math]::Round([math]::Atan2(-($hx - $x), $hz - $z) * 180 / [math]::PI, 1)
    $pitch = [math]::Round([math]::Atan2(101.62 - ($p[1] + 0.5), [math]::Sqrt(($hx - $x) * ($hx - $x) + ($hz - $z) * ($hz - $z))) * 180 / [math]::PI, 1)
    Go $x 100 $z $yaw $pitch
}

$names = @(New-EventColony 4 64)
foreach ($c in 'kill @e[type=item]', 'foundry config infestation_auto_clear false') { Try-Cmd $c }
# Two guard huts are the colony's buildings near the cave; the first tier takes two guards.
Finish-Hut 'guard_hut' -12 99 10 0 -1 100 0 | Out-Null
Finish-Hut 'guard_hut' 12 99 10 0 -1 100 0 | Out-Null
# The cave: a stone hill east of the colony with a dark room inside, eleven blocks of rock over it.
Go 20.5 116 0.5 -90 40
Try-Cmd 'fill 18 99 -22 50 113 22 minecraft:stone'
Try-Cmd 'fill 24 100 -16 42 102 16 minecraft:air'
Try-Cmd 'effect give @s minecraft:night_vision 600 0 true'

# A first outbreak, for both parts.
function Start-Outbreak {
    Go 33.5 100 0.5 -90 10
    Ctl wait 40 | Out-Null
    $spot = Say 'foundry infest here'
    $checks['the dark room is an eligible spot'] = $spot -match 'eligible' -and $spot -notmatch 'not eligible'
    Go 0.5 100 -6.5 0 25
    Try-Cmd 'difficulty easy'
    Say 'foundry event infestation' | Out-Null
    $told = Wait-Until { (Chat-Text) -match 'An infestation of \d+ hive|No eligible cell' } 600 20
    Note "outbreak message seen $told; insects coming: $(Told 'Insects are coming out of the rock')"
}

if ($part -eq '1') {
    Event-Block 'site' @('a hive site is saved and the hive block stands', 'the hive brought insects') {
        Start-Outbreak
        $camp = Read-Camp
        $hives = @(Hives $camp)
        Note "sites in the save: $(Json $camp.infest_sites)"
        if (-not $hives.Count) { throw 'no hive site' }
        $p = @($hives[0].pos)
        $checks['site a hive site is saved and the hive block stands'] = Is-Block (At-Text $p) 'foundry_settlements:hive'
        $born = Insects
        Note "hive-born insects: $born"
        try { Say 'attribute @e[tag=foundry.hive,limit=1] minecraft:max_health get' | Out-Null } catch { Note "max health: $_" }
        $checks['site the hive brought insects'] = $born -ge 1
        Face-Hive $p
        Ctl wait 20 | Out-Null
        Evidence-Shot '1-hive-and-insects'
        Note "block data: $((Cmd "data get block $(At-Text $p)").chat -join ' ')"
    }

    Event-Block 'window' @('the Infestation page opens from the town hall', 'its Clear button marks the hive') {
        Go 0.5 100 -6.5 0 25
        # The strip's icons are not in `Ctl ui`, and some pages draw no strip: open the hall anew for each spot.
        $clear = @()
        foreach ($i in 0..19) {
            Open-Window 'foundry hall'
            Ctl click-at 125 (292 - 8 * $i) | Out-Null
            Ctl wait 15 | Out-Null
            $clear = @(Widgets '^Clear$')
            if ($clear.Count) { break }
            Close-Windows
        }
        Evidence-Shot '1-infestation-page'
        $checks['window the Infestation page opens from the town hall'] = $clear.Count -ge 1
        if ($clear.Count) {
            Ctl click $clear[0].id | Out-Null
            Ctl wait 40 | Out-Null
            Evidence-Shot '1-infestation-page-marked'
            $marked = @((Read-Camp).infest_sites)[0]
            Note "after Clear: clear $($marked.clear), left $($marked.left)"
            $checks['window its Clear button marks the hive'] = $marked.clear -eq $true
            $leave = @(Widgets '^Leave$')
            if ($leave.Count) { Ctl click $leave[0].id | Out-Null; Ctl wait 20 | Out-Null }
        }
        Close-Windows
    }

    if ($mods -contains 'frontier') {
        Event-Block 'map' @('the world map opens with the colony') {
            Go 10.5 100 -6.5 -90 20
            Ctl wait 100 | Out-Null
            Cmd 'frontier map' | Out-Null
            Ctl wait 40 | Out-Null
            $checks['map the world map opens with the colony'] = (Ctl screen | ConvertFrom-Json).screen -ne 'playing'
            Evidence-Shot '1-map'
            foreach ($i in 1..4) { if ((Ctl screen | ConvertFrom-Json).screen -eq 'playing') { break }; Ctl close | Out-Null; Ctl sleep 0.5 | Out-Null }
        }
    } else { Note 'map: Frontier is not in the build, so no map mark was looked at' }

    Event-Block 'ageing' @('jelly gathers beside the hive', 'an old hive spreads') {
        $camp = Read-Camp
        $hives = @(Hives $camp)
        if (-not $hives.Count) { throw 'no hive site' }
        $p = @($hives[0].pos)
        Go 33.5 100 0.5 -90 10
        Try-Cmd 'kill @e[type=item]'
        Note (Say 'foundry infest')
        Say 'foundry infest age 12000' | Out-Null
        Ctl wait 100 | Out-Null
        $jelly = Jelly
        Note "jelly stacks after ageing 12000 ticks: $jelly"
        $checks['ageing jelly gathers beside the hive'] = $jelly -ge 1
        Face-Hive $p 3
        Ctl wait 20 | Out-Null
        Evidence-Shot '1-jelly'
        $before = @(Hives (Read-Camp)).Count
        Go 33.5 100 0.5 -90 10
        Say 'foundry infest age 48000' | Out-Null
        Ctl wait 100 | Out-Null
        Note (Say 'foundry infest')
        $camp = Read-Camp
        $after = @(Hives $camp)
        Note "hive sites $before -> $($after.Count): $(Json $camp.infest_sites)"
        $new = @($after | Where-Object { (At-Text $_.pos) -ne (At-Text $p) })
        $checks['ageing an old hive spreads'] = $after.Count -gt $before -and $new.Count -ge 1 -and (Is-Block (At-Text $new[0].pos) 'foundry_settlements:hive')
        if ($new.Count) { Face-Hive @($new[0].pos) 5; Ctl wait 20 | Out-Null; Evidence-Shot '1-spread' }
    }

    if ($mods -contains 'jade') {
        Event-Block 'jade' @('the hive is shown') {
            $p = @(@(Hives (Read-Camp))[0].pos)
            Face-Hive $p 3
            Ctl wait 40 | Out-Null
            $seen = (Ctl looking-at | ConvertFrom-Json)
            Note "looking at: $(Json $seen)"
            $checks['jade the hive is shown'] = (Json $seen) -match 'foundry_settlements:hive'
            Evidence-Shot '1-jade-hive'
        }
    }
} else {
    Event-Block 'clearing' @('one guard is not enough', 'two guards clear the hive', 'the cleared hive leaves jelly', 'every colonist gets the thought') {
        # A way in from the colony's side: colonists do not dig.
        Try-Cmd 'fill 18 100 0 23 101 1 minecraft:air'
        Try-Cmd 'foundry config infestation_auto_clear true'
        function Arm([string] $name) {
            $camp = Read-Camp
            $id = Uuid-Text (Person $camp $name).uuid
            Try-Cmd "item replace entity $id weapon.mainhand with minecraft:iron_sword"
            foreach ($piece in 'head:helmet', 'chest:chestplate', 'legs:leggings', 'feet:boots') { $slot, $kind = $piece -split ':'; Try-Cmd "item replace entity $id armor.$slot with minecraft:iron_$kind" }
            # The proof is the job, not who wins the fight.
            Try-Cmd "effect give $id minecraft:resistance 1200 3"
        }
        Say "foundry hire $($names[0]) guard" | Out-Null
        Arm $names[0]
        Start-Outbreak
        $camp = Read-Camp
        $hives = @(Hives $camp)
        if (-not $hives.Count) { throw 'no hive site' }
        $p = @($hives[0].pos)
        Try-Cmd 'kill @e[type=item]'
        # The guard fights off the insects first, then takes the job and waits for a second.
        $waits = Wait-Until { ((Cmd "foundry info $($names[0])").chat -join ' ') -match 'Needs 2 guards' } 1600 40
        Note (Say "foundry info $($names[0])")
        $checks['clearing one guard is not enough'] = $waits -and (Is-Block (At-Text $p) 'foundry_settlements:hive')
        Say "foundry hire $($names[1]) guard" | Out-Null
        Arm $names[1]
        Note (Say 'foundry infest')
        $pictured = $false
        $turn = 0
        while ((Is-Block (At-Text $p) 'foundry_settlements:hive') -and (Seconds-Left) -gt 140) {
            if ($turn++ % 6 -eq 0) {
                foreach ($n in $names[0..1]) {
                    $said = (Cmd "foundry info $n").chat -join ' '
                    Note "${n}: $([regex]::Match($said, 'Doing: .*?(?= Skills)').Value); $([regex]::Match($said, 'Health \d+/\d+').Value)"
                }
            }
            Sprint 200
            if (-not $pictured) {
                $near = Count-Entity "@e[type=foundry_settlements:colonist,x=$($p[0]),y=$($p[1]),z=$($p[2]),distance=..13]"
                if ($near -ge 2) { Face-Hive $p 6; Ctl wait 10 | Out-Null; Evidence-Shot '2-guards-at-hive'; $pictured = $true }
            }
        }
        $gone = Is-Block (At-Text $p) 'minecraft:air'
        # Counted at once: hungry colonists eat the jelly.
        $jelly = Jelly
        # An insect the guards do not see holds back the reward until the player deals with it.
        if (-not (Told 'The infestation is cleared')) { Note "insects still alive: $(Insects); the player finishes them"; Try-Cmd 'kill @e[tag=foundry.hive]' }
        $done = Wait-Until { Told 'The infestation is cleared' } 600 20
        $camp = Read-Camp
        $left = @(Hives $camp)
        Note "cleared letter $done; hive sites left $($left.Count); insects $(Insects)"
        $checks['clearing two guards clear the hive'] = $gone -and $left.Count -eq 0
        Note "jelly stacks on the floor: $jelly"
        $checks['clearing the cleared hive leaves jelly'] = $gone -and $jelly -ge 1
        Face-Hive $p 3
        Ctl wait 20 | Out-Null
        Evidence-Shot '2-cleared'
        $glad = @(@($camp.colonists) | Where-Object { @($_.thoughts.list | Where-Object { $_.key -eq 'defeated_infestation' }).Count })
        $checks['clearing every colonist gets the thought'] = $done -and $glad.Count -eq @($camp.colonists).Count -and $glad.Count -ge 1
        Window-Shot "foundry menu $($names[0]) mood" '2-mood'
    }
}

foreach ($k in $checks.Keys) { Note ("INFEST51 part $part $k " + $(if ($checks[$k]) { 'PASS' } else { 'FAIL' })) }
$ok = -not ($checks.Values -contains $false)
