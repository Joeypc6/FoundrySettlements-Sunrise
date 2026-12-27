# The tutorial from an empty world to a defended colony (#667, ../recipes/tutorial-667.md), run by pc-driver.ps1.
# Flat world, English client, 1280x720 at GUI scale 2 (the clicks by place count on it). Every step is done the way its text says where the game socket can do it, and passes
# only when its own "Tutorial step done" line was not there before the action and is there after it.
# TUTORIAL_PART 1: chapters 1 to 5, save and reload, the commands. 2: chapters 6 to 9, and chapter 10 when the other
# mods are installed. 3: the tab in German, Arabic and Turkish. Look at the pictures.

$evidence = Join-Path $PSScriptRoot '../evidence/tutorial-667'
New-Item -ItemType Directory -Force $evidence | Out-Null
$ns = 'foundry_settlements'
$part = if ($env:TUTORIAL_PART) { $env:TUTORIAL_PART } else { '1' }
$lang = Get-Content (Join-Path $PSScriptRoot '../../assets/foundry_settlements/lang/en_us.json') -Raw -Encoding UTF8 | ConvertFrom-Json

function Try-Cmd([string] $c) { try { Cmd $c | Out-Null } catch { Note "setup: $_" } }
function Pic([string] $label) { Shot $label; Copy-Item "$log.$label.png" "$evidence/$part-$label.png" -Force }
function Screen-Name { "$((Ctl screen | ConvertFrom-Json).screen)" }
function Close-Screen { if ((Screen-Name) -ne 'playing') { Ctl close | Out-Null; Ctl wait 10 | Out-Null } }
function Window([string] $command) { Close-Screen; Say $command | Out-Null; Ctl wait 15 | Out-Null }
function Click-Gui([int] $x, [int] $y) { Ctl click-at $x $y | Out-Null; Ctl wait 15 | Out-Null }
function Press([string] $button) { Say "foundry debug press $button" | Out-Null; Ctl wait 15 | Out-Null }
function Click([string] $button) { Ctl mouse $button click | Out-Null; Ctl wait 15 | Out-Null }
function Aim-Top([int] $x, [int] $y, [int] $z) { Ctl look-at block $x $y $z up | Out-Null; Ctl wait 15 | Out-Null }
# Picks a Build window entry as a click on it would; the window is opened by its command.
function Pick([int] $page, [string] $entry) {
    Window "foundry menu build_$page"
    Say "foundry debug pick $entry" | Out-Null
    Ctl wait 10 | Out-Null
    Close-Screen
}
# Stands, aims at a top face and returns only with the crosshair on it: a click places where the crosshair points.
# The server's teleport in Go carries a view of its own. On a busy PC it can reach the client after the aim and turn
# the view back, so the aim waits for the teleport's message first.
function Stand-Aim([double] $x, [double] $py, [double] $z, [int] $pitch, [int] $bx, [int] $bz) {
    Go $x $py $z 0 $pitch
    $said = 'Teleported Tester to ' + [string]::Format([Globalization.CultureInfo]::InvariantCulture, '{0:F6}, {1:F6}, {2:F6}', $x, $py, $z)
    if (-not (Wait-Until { @(Chat-Lines | Select-Object -First 3) -contains $said })) { throw "The teleport to $x $z never arrived" }
    Aim-Top $bx 99 $bz
    $at = (Ctl looking-at | ConvertFrom-Json).block.pos -join ' '
    if ($at -ne "$bx 99 $bz") { throw "The crosshair is on $at, not $bx 99 $bz" }
}
# Picks and places one order by the left click, then puts the ghost away.
function Order-At([int] $page, [string] $entry, [int] $x, [int] $z, [int] $py = 100) {
    Pick $page $entry
    Stand-Aim ($x + 0.5) $py ($z - 2.5) 45 $x $z
    Click left
    Click right
}
# Orders may be finished by a builder before the aid gets there; "no open order" is then fine.
function Complete { try { Say 'foundry debug complete' | Out-Null } catch { Note "complete: $_" }; Ctl wait 10 | Out-Null }
# A stock item in the stockpile chest, one slot each.
$script:slot = 0
function Stock([string] $item, [int] $count) {
    Cmd "item replace block 6 100 0 container.$($script:slot) with $item $count" | Out-Null
    $script:slot++
}

