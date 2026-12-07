# Carry On cases (specs/integrations/carryon.md section 6), dot-sourced by foundry814.ps1 -Mode scenario; see README.md.

$evidence = Join-Path $PSScriptRoot '../evidence/carryon'
New-Item -ItemType Directory -Force $evidence | Out-Null
$carryKey = 'key.keyboard.left.shift'
$spot = @(0.5, 100.0, 8.5)
$checks = [ordered]@{}
$seenOnCot = @{}

function Evidence-Shot([string] $label) { Shot $label; Copy-Item "$log.$label.png" "$evidence/$label.png" -Force }
# A downed colonist's name tag ends in "(downed)", so each is held by the UUID it had while healthy.
$uuids = @{}
function Sel([string] $n) {
    if (-not $uuids[$n]) {
        Ctl command "data get entity @e[type=foundry_settlements:colonist,name=$n,limit=1] Pos" | Out-Null
        Ctl wait 10 | Out-Null
        $reply = Ctl messages 8   # only the styled chat names the UUID
        if ("$reply" -notmatch "`"text`":`"$n`"\},`"uuid`":`"([0-9a-f-]{36})`"") { throw "No UUID for ${n}: $reply" }
        $uuids[$n] = $Matches[1]
    }
    $uuids[$n]
}
function Chat-Of([string] $command) { try { ((Ctl command $command | ConvertFrom-Json).chat -join ' | ') } catch { "$_" } }
function Pos-Of([string] $n) {
    if ((Chat-Of "data get entity $(Sel $n) Pos") -match '\[(-?[\d.]+)d?, *(-?[\d.]+)d?, *(-?[\d.]+)d?\]') { , @([double]$Matches[1], [double]$Matches[2], [double]$Matches[3]) }
}
function Colonists-Near { @((Ctl entities 64 foundry_settlements:colonist | ConvertFrom-Json).entities) }
function Gap($a, $b) { [math]::Sqrt([math]::Pow($a[0] - $b[0], 2) + [math]::Pow($a[1] - $b[1], 2) + [math]::Pow($a[2] - $b[2], 2)) }
function Id-At($at) {
    $hit = Colonists-Near | Sort-Object { Gap $_.pos $at } | Select-Object -First 1
    if (-not $hit -or (Gap $hit.pos $at) -gt 1.5) { throw "No colonist entity at $($at -join ' ')" }
    $hit.id
}
function Carried { (Chat-Of 'carryon debug') -match 'Entity: foundry_settlements:colonist' }

function Click-Carry([int] $id) {
    try { Cmd 'clear @s' | Out-Null } catch {}
    Ctl key $carryKey down | Out-Null
    try {
        Ctl wait 4 | Out-Null
        Ctl look-at entity $id | Out-Null
        Note "interact-entity $id -> $(Ctl interact-entity $id)"
        Ctl wait 6 | Out-Null
    } finally { Ctl key $carryKey up | Out-Null }
    Ctl wait 10 | Out-Null
}

function Bring([string] $n) {
    # Anyone else standing at the spot would take the click.
    try { Cmd "tp @e[type=foundry_settlements:colonist,x=$($spot[0]),y=$($spot[1]),z=$($spot[2]),distance=..4] 12 100 8.5" | Out-Null } catch {}
    Cmd "tp $(Sel $n) $($spot[0]) $($spot[1]) $($spot[2])" | Out-Null
    Go $spot[0] $spot[1] ($spot[2] + 1.6) 180 45
}

function Pick-Up([string] $n) {
    # A downed body can shift between the aim and the click: a rescuing colonist may be carrying it off.
    for ($try = 1; $try -le 3; $try++) {
        Bring $n
        Ctl wait 10 | Out-Null
        try { Click-Carry (Id-At (Pos-Of $n)) } catch { if ($try -eq 3) { throw }; Note "retry the pickup of ${n}: $_" }
        if (Carried) { break }
    }
    $held = Carried
    Note "carrying $n after the click: $held"
    $held
}

function Free-At([int] $x, [int] $y, [int] $z) { ((Block $x $y $z).block -match ':(cave_)?air\b') -and ((Block $x ($y + 1) $z).block -match ':(cave_)?air\b') }

function Set-On($bed) {
    foreach ($o in @(@(1, 0), @(-1, 0), @(0, 1), @(0, -1), @(2, 0), @(-2, 0), @(0, 2), @(0, -2), @(1, 1), @(-1, -1), @(1, -1), @(-1, 1))) {
        $x = $bed[0] + $o[0]; $z = $bed[2] + $o[1]
        if (-not (Free-At $x $bed[1] $z)) { continue }
        Go ($x + 0.5) $bed[1] ($z + 0.5) 0 45
        try { Note "set down on $($bed -join ' ') from $x $($bed[1]) $z -> $(Ctl interact $bed[0] $bed[1] $bed[2] up)" } catch { Note "set down from $x ${z}: $_"; continue }
        Ctl wait 40 | Out-Null
        if (-not (Carried)) { return $true }
    }
    $false
}

# The lowest bed of a kind inside a hut's box (x0 x1 z0 z1), searched from the hut itself.
function Bed-In([string] $kind, [int[]] $box) {
    Ctl tp (($box[0] + $box[1]) / 2) 104 (($box[2] + $box[3]) / 2) | Out-Null
    Ctl wait-ready | Out-Null
    $found = @((Ctl find-block $kind 40 | ConvertFrom-Json).nearest | Where-Object { $_.pos[0] -ge $box[0] -and $_.pos[0] -le $box[1] -and $_.pos[2] -ge $box[2] -and $_.pos[2] -le $box[3] })
    if (-not $found) { throw "No $kind in box $($box -join ' ')" }
    $bed = ($found | Sort-Object { $_.pos[1] } | Select-Object -First 1).pos
    Note "$kind at $($bed -join ' ') ($($found.Count) blocks in the hut)"
    , @([int]$bed[0], [int]$bed[1], [int]$bed[2])
}

function Down-And-Set([string] $n, $bed, [string] $shot) {
    Say "foundry body down $n" | Out-Null
    if (-not (Pick-Up $n)) { throw "$n was not picked up: $(Ctl messages 6)" }
    if ($shot -eq 'a') {
        Evidence-Shot 'carried-first-person'
        Ctl key f5 tap | Out-Null; Ctl key f5 tap | Out-Null; Ctl look 180 10 | Out-Null; Ctl wait 10 | Out-Null
        Evidence-Shot 'carried-front-view'
        Ctl key f5 tap | Out-Null
    }
    if (-not (Set-On $bed)) { throw "$n was not set down on $($bed -join ' ')" }
    Ctl wait 40 | Out-Null
    $script:heard = Ctl messages 12
    Note "messages: $script:heard"
    Note "$n sleeping_pos: $(Chat-Of "data get entity $(Sel $n) sleeping_pos")"
    Ctl look-at block $bed[0] $bed[1] $bed[2] | Out-Null
    Ctl key f1 tap | Out-Null; Ctl wait 10 | Out-Null
    Evidence-Shot "set-down-$shot"
    Ctl key f1 tap | Out-Null
}

# Still asleep in that bed well after the set-down, so the camp's own sleep task kept them there.
function Lies-On([string] $n, $bed) {
    Ctl wait 200 | Out-Null
    $pos = Chat-Of "data get entity $(Sel $n) sleeping_pos"
    Note "$n later: sleeping_pos $pos"
    # Either half of the bed.
    $on = $pos -match '(-?\d+), *(-?\d+), *(-?\d+)\]' -and ([math]::Abs([int]$Matches[1] - $bed[0]) + [math]::Abs([int]$Matches[2] - $bed[1]) + [math]::Abs([int]$Matches[3] - $bed[2])) -le 1
    ($script:heard -match 'was carried to a bed') -and $on
}

# A body downed a while ago crawls off for a bed and slips from under the crosshair.
function Fresh-Down([string] $n) { Say "foundry body heal $n" | Out-Null; Say "foundry body down $n" | Out-Null }

function Case([string] $name, [scriptblock] $body) {
    try { $checks[$name] = [bool](@(& $body)[-1]) } catch { Note "$name ERROR: $_ ($($_.InvocationInfo.PositionMessage))"; $checks[$name] = $false }
    Note ("CARRYON $name " + $(if ($checks[$name]) { 'PASS' } else { 'FAIL' }))
}

Flat-Site
try { Cmd 'gamerule fire_spread_radius_around_player 0' | Out-Null } catch { Note "fire rule: $_" }
try { Cmd 'clear @s' | Out-Null } catch {}
Cmd 'effect give @s minecraft:instant_health 1 4 true' | Out-Null
Go 0.5 100 -3.5 0 5
Say 'foundry found Ashford' | Out-Null
Cmd 'setblock 8 100 40 minecraft:chest' | Out-Null
Say 'foundry zone stockpile 7 100 39 9 100 43' | Out-Null
foreach ($n in 1..4) { Say 'foundry recruit' | Out-Null }
foreach ($r in 'masonry', 'medicine', 'stamina') { Say "foundry learn $r" | Out-Null }
Finish-Hut 'medievaloak.doctor1' 0 100 30 0 -12 100 40 | Out-Null
Finish-Hut 'medievaloak.residence1' -22 100 -12 0 8 100 40 | Out-Null
Finish-Hut 'medievaloak.prison1' 20 100 -10 0 8 100 40 | Out-Null
Ctl wait 200 | Out-Null
foreach ($n in 'Ada', 'Bram', 'Cora', 'Dov') { Sel $n | Out-Null }

Case 'e_healthy_colonist_refused' {
    Cmd 'effect give @e[type=foundry_settlements:colonist] minecraft:slowness 20 255 true' | Out-Null
    $held = Pick-Up 'Dov'
    $m = Ctl messages 5
    Note "healthy Dov: $m"
    (-not $held) -and ($m -match 'Only someone who is down')
}

foreach ($guest in @(@('traveller', 'foundry visit'), @('trader', 'foundry caravan bulk'))) {
    Case "e_$($guest[0])_refused" {
        Go 0.5 100 -3.5 0 5
        $before = @(Colonists-Near | ForEach-Object { $_.id })
        Say $guest[1] | Out-Null
        $new = @()
        for ($t = 0; $t -lt 20 -and -not $new; $t++) { Ctl wait 100 | Out-Null; $new = @(Colonists-Near | Where-Object { $before -notcontains $_.id }) }
        if (-not $new) { throw "nobody arrived after $($guest[1])" }
        Note "guests: $(Chat-Of 'foundry guests')"
        Cmd 'effect give @e[type=foundry_settlements:colonist] minecraft:slowness 30 255 true' | Out-Null
        Ctl wait 10 | Out-Null
        $who = @(Colonists-Near | Where-Object { $_.id -eq $new[0].id })[0]
        Go $who.pos[0] $who.pos[1] ($who.pos[2] + 1.6) 180 35
        Click-Carry $who.id
        $m = Ctl messages 5
        $held = Carried
        if ($held) { Cmd 'carryon place' | Out-Null }
        (-not $held) -and ($m -match 'Travellers and traders will not be carried')
    }
}

# By day the game's villager AI gets a sleeper straight up again, so the beds are checked at night.
Cmd 'time set midnight' | Out-Null
Case 'a_hospital_bed_patient' {
    $bed = Bed-In 'minecraft:white_bed' @(-16, 4, 18, 39)
    Down-And-Set 'Ada' $bed 'a'
    Lies-On 'Ada' $bed
}

Cmd 'time set noon' | Out-Null
Case 'c_cot_arrests' {
    $script:cot = $cot = Bed-In 'foundry_settlements:prisoner_cot' @(15, 25, -17, -7)
    Down-And-Set 'Cora' $cot 'c'
    $seenOnCot.pos = Chat-Of "data get entity $(Sel 'Cora') sleeping_pos"
    $prisoners = Say 'foundry prisoners'
    ($prisoners -match 'Cora') -and ((Ctl messages 12) -match 'was arrested')
}

# The cot is no game bed: the prisoner is put on it and may shift about the small cell.
Case 'c_prisoner_stays_in_cell' {
    $at = Pos-Of 'Cora'
    Note "Cora at $($at -join ' '), cot $($script:cot -join ' ')"
    $at -and ((Gap $at @(($script:cot[0] + 0.5), $script:cot[1], ($script:cot[2] + 0.5))) -lt 3.5)
}

Case 'd_stranger_refused' {
    Say 'foundry body down Dov' | Out-Null
    Bring 'Dov'
    $lan = Ctl lan open 0
    Note "lan (no commands, so the guest is no operator): $lan"
    if (-not ($lan -match '"port"\s*:\s*(\d+)' -or $lan -match '(\d{4,5})')) { throw "No LAN port in: $lan" }
    $port = $Matches[1]
    $gctl = "$lab/$key.guest.control.json"
    $gdir = "$lab/$key-guest"
    New-Item -ItemType Directory -Force $gdir | Out-Null
    Copy-Item "$instance/options.txt" "$gdir/options.txt" -Force
    $proc = Start-Process -FilePath "$build/sunrise-client.exe" -WorkingDirectory $instance -ArgumentList @('--resources', $resources, '--game-dir', $instance, '--player-dir', $gdir, '--name', 'Guest', '--control', '--control-socket', $gctl, '--width', '854', '--height', '480', '--offscreen') -WindowStyle Hidden -PassThru -RedirectStandardOutput "$log.guest.stdout" -RedirectStandardError "$log.guest.stderr"
    function G { $r = & "$build/sunrise-ctl.exe" --socket $gctl --timeout 60 @args; if ($LASTEXITCODE) { throw "Guest command failed $args : $r" }; $r }
    try {
        for ($n = 0; $n -lt 90 -and -not (Test-Path $gctl); $n++) { if ($proc.HasExited) { throw "Guest exited $($proc.ExitCode)" }; Start-Sleep 1 }
        G hello | Out-Null
        G connect "localhost:$port" | Out-Null
        G wait-ready | Out-Null
        try { Cmd 'clear Guest' | Out-Null } catch {}
        try { Cmd "tp $(Sel 'Bram') -28 100 44" | Out-Null } catch { Note "move Bram: $_" }
        Fresh-Down 'Dov'
        Bring 'Dov'
        $at = Pos-Of 'Dov'
        Go ($at[0] + 4) $at[1] $at[2] 90 20
        Cmd "tp Guest $($at[0]) $($at[1]) $($at[2] + 1.6) 180 45" | Out-Null
        G wait 40 | Out-Null
        # The downed body can shift between the aim and the click, as for the host.
        for ($try = 1; $try -le 3; $try++) {
            Fresh-Down 'Dov'
            Bring 'Dov'
            $at = Pos-Of 'Dov'
            Go ($at[0] + 4) $at[1] $at[2] 90 20
            Cmd "tp Guest $($at[0]) $($at[1]) $($at[2] + 1.6) 180 45" | Out-Null
            G wait 20 | Out-Null
            $seen = @((G entities 32 foundry_settlements:colonist | ConvertFrom-Json).entities) | Sort-Object { Gap $_.pos (Pos-Of 'Dov') } | Select-Object -First 1
            G key $carryKey down | Out-Null
            try {
                G wait 4 | Out-Null
                G look-at entity $seen.id | Out-Null
                Note "guest interact-entity $($seen.id) -> $(G interact-entity $seen.id)"
                break
            } catch { if ($try -eq 3) { throw }; Note "retry the guest click: $_"; G key $carryKey up | Out-Null }
        }
        G wait 6 | Out-Null
        G key $carryKey up | Out-Null
        G wait 20 | Out-Null
        $m = G messages 6
        G screenshot "$log.guest-refused.png" | Out-Null
        Copy-Item "$log.guest-refused.png" "$evidence/guest-refused.png" -Force
        Note "guest messages: $m"
        $still = Pos-Of 'Dov'
        Note "Dov still in the world: $($still -join ' ')"
        ($m -match 'You may not carry the people of this colony') -and [bool]$still
    } finally {
        if (-not $proc.HasExited) { try { G quit | Out-Null } catch { Note "guest quit: $_" }; if (-not $proc.WaitForExit(30000)) { Stop-Process -Id $proc.Id -Force } }
        try { Ctl lan close | Out-Null } catch { Note "lan close: $_" }
    }
}

Case 'f_clear_leaves_no_ghost' {
    # No other colonist may be near enough to rescue Dov first.
    try { Cmd "tp $(Sel 'Bram') -28 100 44" | Out-Null } catch { Note "move Bram: $_" }
    Fresh-Down 'Dov'
    if (-not (Pick-Up 'Dov')) { throw "Dov was not picked up: $(Ctl messages 6)" }
    Say 'carryon clear' | Out-Null
    Ctl wait 100 | Out-Null
    $m = Ctl messages 8
    $roster = Say 'foundry roster'
    Note "after clear: $m"
    (-not (Carried)) -and ($roster -match '\(3/') -and ($roster -notmatch 'Dov \(') -and ($m -match 'was taken away') -and (-not (Pos-Of 'Dov'))
}

Case 'b_free_bed_sleeps_and_owns' {
    # The residence has one bed: Bram goes down first so as not to claim it, then its owner is thrown away.
    Fresh-Down 'Bram'
    Fresh-Down 'Ada'
    if (-not (Pick-Up 'Ada')) { throw "Ada was not picked up to free the bed" }
    Say 'carryon clear' | Out-Null
    Cmd 'time set midnight' | Out-Null
    Ctl wait 100 | Out-Null
    $bed = Bed-In 'minecraft:white_bed' @(-24, -11, -17, -3)
    Note "rooms before: $(Chat-Of 'foundry rooms')"
    Down-And-Set 'Bram' $bed 'b'
    $rooms = Say 'foundry rooms'
    (Lies-On 'Bram' $bed) -and ($rooms -match 'of [^:|]*Bram')
}


Ctl save | Out-Null
$ok = -not ($checks.Values -contains $false)
