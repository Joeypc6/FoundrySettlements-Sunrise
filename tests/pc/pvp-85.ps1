# Colony against colony (#85) with one player, dot-sourced by the maintainer's game driver in a fresh superflat world.
# The player's colony "Home" is raided by "Rival", a colony of another owner made by /foundry debug. One run per part
# ($env:PVP_PART), each under 10 minutes.
#   1: refused declarations, warning, camp, preparation, march, ladders, the fight, shelter, rally, beaten back.
#   2: a door broken (repair ghost), the stores sacked and plundered, a downed colonist carried off, arson off and on.
# Not covered, needs a second player: the attacker's own messages, loot arriving at its stores, ransom between players.

$part = if ($env:PVP_PART) { [int] $env:PVP_PART } else { 1 }
$evidence = Join-Path $PSScriptRoot '../evidence/pvp-85'
New-Item -ItemType Directory -Force $evidence | Out-Null
. (Join-Path $PSScriptRoot 'events-common.ps1')

# $mark is taken before the step that should cause the line.
function Heard([string] $mark, [string] $text, [int] $seconds) { Wait-Until { Told-Since $mark $text } ($seconds * 20) 20 }
# What a command answers; a refused command throws, and its words are the answer.
function Answer([string] $command) { try { Say $command } catch { Note "/$command refused: $_"; "$_" } }
function Refused([string] $label, [string] $command, [string] $words) {
    $mark = Mark-Chat
    $reply = Answer $command
    Check $label (($reply -match [regex]::Escape($words)) -or (Heard $mark $words 5))
}
# The new colonist's name, tagged fs_home so that "kill the attackers" spares it. With -Guard, one whose backstory
# allows the work: others who turn up stay as plain people of the colony.
function Join-Home([switch] $Guard) {
    foreach ($try in 1..6) {
        Try-Cmd 'tag @e[type=foundry_settlements:colonist] add fs_old'
        $said = Say 'foundry recruit'
        Try-Cmd 'tag @e[type=foundry_settlements:colonist,tag=!fs_old] add fs_home'
        if ($said -notmatch '(\w+) joined') { throw "Nobody joined: $said" }
        $who = $Matches[1]
        if (-not $Guard) { return $who }
        try { Say "foundry priority $who guard 1" | Out-Null; return $who } catch {
            if ("$_" -notmatch 'will never work as') { throw }
            Note "setup: $who cannot be a guard"
        }
    }
    throw 'No recruit can be a guard'
}
function Fire-Camp { "$(Ctl find-block campfire 128)" }
function Camp-Xz([string] $found) {
    $at = [regex]::Match($found, '\[\s*(-?\d+)\s*,\s*(-?\d+)\s*,\s*(-?\d+)\s*\]')
    if ($at.Success) { @([int] $at.Groups[1].Value, [int] $at.Groups[3].Value) } else {
        @([regex]::Match($found, '"x"\s*:\s*(-?\d+)'), [regex]::Match($found, '"z"\s*:\s*(-?\d+)') | ForEach-Object { if ($_.Success) { [int] $_.Groups[1].Value } })
    }
}
function Ring([string] $block) {
    foreach ($wall in '-8 -60 -8 8 -56 -8', '-8 -60 8 8 -56 8', '-8 -60 -7 -8 -56 7', '8 -60 -7 8 -56 7') { Cmd "fill $wall $block" | Out-Null }
}
# Over the colony, in spectator: a spectator is nobody's foe.
function Watch-Home { Cmd 'gamemode spectator' | Out-Null; Go 14 -48 0 90 60 }
# Sends Rival's party and runs the travel; true when the arrival is told.
function Send-Party([int] $guards, [string] $label) {
    $mark = Mark-Chat
    Note (Say "foundry debug pvpraid Rival $guards")
    Watch-Home
    Cmd 'tick sprint 500' | Out-Null
    Check "$label the defender is warned that a party set out" (Heard $mark 'has sent a raid party against Home' 30)
    Check "$label the defender is told the party has arrived" (Heard $mark 'The raid party of Rival has arrived at Home' 90)
    $mark
}

