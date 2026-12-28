# Colony against colony (#85) with one player, dot-sourced by the maintainer's game driver in a fresh superflat world.
# The player's colony "Home" is raided by "Rival", a colony of another owner made by /foundry debug. One run per part
# ($env:PVP_PART), each under 10 minutes.
#   1: refused declarations, warning, camp, preparation, march, ladders, the fight, shelter, rally, beaten back,
#      and both raid cooldowns.
#   2: a hut door broken (repair ghost), the stores sacked and plundered, a downed colonist carried off, arson off and on.
#   3: (needs Frontier, -ExtraSmods) a downed colonist close up, the R map marker, three attackers, a captive and its
#      ransom, then Home raids Rival and the loot arrives.
#   4: (needs Frontier) Home takes a downed Rival colonist: the R marker from the attacker's side, the captive in Home's
#      prison, the price Home asks and the mood after the raid.
#   5: a store walled in all round that the party has to break into, and the defender's mood. The horn and its
#      subtitle can't be checked: the test game has no sound, and Sunrise shows no subtitle for a sound it skips.
# Not covered: two players over LAN. A ransom can't be paid with one player: only the captor colony's own people can
# ask a price for a colony's captive, and nobody but its owner can give a player a rank in Rival.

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
function Watch-Home { Try-Cmd 'gamemode spectator'; Go 14 -48 0 90 60 }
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
    Try-Cmd 'tag @e[type=foundry_settlements:colonist,tag=!fs_old] add fs_civ'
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
    # The civilian stands well away from where the guard goes to meet them: one that is cornered fights.
    Try-Cmd 'tp @e[tag=fs_civ] -24 -60 -24'
    $shelters = Wait-Until { (Say "foundry info $civilian") -match 'Sheltering' } 100 10
    Check 'a civilian shelters at home during the attack' $shelters
    # The guard, let go before the party set out, is taken back on for the fight.
    Note (Answer "foundry priority $guard guard 1")
    Note (Answer "foundry hire $guard guard")
    # The sheet says "Fight the ..." on the way there and "Fighting the ..." in the blows.
    $fights = Wait-Until { (Say "foundry info $guard") -match 'Doing: Fight' } 200 20
    Check 'a home guard goes to fight the attackers' $fights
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

    # The other way round: Home's guard sets out against Rival and is called back. Another raid is refused, first for
    # Home's own cooldown, and with that one off for Rival's.
    # Still picked from the start of the run: `pick` again would take the guard off the party.
    Note (Answer "foundry hire $guard guard")
    $mark = Mark-Chat
    Note (Answer 'foundry pvpraid launch Rival')
    Check 'the attacker is told its party set out' (Heard $mark 'Your raid party set out for Rival' 10)
    Note (Answer 'foundry pvpraid recall')
    Cmd 'tick sprint 1500' | Out-Null
    Check 'the attacker is told its party is home' (Heard $mark 'Your raid party is home' 30)
    # A launch empties the picked list.
    Note (Answer "foundry pvpraid pick $guard")
    Refused 'a second raid is refused during the attacker cooldown' 'foundry pvpraid launch Rival' 'still on its outgoing raid cooldown'
    Say 'foundry config pvp_attacker_cooldown_hours 0' | Out-Null
    # The target's cooldown counts from a party's arrival, so this one goes all the way before it is called back.
    $mark = Mark-Chat
    Note (Answer 'foundry pvpraid launch Rival')
    Check 'with its own cooldown off the colony can raid again' (Heard $mark 'Your raid party set out for Rival' 10)
    # A sprint runs on after its command answers: wait for its end, or the recall overtakes the party.
    foreach ($leg in 'there', 'back') {
        $sprint = Mark-Chat
        Cmd 'tick sprint 2500' | Out-Null
        Heard $sprint 'Sprint completed' 120 | Out-Null
        if ($leg -eq 'there') { Note (Answer 'foundry pvpraid recall') }
    }
    Check 'that party comes home too' (Heard $mark 'Your raid party is home' 30)
    Note (Answer "foundry pvpraid pick $guard")
    Refused 'the raided colony is protected by the target cooldown' 'foundry pvpraid launch Rival' 'protected by its recent raid cooldown'

    # Rival's owner is never online: with no grace left the colony is protected.
    Say 'foundry config pvp_offline_grace_minutes 0' | Out-Null
    Note (Answer "foundry hire $guard guard")
    Refused 'refused while the other owner is offline past the grace time' 'foundry pvpraid launch Rival' 'protected while its owner and officers are offline'
} elseif ($part -eq 2) {
    foreach ($rule in 'pvp_allow_kidnap true', 'pvp_allow_arson false', 'pvp_target_cooldown_hours 0', 'pvp_attacker_cooldown_hours 0') {
        Note (Say "foundry config $rule")
    }
    $victim = Join-Home
    foreach ($leg in 'left_leg', 'right_leg') { Say "foundry body set $victim $leg missing" | Out-Null }

    # The store stands deep in a finished prison hut, turned so that its one wooden door faces east, where the party
    # comes from. Only a colony building's blocks are kept as damage, so the door has to be a building's own.
    Finish-Hut 'medievaloak.prison1' 16 -60 0 3 -1 -60 0 | Out-Null
    Ctl wait 100 | Out-Null
    Check 'the hut door is in place' ((Block 18 -60 0).block -like 'minecraft:oak_door*')
    Cmd 'setblock 15 -60 2 minecraft:chest' | Out-Null
    foreach ($slot in 0..9) { Cmd "item replace block 15 -60 2 container.$slot with minecraft:cobblestone 64" | Out-Null }
    Say 'foundry zone stockpile 15 -60 2 15 -60 2' | Out-Null
    function Stored {
        $said = (Cmd 'data get block 15 -60 2 Items').chat -join ' '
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
    Check 'the wooden door is broken' ((Block 18 -60 0).block -notlike 'minecraft:oak_door*')
    $ghosts = Answer 'foundry repair'
    Check 'the broken door is kept as damage to repair' ($ghosts -match 'damaged blocks in')
    $left = Stored
    Note "cobblestone before $full, after $left"
    Check 'the party carries items out of the store' ($full -eq 640 -and $left -lt $full)
    Check 'the downed colonist is carried off' (Heard $mark "$victim was captured by Rival" 10)
    $flames = (Ctl blocks -16 -61 -16 24 -55 16 | ConvertFrom-Json).counts
    Note "blocks after the first raid: $($flames | ConvertTo-Json -Compress)"
    Check 'with arson off nothing burns' (-not (Told-Since $mark 'Fire at') -and -not $flames.'minecraft:fire')
    Ctl wait 100 | Out-Null
    Check 'the camp fire goes when the party leaves' (@(Camp-Xz (Fire-Camp)).Count -ne 2)

    # The party walks home before Rival can send again.
    Say 'foundry config pvp_allow_arson true' | Out-Null
    Cmd 'tick sprint 2000' | Out-Null
    Ctl wait 100 | Out-Null
    # A shut plank box round the hut: the party can't hold the store, so it stays at the planks. Only every fifth
    # raider carries a torch and each try is a chance, so a bigger party goes.
    foreach ($wall in '8 -60 -6 20 -56 -6', '8 -60 6 20 -56 6', '8 -60 -5 8 -56 5', '20 -60 -5 20 -56 5') { Cmd "fill $wall minecraft:oak_planks" | Out-Null }
    $mark = Send-Party 6 'arson'
    Cmd 'tick sprint 3000' | Out-Null
    Check 'the second party marches too' (Heard $mark 'The raiders of Rival are attacking' 150)
    Check 'with arson on the raiders set fire to the walls' (Heard $mark 'Fire at' 100)
    Go 26 -50 12 135 40
    Evidence-Shot 'pvp85-arson'
    Try-Cmd 'foundry blaze out'
    Cmd 'gamemode creative' | Out-Null
    Go 0 -60 0
    Answer 'foundry guide pvp' | Out-Null
    Ctl wait 20 | Out-Null
    Evidence-Shot 'pvp85-guide'
    Ctl close | Out-Null
} elseif ($part -eq 3) {
    $mods = @((Get-Content -LiteralPath (Join-Path $build 'native-mods.json') -Raw | ConvertFrom-Json).libraries | ForEach-Object { $_.mod })
    if ($mods -notcontains 'frontier') { throw "Part 3 needs Frontier; the build holds: $($mods -join ', ')" }
    # Rival's owner is never online: the long grace keeps it open to raids through the sprints.
    foreach ($rule in 'pvp_allow_kidnap true', 'pvp_allow_arson false', 'pvp_target_cooldown_hours 24', 'pvp_attacker_cooldown_hours 0', 'pvp_offline_grace_minutes 1440') {
        Note (Say "foundry config $rule")
    }
    Cmd 'forceload add 64 -32 128 32' | Out-Null
    # How many of one item a container holds. Stores stack higher than 64, so stacks don't say how much.
    function Stock-At([string] $pos, [string] $item) {
        $said = (Cmd "data get block $pos Items").chat -join ' '
        $sum = 0
        foreach ($stack in [regex]::Matches($said, '\{[^{}]*\}')) {
            if ($stack.Value -match "`"minecraft:$item`"" -and $stack.Value -match 'count: (\d+)') { $sum += [int] $Matches[1] }
        }
        $sum
    }
    function Fill-Store([string] $pos, [string] $item) { foreach ($slot in 0..9) { Cmd "item replace block $pos container.$slot with minecraft:$item 64" | Out-Null } }

    $victim = Join-Home
    foreach ($leg in 'left_leg', 'right_leg') { Say "foundry body set $victim $leg missing" | Out-Null }
    Cmd 'setblock 6 -60 0 minecraft:chest' | Out-Null
    Fill-Store '6 -60 0' 'cobblestone'
    Say 'foundry zone stockpile 6 -60 0 6 -60 0' | Out-Null
    Ctl wait 100 | Out-Null

    # The downed colonist close up, with the mod's own hit boxes drawn.
    $at = Entity-Pos '@e[tag=fs_home,limit=1]'
    Say 'foundry debug hitboxes on' | Out-Null
    Cmd 'gamemode spectator' | Out-Null
    Aim ($at[0] - 2.2) ($at[1] - 0.4) $at[2] @($at[0], $at[1], $at[2])
    Ctl wait 40 | Out-Null
    Clean-Shot 'pvp85-downed-side'
    Aim $at[0] ($at[1] + 1.2) ($at[2] + 0.05) @($at[0], $at[1], $at[2])
    Ctl wait 40 | Out-Null
    Clean-Shot 'pvp85-downed-top'
    Say 'foundry debug hitboxes off' | Out-Null
    Cmd 'gamemode creative' | Out-Null

    $mark = Mark-Chat
    Note (Say 'foundry debug pvpraid Rival 3')
    Check 'part3 the defender is warned that a party set out' (Heard $mark 'has sent a raid party against Home' 30)
    # The map marker, before any sprint.
    Go 30 -60 0 -90 0
    Ctl wait 200 | Out-Null
    Evidence-Shot 'pvp85-r-minimap'
    Cmd 'frontier map' | Out-Null
    Ctl wait 40 | Out-Null
    Evidence-Shot 'pvp85-r-map'
    Ctl close | Out-Null
    Watch-Home
    Sprint 600
    Check 'part3 the defender is told the party has arrived' (Heard $mark 'The raid party of Rival has arrived at Home' 90)
    Sprint 3000
    Check 'the downed colonist is carried off' (Heard $mark "$victim was captured by Rival" 90)
    $reply = Answer "foundry ransom pay $victim"
    Check "a colony's captive has no ransom until its captor asks one" ($reply -match 'No ransom has been demanded')

    # Rival's party walks home, and Rival is emptied of people again.
    Sprint 3000
    Try-Cmd 'kill @e[type=foundry_settlements:colonist,tag=!fs_home]'

    # Home's three attackers, each with a guard hut.
    Cmd 'gamemode creative' | Out-Null
    Go 0 -60 0
    foreach ($spot in '-12 10', '12 10', '-12 -10') {
        $x, $z = $spot -split ' '
        Finish-Hut 'guard_hut' $x -61 $z 0 -1 -60 0 | Out-Null
    }
    Ctl close | Out-Null
    $party = @(foreach ($i in 1..3) { $who = Join-Home -Guard; Say "foundry hire $who guard" | Out-Null; $who })
    # Rival's store is an ice box: it is stock without a zone, which only Rival's own people could mark.
    Cmd 'setblock 92 -60 4 foundry_settlements:ice_box' | Out-Null
    Fill-Store '92 -60 4' 'bricks'
    Ctl wait 300 | Out-Null
    # What Rival took from Home (384 cobblestone) waits in Rival's save for a store and lands in this box too, when
    # Rival's colony next runs: so the loot is counted by item, and nothing may be lost or made.
    $home1 = @((Stock-At '6 -60 0' 'cobblestone'), (Stock-At '6 -60 0' 'bricks'))
    Note "before the raid (cobblestone, bricks): Home $($home1 -join ', '), Rival's box $(Stock-At '92 -60 4' 'cobblestone'), $(Stock-At '92 -60 4' 'bricks')"
    foreach ($who in $party) { Note (Answer "foundry pvpraid pick $who") }
    $mark = Mark-Chat
    Note (Answer 'foundry pvpraid launch Rival')
    Check "Home's three attackers set out" (Heard $mark 'Your raid party set out for Rival' 10)
    Sprint 2500
    Sprint 2500
    Check 'the party comes home' (Heard $mark 'Your raid party is home' 90)
    Ctl wait 200 | Out-Null
    $home2 = @((Stock-At '6 -60 0' 'cobblestone'), (Stock-At '6 -60 0' 'bricks'))
    $rival2 = @((Stock-At '92 -60 4' 'cobblestone'), (Stock-At '92 -60 4' 'bricks'))
    Note "after the raid (cobblestone, bricks): Home $($home2 -join ', '), Rival $($rival2 -join ', ')"
    $gained = @(($home2[0] - $home1[0]), ($home2[1] - $home1[1]))
    Check "Home's party brings loot home" (($gained[0] + $gained[1]) -gt 0)
    Check "what Home gained is what Rival's store is short" ($gained[1] + $rival2[1] -eq 640 -and $gained[0] + $rival2[0] -eq 384)
    Check "what Rival's party took from Home arrived in Rival's store" ($rival2[0] + $gained[0] -eq 384)
    Go 3 -58 3 135 30
    Cmd "data get block 6 -60 0 Items" | Out-Null
    Evidence-Shot 'pvp85-loot-home'
    foreach ($who in $party) { Note (Answer "foundry pvpraid pick $who") }
    Refused 'the raided colony is protected by the target cooldown' 'foundry pvpraid launch Rival' 'protected by its recent raid cooldown'
} elseif ($part -eq 4) {
    $mods = @((Get-Content -LiteralPath (Join-Path $build 'native-mods.json') -Raw | ConvertFrom-Json).libraries | ForEach-Object { $_.mod })
    if ($mods -notcontains 'frontier') { throw "Part 4 needs Frontier; the build holds: $($mods -join ', ')" }
    # Rival's owner is never online: without the offline pause its people tick, and the long grace keeps it open to raids.
    foreach ($rule in 'pvp_allow_kidnap true', 'pvp_allow_arson false', 'offline_pause false', 'pvp_target_cooldown_hours 0', 'pvp_attacker_cooldown_hours 0', 'pvp_offline_grace_minutes 1440') {
        Note (Say "foundry config $rule")
    }
    Cmd 'forceload add 64 -32 128 32' | Out-Null
    # Home may only raid a colony that has opted in, and /foundry debug opts Rival in by sending its party: let it go
    # there and back before Home has anything to take.
    $mark = Mark-Chat
    Note (Say 'foundry debug pvpraid Rival 4')
    Watch-Home
    Sprint 3000
    Sprint 3000
    Cmd 'gamemode creative' | Out-Null
    Go 0 -60 0
    Ctl wait 200 | Out-Null
    Cmd 'tag @e[type=foundry_settlements:colonist,x=96,y=-60,z=0,distance=..40] add fs_spare' | Out-Null
    Cmd 'setblock 92 -60 4 foundry_settlements:ice_box' | Out-Null
    foreach ($slot in 0..9) { Cmd "item replace block 92 -60 4 container.$slot with minecraft:bricks 64" | Out-Null }

    Finish-Hut 'medievaloak.prison1' 16 -60 0 3 -1 -60 0 | Out-Null
    # Two huts have workplaces enough for three guards.
    foreach ($spot in '-12 10', '-12 -10') {
        $x, $z = $spot -split ' '
        Finish-Hut 'guard_hut' $x -61 $z 0 -1 -60 0 | Out-Null
    }
    Ctl close | Out-Null
    $party = @(foreach ($i in 1..3) { $who = Join-Home -Guard; Say "foundry hire $who guard" | Out-Null; $who })
    Note (Answer 'foundry pvpraid optin')
    Ctl wait 300 | Out-Null
    foreach ($who in $party) { Note (Answer "foundry pvpraid pick $who") }
    $mark = Mark-Chat
    Note (Answer 'foundry pvpraid launch Rival')
    Check "Home's party set out" (Heard $mark 'Your raid party set out for Rival' 10)

    # The attacker's side of the map marker, before any sprint.
    Go 30 -60 14 -90 0
    Ctl wait 200 | Out-Null
    Evidence-Shot 'pvp85-r-attacker-minimap'
    Cmd 'frontier map' | Out-Null
    Ctl wait 40 | Out-Null
    Evidence-Shot 'pvp85-r-attacker-map'
    Ctl close | Out-Null
    Go 0 -60 0

    # Down Rival's colonist while the party is on its way, so that nothing has time to get it up again.
    Sprint 400
    function Rival-Down { (Count-Entity '@e[tag=fs_rival,tag=foundry_laid_down]') -gt 0 }
    $down = $false
    # Which part a blow finds is chance, and one can kill: the next of Rival's people is tried then. The blows come
    # from something on the ground, so that most of them find the legs.
    $rivalName = ''
    foreach ($try in 1..5) {
        if (-not (Count-Entity '@e[tag=fs_spare]')) { break }
        Cmd 'tag @e[tag=fs_spare,limit=1] add fs_rival' | Out-Null
        Cmd 'tag @e[tag=fs_rival] remove fs_spare' | Out-Null
        $rivalName = [regex]::Match("$((Cmd 'data get entity @e[tag=fs_rival,limit=1] Pos').chat -join ' ')", '^(\w+)').Groups[1].Value
        $feet = Entity-Pos '@e[tag=fs_rival,limit=1]'
        Cmd "summon minecraft:armor_stand $($feet[0]) $($feet[1]) $($feet[2]) {Marker:1b,Invisible:1b,Tags:[`"fs_low`"]}" | Out-Null
        foreach ($blow in 1..25) {
            if (-not (Count-Entity '@e[tag=fs_rival]')) { break }
            Try-Cmd 'data merge entity @e[tag=fs_rival,limit=1] {Health:20f}'
            Try-Cmd 'damage @e[tag=fs_rival,limit=1] 6 minecraft:mob_attack by @e[tag=fs_low,limit=1]'
            Ctl wait 30 | Out-Null
            if (Rival-Down) { $down = $true; break }
        }
        Cmd 'kill @e[tag=fs_low]' | Out-Null
        if ($down) { break }
        Note "setup: $rivalName did not go down alive"
        Try-Cmd 'kill @e[tag=fs_rival]'
    }
    Note "Rival's colonist: $rivalName"
    # The others would only join the fight.
    Try-Cmd 'kill @e[tag=fs_spare]'
    Check "Rival's colonist is down when the party gets there" $down
    foreach ($leg in 1..6) {
        Sprint 1000
        if (Told-Since $mark 'Your raid party is home') { break }
    }
    Check 'the party comes home' (Heard $mark 'Your raid party is home' 60)
    Ctl wait 400 | Out-Null

    Check "Rival's colonist is locked in a cell of Home's" (Told-Since $mark "$rivalName was locked in a cell")
    $asked = Mark-Chat
    Note (Answer "foundry ransom demand $rivalName 5")
    Check 'Home asks a price for the captive' (Heard $asked "Demanded 5 silver for $rivalName" 10)
    foreach ($who in $party) {
        $said = Answer "foundry thoughts $who"
        Note "${who}: $said"
        if ($who -eq $party[-1]) { Check 'the raid that paid off is in the mood' ($said -match 'Our raid paid off') }
    }
    # A colonist of Home can have the captive's name: only Home's own carry fs_home.
    $at = Entity-Pos "@e[type=foundry_settlements:colonist,name=$rivalName,tag=!fs_home,limit=1]"
    Note "the captive stands at $at"
    Check 'the captive is in the prison hut' ($at -and [math]::Abs($at[0] - 16) -le 9 -and [math]::Abs($at[2]) -le 9)
    if ($at) {
        Cmd 'gamemode spectator' | Out-Null
        Aim ($at[0] - 1.3) ($at[1] - 0.2) ($at[2] - 1.3) @($at[0], ($at[1] + 0.8), $at[2])
        Ctl wait 40 | Out-Null
        Clean-Shot 'pvp85-captive-in-prison'
        Aim ($at[0] + 1.3) ($at[1] - 0.2) ($at[2] + 1.3) @($at[0], ($at[1] + 0.8), $at[2])
        Ctl wait 40 | Out-Null
        Clean-Shot 'pvp85-captive-in-prison-other-side'
        Cmd 'gamemode creative' | Out-Null
    }
} elseif ($part -eq 5) {
    foreach ($rule in 'pvp_allow_kidnap false', 'pvp_allow_arson false', 'raid_break_blocks true', 'pvp_target_cooldown_hours 0') { Note (Say "foundry config $rule") }
    # A store in a shell of cobblestone, floor and roof too: no door to break, and walls farther from the chest than a
    # party can sack it from. A copy of the shell, beside it, is what the walls are compared with.
    Cmd 'fill 1 -61 -7 15 -52 7 cobblestone hollow' | Out-Null
    Cmd 'setblock 8 -60 0 minecraft:chest' | Out-Null
    foreach ($slot in 0..9) { Cmd "item replace block 8 -60 0 container.$slot with minecraft:bricks 64" | Out-Null }
    Say 'foundry zone stockpile 8 -60 0 8 -60 0' | Out-Null
    Cmd 'clone 1 -61 -7 15 -52 7 1 -61 30' | Out-Null
    function Wall-Broken {
        foreach ($wall in '1 -60 -7 1 -53 7 1 -60 30', '15 -60 -7 15 -53 7 15 -60 30', '2 -60 -7 14 -53 -7 2 -60 30', '2 -60 7 14 -53 7 2 -60 44') {
            try { Cmd "execute if blocks $wall all" | Out-Null } catch { return $true }
        }
        $false
    }
    function Chest-Stacks { [regex]::Matches("$((Cmd 'data get block 8 -60 0 Items').chat -join ' ')", 'count: 64').Count }
    $resident = Join-Home
    Ctl wait 100 | Out-Null

    $before = Chest-Stacks
    Go 0 -60 -12 0 10
    Ctl wait 40 | Out-Null
    $mark = Mark-Chat
    Note (Say 'foundry debug pvpraid Rival 3')
    Check 'the defender is warned that a party set out' (Heard $mark 'has sent a raid party against Home' 30)
    Check 'the walls stand before the party is there' (-not (Wall-Broken))
    Watch-Home
    $broken = $false
    foreach ($leg in 1..16) {
        Sprint 400
        if (Wall-Broken) { $broken = $true; break }
    }
    Check 'the party breaks into the walled store' $broken
    Go -10 -50 -18 -55 25
    Ctl wait 60 | Out-Null
    Evidence-Shot 'pvp85-wall-broken'
    Watch-Home
    foreach ($leg in 1..8) {
        Sprint 3000
        $said = Answer "foundry thoughts $resident"
        if ($said -match 'Raiders broke us|We held off the raid') { break }
    }
    Note "${resident}: $said"
    Note "stacks in the walled store before and after: $before, $(Chest-Stacks)"
    Check "the raid's end is in the defender's mood" ($said -match 'Raiders broke us|We held off the raid')
}