# The client's chat, the newest message first.
function Chat-Lines { @((Ctl messages 100 | ConvertFrom-Json).chat) }
function Chat { (Chat-Lines) -join "`n" }
# The step the tutorial is showing, by what it last said; empty before it said anything.
function Shown-Title {
    foreach ($line in Chat-Lines) {
        if ($line -match '^Tutorial step done: .+?\. Next: (.+)$') { return $Matches[1] }
        if ($line -match '^Tutorial: (.+?)\. ') { return $Matches[1] }
    }
    ''
}
# A tutorial command's answer is told to the player, not to the command.
function Tut([string] $verb) {
    Say "foundry tutorial $verb" | Out-Null
    Ctl wait 10 | Out-Null
    $line = Chat-Lines | Where-Object { $_ -match '^Tutorial' } | Select-Object -First 1
    Note "tutorial ${verb}: $line"
    "$line"
}
function Title([string] $step) { $lang."tutorial.$ns.$step.title" }
# The last step of all is answered by "Tutorial finished." instead.
$script:last = ''
function Ticked-Line([string] $step) {
    if ($step -eq $script:last) { return (Chat) -match 'Tutorial finished\.' }
    (Chat) -match [regex]::Escape("Tutorial step done: $(Title $step).")
}
# The step's action, then its tick. A step that fails is skipped, so the later ones are still shown and checked.
# Only the shown step says it is done, so a step that is not the shown one fails too and nothing is skipped for it.
function Skip-Step([string] $step) { if ((Shown-Title) -in '', (Title $step)) { Tut 'skip' | Out-Null } }
function Step([string] $step, [scriptblock] $action, [int] $ticks = 60) {
    try {
        if (Ticked-Line $step) { Note "STEP $step FAIL: ticked before its action"; return }
        $shown = Shown-Title
        if ($shown -and $shown -ne (Title $step)) { Note "STEP $step FAIL: the tutorial shows '$shown' instead"; Pic "fail-$($step -replace '\.', '-')" }
        & $action
        if (Wait-Until { Ticked-Line $step } -ticks $ticks -every 10) { Note "STEP $step PASS" }
        else { Note "STEP $step FAIL: no tick"; Pic "fail-$($step -replace '\.', '-')"; Skip-Step $step }
    } catch {
        Note "STEP $step FAIL: $_"
        Note "screen then: $(Screen-Name)"
        Pic "fail-$($step -replace '\.', '-')"
        try { Close-Screen; Skip-Step $step } catch { Note "skip: $_" }
    }
}
# Not yet done: for the half of a step that is not enough.
function Still-Open([string] $step, [string] $why) { Ctl wait 45 | Out-Null; Check "$step stays open $why" (-not (Ticked-Line $step)) }

# Each hut's id on the Huts tab, and its name in the list of workplaces.
$huts = @{ builder = 'build', 'Builder'; cook = 'cook', 'Cook'; hospital = 'doctor', 'Doctor'; guard = 'guard', 'Guard' }
function Hut-Id([string] $kind) {
    $name = $huts[$kind][1]
    if ((Say 'foundry workplaces') -notmatch "#(\d+) $name hut") { throw "No $name hut" }
    [int] $Matches[1]
}
function Names { @((Cmd 'foundry roster').chat | ForEach-Object { if ($_ -match '^(\S+) \(lv ') { $Matches[1] } }) }
# Orders a hut where the Huts tab puts it, finishes it and hires into it from its Workers tab.
function Hut([string] $kind, [int] $x, [int] $z) {
    Order-At 6 "hut__$($huts[$kind][0])" $x $z
    Complete
}
function Hire([string] $kind) {
    Window "foundry menu hut_$(Hut-Id $kind)"
    Pic "hire-$kind"
    Press 'Hire'
    Close-Screen
}