foreach ($c in 'difficulty normal', 'gamerule spawn_mobs false', 'gamerule advance_time false', 'time set 1000', 'weather clear', 'gamemode creative') { Try-Cmd $c }
foreach ($rule in 'pvp_raids_enabled true', 'initial_colony_size 1', 'min_colony_distance 4', 'raid_break_blocks false', 'raid_break_doors true', 'events_enabled false') {
    Note (Say "foundry config $rule")
}
Go 0 -60 0
Note (Say 'foundry found Home')
Go 96 -60 0
Note (Say 'foundry debug colony Rival')
Go 0 -60 0

if ($part -eq 1) {
    Note (Say 'foundry config pvp_allow_kidnap false')
    # Hiring a guard needs a guard hut; it stands clear of the wall put up later.
    Finish-Hut 'guard_hut' -12 -61 10 0 -1 -60 0 | Out-Null
    $guard = Join-Home -Guard
    Say "foundry hire $guard guard" | Out-Null
    Refused 'refused with nobody picked' 'foundry pvpraid launch Rival' 'Pick at least one guard or drafted colonist first'
    Say "foundry pvpraid pick $guard" | Out-Null
    Say 'foundry config pvp_raids_enabled false' | Out-Null
    Refused 'refused while the server has raids off' 'foundry pvpraid launch Rival' 'disabled by the server'
    Say 'foundry config pvp_raids_enabled true' | Out-Null
    Refused 'refused while the own colony has not opted in' 'foundry pvpraid launch Rival' 'Your colony has not opted in'
    Answer 'foundry pvpraid optin' | Out-Null
    Ctl wait 40 | Out-Null
    Refused 'refused for a colony that does not exist' 'foundry pvpraid launch Nowhere' 'There is no such colony to raid'
    Refused 'refused while the other colony has not opted in' 'foundry pvpraid launch Rival' 'That colony has not opted in'
    # With its priority left on, the free place in the hut would take the guard straight back.
    Note (Answer "foundry priority $guard guard 0")
    Note (Answer "foundry fire $guard")
    $civilian = Join-Home
    # A newcomer with a fighting past takes guard work by itself, and then fights instead of sheltering.
    Note (Answer "foundry priority $civilian guard 0")

    # Home's people wait far off and without AI: on the party's way round the wall they would beat it before the
    # player and the guard are tested.
    Try-Cmd 'tp @e[tag=fs_home] -30 -60 -30'
    Try-Cmd 'execute as @e[tag=fs_home] run data merge entity @s {NoAI:1b}'
    Ring 'minecraft:stone'
    $mark = Send-Party 2 'part1'
    $lit = Wait-Until { @(Camp-Xz (Fire-Camp)).Count -eq 2 } 200 20
    $xz = @(Camp-Xz (Fire-Camp))
    Note "camp fire ($lit): $($xz -join ' ')"
    Check 'a camp fire stands outside the claim' ($xz.Count -eq 2 -and [math]::Max([math]::Abs($xz[0]), [math]::Abs($xz[1])) -gt 16)
    Check 'the party does not march during the preparation' (-not (Told-Since $mark 'are attacking'))
    Evidence-Shot 'pvp85-preparing'
    Cmd 'tick sprint 2500' | Out-Null
    Check 'after the wait the defender is told of the attack' (Heard $mark 'The raiders of Rival are attacking' 150)

    $ladder = $false
    foreach ($poll in 1..36) {
        $counts = (Ctl blocks -10 -61 -10 10 -55 10 | ConvertFrom-Json).counts
        if ($counts.'minecraft:ladder') { $ladder = $true; break }
        Ctl wait 100 | Out-Null
    }
    Check 'a stuck attacker puts ladders on the wall' $ladder
    Evidence-Shot 'pvp85-ladders'

    foreach ($wall in '-8 -60 -8 8 -56 -8', '-8 -60 8 8 -56 8', '-8 -60 -7 -8 -56 7', '8 -60 -7 8 -56 7') { Try-Cmd "fill $wall minecraft:air replace minecraft:stone" }
    Try-Cmd 'gamerule natural_health_regeneration false'
    Go 0 -60 0 -90 0
    Cmd 'gamemode survival' | Out-Null
    Try-Cmd 'effect clear @s'
    function Health {
        $reply = (Cmd 'data get entity @s Health').chat -join ' '
        if ($reply -match '(\d+(\.\d+)?)f') { [double]::Parse($Matches[1], [cultureinfo]::InvariantCulture) } else { -1 }
    }
    $before = Health
    $lowest = $before
    foreach ($poll in 1..60) {
        Ctl wait 10 | Out-Null
        $lowest = [math]::Min($lowest, (Health))
        if ($lowest -lt $before) { break }
    }
    Note "health before $before, lowest $lowest"
    Check 'the attackers fight the defending player' ($before -gt 0 -and $lowest -lt $before)
    Evidence-Shot 'pvp85-fight'
    $near = "$(Ctl entities 64 foundry_settlements:colonist)"
    Note "entities near the player: $near"
    # The list of entities carries no names: read the plate off one of them.
    $plate = Answer 'data get entity @e[type=foundry_settlements:colonist,tag=!fs_home,limit=1] CustomName'
    Check 'an attacker is named for its colony' ($plate -match 'Rival')
    Cmd 'gamemode creative' | Out-Null

    # Home's people get their AI back, west of the middle. The party wins by holding it for 30 s, so no long waits.
    Try-Cmd 'execute as @e[tag=fs_home] run data merge entity @s {NoAI:0b}'
    Try-Cmd 'tp @e[tag=fs_home] -12 -60 -6'
    # The guard, let go before the party set out, is taken back on for the fight.
    Note (Answer "foundry priority $guard guard 1")
    Note (Answer "foundry hire $guard guard")
    $fights = Wait-Until { (Say "foundry info $guard") -match 'Doing: Fighting' } 200 20
    Check 'a home guard goes to fight the attackers' $fights
    $sheet = Say "foundry info $civilian"
    Check 'a civilian shelters at home during the attack' ($sheet -match 'Sheltering')
    Note (Answer 'foundry rally')
    Go 0 -52 -14 0 30
    Evidence-Shot 'pvp85-boss-bar-and-flags'

    # With every attacker dead the party is beaten and the defender hears it. Home's own are spared.
    Try-Cmd 'kill @e[type=foundry_settlements:colonist,tag=!fs_home]'
    # The guard may have beaten them already, and by now that line can be out of the chat: the game's log keeps it.
    $gone = Wait-Until { [bool] (Get-Content -LiteralPath "$($drv.home)\logs\latest.log" | Select-String -SimpleMatch 'The raiders of Rival are leaving with nothing') } 1800 20
    Check 'the defender is told the raiders leave with nothing' $gone
    Ctl wait 100 | Out-Null
    Check 'the camp fire goes with the beaten party' (@(Camp-Xz (Fire-Camp)).Count -ne 2)
    Go 0 -60 0
    Answer "foundry menu $civilian mood" | Out-Null
    Ctl wait 20 | Out-Null
    Evidence-Shot 'pvp85-mood-after'
    Ctl close | Out-Null

    # Rival's owner is never online: with no grace left the colony is protected.
    Say 'foundry config pvp_offline_grace_minutes 0' | Out-Null
    Note (Answer "foundry hire $guard guard")
    Refused 'refused while the other owner is offline past the grace time' 'foundry pvpraid launch Rival' 'protected while its owner and officers are offline'
} else {
    foreach ($rule in 'pvp_allow_kidnap true', 'pvp_allow_arson false', 'pvp_target_cooldown_hours 0', 'pvp_attacker_cooldown_hours 0') {
        Note (Say "foundry config $rule")
    }
    $victim = Join-Home
    foreach ($leg in 'left_leg', 'right_leg') { Say "foundry body set $victim $leg missing" | Out-Null }

    # A walled store with one wooden door to the east, where the party comes from, and a plank passage up to the chest.
    Cmd 'setblock 2 -60 0 minecraft:chest' | Out-Null
    foreach ($slot in 0..9) { Cmd "item replace block 2 -60 0 container.$slot with minecraft:cobblestone 64" | Out-Null }
    Say 'foundry zone stockpile 2 -60 0 2 -60 0' | Out-Null
    Ring 'minecraft:stone'
    Cmd 'setblock 8 -60 0 minecraft:oak_door[half=lower,facing=west]' | Out-Null
    Cmd 'setblock 8 -59 0 minecraft:oak_door[half=upper,facing=west]' | Out-Null
    foreach ($row in 1, -1) { Cmd "fill 3 -60 $row 6 -59 $row minecraft:oak_planks" | Out-Null }
    function Stored {
        $said = (Cmd 'data get block 2 -60 0 Items').chat -join ' '
        $sum = 0
        foreach ($m in [regex]::Matches($said, '[Cc]ount: (\d+)')) { $sum += [int] $m.Groups[1].Value }
        $sum
    }
    Ctl wait 100 | Out-Null
    $full = Stored
    Note "cobblestone in the store: $full; $(Say "foundry info $victim")"

    $mark = Send-Party 2 'part2'
    Cmd 'tick sprint 3000' | Out-Null
    Check 'the party marches on the store' (Heard $mark 'The raiders of Rival are attacking' 150)
    Evidence-Shot 'pvp85-at-the-door'
    $sacked = Heard $mark 'items from your stockpiles' 150
    Check 'the sacked store is told to the defender' $sacked
    Evidence-Shot 'pvp85-sacked'
    Check 'the wooden door is broken' ((Block 8 -60 0).block -notlike 'minecraft:oak_door*')
    $ghosts = Answer 'foundry repair'
    Check 'the broken door is kept as damage to repair' ($ghosts -match 'damaged blocks in')
    $left = Stored
    Note "cobblestone before $full, after $left"
    Check 'the party carries items out of the store' ($full -eq 640 -and $left -lt $full)
    Check 'the downed colonist is carried off' (Heard $mark "$victim was captured by Rival" 10)
    $flames = (Ctl blocks -16 -61 -16 16 -55 16 | ConvertFrom-Json).counts
    Note "blocks after the first raid: $($flames | ConvertTo-Json -Compress)"
    Check 'with arson off nothing burns' (-not (Told-Since $mark 'Fire at') -and -not $flames.'minecraft:fire')
    Ctl wait 100 | Out-Null
    Check 'the camp fire goes when the party leaves' (@(Camp-Xz (Fire-Camp)).Count -ne 2)

    # The party walks home before Rival can send again.
    Say 'foundry config pvp_allow_arson true' | Out-Null
    Cmd 'tick sprint 2000' | Out-Null
    Ctl wait 100 | Out-Null
    # A shut plank box round the store: the party can't hold the store, so it stays at the planks. Only every fifth
    # raider carries a torch and each try is a chance, so a bigger party goes.
    Cmd 'fill 3 -60 -1 6 -59 1 minecraft:air' | Out-Null
    foreach ($wall in '-2 -60 -4 6 -56 -4', '-2 -60 4 6 -56 4', '-2 -60 -3 -2 -56 3', '6 -60 -3 6 -56 3') { Cmd "fill $wall minecraft:oak_planks" | Out-Null }
    $mark = Send-Party 6 'arson'
    Cmd 'tick sprint 3000' | Out-Null
    Check 'the second party marches too' (Heard $mark 'The raiders of Rival are attacking' 150)
    Check 'with arson on the raiders set fire to the walls' (Heard $mark 'Fire at' 100)
    Go 14 -52 8 135 40
    Evidence-Shot 'pvp85-arson'
    Try-Cmd 'foundry blaze out'
    Cmd 'gamemode creative' | Out-Null
    Go 0 -60 0
    Answer 'foundry guide pvp' | Out-Null
    Ctl wait 20 | Out-Null
    Evidence-Shot 'pvp85-guide'
    Ctl close | Out-Null
}