function Found-Stock {
    Cmd 'setblock 6 100 0 minecraft:chest' | Out-Null
    Cmd 'setblock 6 100 2 minecraft:chest' | Out-Null
}
function Draw-Zone([string] $slug, [int] $x0, [int] $z0, [int] $x1, [int] $z1) {
    Pick 3 "zone__$slug"
    # Each corner from close by: the tool takes the block in reach under the crosshair.
    Stand-Aim ($x0 + 0.5) 100 ($z0 - 2.5) 40 $x0 $z0
    Click left
    Stand-Aim ($x1 + 0.5) 100 ($z1 - 2.5) 40 $x1 $z1
    Click left
    Click right
}

Flat-Site
# The Hospital and the Guard Tower reach eight blocks under the grass.
Try-Cmd 'fill -30 90 -30 30 93 46 minecraft:dirt'
Try-Cmd 'fill -30 94 -30 30 97 46 minecraft:dirt'
Go 0.5 100 -4.5 0 30

if ($part -eq '1') {
    Window 'foundry tutorial'
    Pic 'tutorial-new-player'
    Close-Screen

    Step 'first_steps.town_hall' {
        Cmd "give @s $ns`:town_hall 1" | Out-Null
        Go 0.5 100 -2.5 0 45
        Ctl wait 10 | Out-Null
        Ctl place 0 100 0 --item "$ns`:town_hall" | Out-Null
    } 100
    # A block still in the hand is placed by the right click that puts a ghost away.
    Try-Cmd 'clear @s'
    # Without a camp nothing after this can be checked.
    try { Note "after the hall: $(Say 'foundry roster')" } catch { Note "no camp after the hall: $_"; Try-Cmd 'foundry found Tutorial' }
    Step 'first_steps.colonists' {
        Go 0.5 100 -4.5 0 30
        Cmd "tp @e[type=$ns`:colonist,limit=1] 0.5 100 -2.5 180 0" | Out-Null
        Ctl wait 10 | Out-Null
        $id = (Ctl entities 8 "$ns`:colonist" | ConvertFrom-Json).entities[0].id
        Ctl interact-entity $id | Out-Null
        Ctl wait 20 | Out-Null
        Pic 'colonist-window'
        Close-Screen
    }
    Step 'first_steps.colony_window' { Ctl key y tap | Out-Null; Ctl wait 20 | Out-Null; Pic 'colony-window'; Close-Screen }
    Step 'first_steps.build_window' { Ctl key b tap | Out-Null; Ctl wait 20 | Out-Null; Pic 'build-window'; Close-Screen }

    Step 'food_beds_stock.stockpile' { Found-Stock; Draw-Zone 'stockpile' 5 -1 7 3 }
    Step 'food_beds_stock.food' { Stock 'minecraft:bread' 32 }
    Step 'food_beds_stock.beds' {
        foreach ($x in -9, -7, -5) { Order-At 2 "block__$ns`__single_bed" $x 4; Complete }
        Still-Open 'food_beds_stock.beds' 'with three beds'
        Order-At 2 "block__$ns`__single_bed" -3 4
        Complete
    } 200
    Step 'food_beds_stock.dining_hall' { Hut 'cook' -16 14 }
    Step 'food_beds_stock.farm' { Draw-Zone 'farm' 10 14 14 18 }

    Step 'jobs.hire' {
        Hut 'builder' 16 -12
        $found = (Ctl find-block "$ns`:hut_builder" 48 | ConvertFrom-Json)
        Note "builder hut block: $($found | ConvertTo-Json -Compress -Depth 4)"
        Hire 'builder'
    }
    Step 'jobs.priorities' {
        Window 'foundry menu work'
        Pic 'work-before'
        Click-Gui 261 180 # first colonist, Farmer: the Builder box is fixed if that one got hired
        Pic 'work-after'
        Close-Screen
    }
    Step 'jobs.idle' { Window 'foundry menu activity'; Pic 'activity'; Close-Screen }

    # The bed orders already are building orders: the tutorial ticks the first building step by itself.
    Check "a building order holds at once, then: $(Shown-Title)" ((Shown-Title) -eq (Title 'building.rotate'))
    Pick 4 "block__$ns`__timber_barricade"
    Stand-Aim -11.5 100 -14.5 45 -12 -12
    # R turns the ghost while it is being placed: after the click there is none.
    Step 'building.rotate' {
        Ctl key r tap | Out-Null
        Ctl wait 20 | Out-Null
        Pic 'ghost-turned'
    }
    Click left
    Click right
    Complete
    Step 'building.upgrade' {
        Window "foundry menu hut_$(Hut-Id 'builder')"
        Click-Gui 126 137 # the Build and repair side tab
        Pic 'hut-build-tab'
        Press 'HutUpgrade'
        Close-Screen
    }
    Complete
    # Something for the repair to put back.
    Try-Cmd "fill 8 100 -20 24 112 -4 minecraft:air replace $ns`:shingles"
    Step 'building.repair' {
        Window "foundry menu hut_$(Hut-Id 'builder')"
        Click-Gui 126 137 # the Build and repair side tab
        Press 'HutRepair'
        Close-Screen
    }
    Complete
    Step 'building.deconstruct' {
        Window 'foundry menu build_4'
        Press 'BuildDeconstruct'
        Close-Screen
        Go -11.5 100 -14.5 0 45
        Ctl look-at -11.5 100.5 -11.5 | Out-Null
        Ctl wait 15 | Out-Null
        Click left
        Click right
    }
    Complete

    Step 'research.desk' {
        Stock 'minecraft:paper' 64
        Still-Open 'research.desk' 'with paper and no lectern'
        Cmd 'give @s minecraft:lectern 1' | Out-Null
        Go 2.5 100 -4.5 0 40
        Ctl wait 10 | Out-Null
        # A colonist may be standing on a square, which refuses the block: take the next one.
        $placed = $false
        foreach ($x in 2, 3, 1, 4) {
            try { Ctl place $x 100 -2 --item minecraft:lectern | Out-Null; $placed = $true; break } catch { Note "lectern at $x -2: $_" }
        }
        if (-not $placed) { throw 'No square took the lectern' }
    } 300
    Try-Cmd 'clear @s'
    Step 'research.tree' {
        Window 'foundry menu research'
        Pic 'research'
        Click-Gui 105 99 # the Stamina topic
        Pic 'research-topic'
    }
    Step 'research.start' {
        Stock 'minecraft:carrot' 1
        Ctl wait 25 | Out-Null
        Window 'foundry menu research'
        Click-Gui 105 99 # the Stamina topic
        Click-Gui 517 313 # Start research, under the topic's note
        Pic 'research-started'
        Close-Screen
    }
    Step 'research.finish' {
        Stock 'minecraft:paper' 64
        for ($i = 0; $i -lt 12 -and -not (Ticked-Line 'research.finish'); $i++) {
            foreach ($n in Names) { Try-Cmd "foundry needs $n 100 100" }
            Cmd 'tick sprint 1200' | Out-Null
            Start-Sleep 5
        }
        Window 'foundry menu build_6'
        Pic 'huts-unlocked'
        Close-Screen
    }

    # Progress survives Save and Quit: the shown step and the ticks before it are as they were.
    $back = Tut 'back'
    Ctl pause | Out-Null
    Ctl click-button 'Save and Quit' | Out-Null
    Ctl wait-for screen title --timeout 60 | Out-Null
    Ctl open $world | Out-Null
    Ctl wait-ready 90 | Out-Null
    Ctl wait 60 | Out-Null
    Note "before reload, back: $back"
    Window 'foundry tutorial'
    Pic 'tutorial-after-reload'
    Close-Screen
    $next = Tut 'skip'
    Check "after a reload the step turned to is kept, then: $next" ($next -match [regex]::Escape((Title 'health_mood.wounds')))

    # The commands.
    $said = Tut 'skip'
    Check "skip moves on: $said" ($said -match [regex]::Escape((Title 'health_mood.doctor')))
    $said = Tut 'back'
    Check "back returns to the skipped step: $said" ($said -match [regex]::Escape((Title 'health_mood.wounds')))
    $said = Tut 'stop'
    Check "stop: $said" ($said -match 'Tutorial stopped')
    $said = Tut 'resume'
    Check "resume goes on at the first open step: $said" ($said -match [regex]::Escape((Title 'health_mood.doctor')))
    $said = Tut 'restart'
    Check "restart ticks what already holds at once: $said" ($said -match [regex]::Escape((Title 'first_steps.colonists')))
    Window 'foundry tutorial'
    Pic 'tutorial-restarted'
    Close-Screen
}

if ($part -eq '2') {
    # Chapters 1 to 5 by command, only to stand where part 1 ends.
    Say 'foundry found Tutorial' | Out-Null
    foreach ($i in 1..3) { Say 'foundry recruit' | Out-Null }
    Found-Stock
    Say 'foundry zone stockpile 5 99 -1 7 101 3' | Out-Null
    Stock 'minecraft:bread' 64
    Say 'foundry grant stamina' | Out-Null
    Window 'foundry tutorial'
    Close-Screen
    for ($i = 0; $i -lt 30; $i++) {
        $said = Tut 'skip'
        if ($said -match [regex]::Escape((Title 'health_mood.wounds'))) { break }
    }
    Check "at chapter 6: $said" ($said -match [regex]::Escape((Title 'health_mood.wounds')))
    # Chapter 10 is there only for installed mods; TUTORIAL_MODS names those passed as -ExtraSmods, comma separated.
    $mods = @('carryon', 'jade', 'travelerstitles', 'frontier' | Where-Object { "$env:TUTORIAL_MODS" -split ',' -contains $_ })
    $script:last = if ($mods.Count) { "other_mods.$($mods[-1])" } else { 'wider_world.animals' }
    $names = @(Names)

    Step 'health_mood.wounds' { Window "foundry menu $($names[0]) body"; Pic 'health'; Close-Screen }
    Step 'health_mood.doctor' { Hut 'hospital' -8 -16; Hire 'hospital' }
    # The Hospital has beds of its own, so the step for a hospital bed holds as soon as the Hospital stands.
    Check "the Hospital's own bed meets the sickbed step, shown: $(Shown-Title)" ((Shown-Title) -eq (Title 'health_mood.medicine'))
    Step 'health_mood.medicine' { Stock "$ns`:herbal_medicine" 4 }
    Step 'health_mood.mood' { Window "foundry menu $($names[0]) mood"; Pic 'mood'; Close-Screen }
    Step 'health_mood.fun' { Order-At 2 "block__$ns`__game_of_ur_board" -2 6; Complete } 500

    Step 'defence.guard' { Hut 'guard' 16 12; Hire 'guard' }
    Step 'defence.weapon' { Stock 'minecraft:iron_sword' 1 } 2400
    Step 'defence.armour' { Stock 'minecraft:leather_helmet' 1 } 2400
    Step 'defence.draft' {
        Go 0.5 100 -4.5 0 10
        Cmd "tp @e[type=$ns`:colonist,limit=1] 0.5 100 -1.5 180 0" | Out-Null
        Ctl wait 10 | Out-Null
        $id = (Ctl entities 8 "$ns`:colonist" | ConvertFrom-Json).entities[0].id
        Ctl look-at entity $id | Out-Null
        Ctl wait 5 | Out-Null
        Ctl key r tap | Out-Null
        Ctl wait 20 | Out-Null
        Pic 'drafted'
        Ctl look-at entity $id | Out-Null
        Ctl key r tap | Out-Null
    }
    Step 'defence.raid' {
        Window 'foundry tutorial'
        Pic 'done-button'
        Press 'Custom 0'
        Close-Screen
    }

    Step 'materials_power.ores' { Stock "$ns`:silver" 4 }
    # The raid step's Done was pressed in the window, which was then closed: the next tick must not bring it back.
    Ctl wait 45 | Out-Null
    $now = Screen-Name
    Check "the closed tutorial window stays closed, screen: $now" ($now -eq 'playing')
    if ($now -ne 'playing') { Pic 'window-back'; Close-Screen }
    Step 'materials_power.smelt' {
        Cmd 'give @s minecraft:furnace 1' | Out-Null
        Go 2.5 100 -4.5 0 40
        Ctl wait 10 | Out-Null
        Ctl place 2 100 -2 --item minecraft:furnace | Out-Null
        Stock 'minecraft:raw_copper' 16
        Stock 'minecraft:coal' 32
        for ($i = 0; $i -lt 10 -and -not (Ticked-Line 'materials_power.smelt'); $i++) { Cmd 'tick sprint 600' | Out-Null; Start-Sleep 3 }
    } 200
    Try-Cmd 'clear @s'
    # West of the beds: the Hospital's plot, with room for its upgrades, reaches far south.
    Step 'materials_power.generator' { Order-At 1 "block__$ns`__solar_panel_ulv" -14 0; Complete } 200
    Step 'materials_power.machine' {
        Cmd "give @s $ns`:electric_light 1" | Out-Null
        Cmd "give @s $ns`:copper_cable_1x 8" | Out-Null
        Go -10.5 100 -2.5 0 40
        Ctl wait 10 | Out-Null
        Ctl place -11 100 0 --item "$ns`:electric_light" | Out-Null
        Still-Open 'materials_power.machine' 'with a lamp and no cable'
        Ctl place -13 100 0 --item "$ns`:copper_cable_1x" | Out-Null
        Ctl place -12 100 0 --item "$ns`:copper_cable_1x" | Out-Null
    } 300
    # Says whether a missed tick was a dark lamp or a lit one the tutorial did not see.
    Note "power row: $((-14, -13, -12, -11 | ForEach-Object { (Block $_ 100 0).state }) -join ' | ')"
    Shot 'power-row'
    Try-Cmd 'clear @s'

    Step 'wider_world.trade' { Window 'foundry tutorial'; Press 'Custom 0'; Close-Screen }
    Step 'wider_world.factions' { Say 'foundry factions' | Out-Null }
    Step 'wider_world.events' {
        Window 'foundry menu activity'
        Click-Gui 405 78 # the Events tab
        Pic 'events'
        Close-Screen
    }
    Step 'wider_world.prisoners' { Window 'foundry tutorial'; Press 'Custom 0'; Close-Screen }
    Step 'wider_world.animals' { Window 'foundry menu herd'; Pic 'herd'; Close-Screen }

    # Chapter 10: one step for each installed mod, each with Done; no chapter with none of them.
    foreach ($mod in $mods) { Step "other_mods.$mod" { Window 'foundry tutorial'; Pic "mod-$mod"; Press 'Custom 0'; Close-Screen } }
    Check 'the tutorial says it is finished' ((Chat) -match 'Tutorial finished\.')
    Window 'foundry tutorial'
    Pic "finished$(if ($mods.Count) { '-mods' })"
    Close-Screen
    Note "colony: $((Say 'foundry roster'))"
    # A closed window stays closed when its tab is drawn again, closed by Esc or by the socket.
    foreach ($how in 'escape', 'close') {
        Window 'foundry tutorial'
        if ($how -eq 'escape') { Ctl key escape tap | Out-Null } else { Ctl close | Out-Null }
        Ctl wait 30 | Out-Null
        Tut 'restart' | Out-Null
        Ctl wait 40 | Out-Null
        $now = Screen-Name
        Check "closed by $how, then drawn again: stays closed, screen $now" ($now -eq 'playing')
        Close-Screen
    }
}

if ($part -eq '3') {
    Say 'foundry found Tutorial' | Out-Null
    Say 'foundry recruit' | Out-Null
    foreach ($code in 'de_de', 'ar_sa', 'tr_tr') {
        Ctl options-set lang $code | Out-Null
        Ctl wait 100 | Out-Null
        Say 'foundry tutorial restart' | Out-Null
        Window 'foundry tutorial'
        # Every step's page in turn: the window redraws while it is open.
        for ($i = 0; $i -lt 41; $i++) {
            Shot "$code-$i"
            Say 'foundry tutorial skip' | Out-Null
            Ctl wait 6 | Out-Null
        }
        Shot "$code-finished"
        Close-Screen
    }
}
