# Launch one approved Windows proof in a private, pre-staged fixture.
param(
    [string] $Client, [string] $Ctl, [string] $Resources, [string] $Profile,
    [string] $Evidence, [string] $ClientSha256, [string] $CtlSha256,
    [string] $FixtureSha256,
    [ValidatePattern('^[\p{L}\d_-]+$')][string] $Colonist,
    [ValidateSet('short_bow', 'recurve_bow', 'greatbow')][string] $Bow
)
$ErrorActionPreference = 'Stop'

function Read-Uuid([string] $Text) {
    if ($Text -notmatch '\[I;\s*(-?\d+)\s*,\s*(-?\d+)\s*,\s*(-?\d+)\s*,\s*(-?\d+)\s*\]') {
        throw "Expected a 4-int UUID: $Text"
    }
    ($Matches[1..4] | ForEach-Object { ([int] $_).ToString('x8') }) -join ''
}

function Read-BowProofPosition([string] $Text) {
    $number = '([+-]?(?:\d+(?:\.\d*)?|\.\d+)(?:[eE][+-]?\d+)?)[dD]?'
    if ($Text -notmatch "\[\s*$number\s*,\s*$number\s*,\s*$number\s*\]\s*$") {
        throw "Expected a three-coordinate Pos: $Text"
    }
    foreach ($coordinate in $Matches[1..3]) {
        $value = 0.0
        if (![double]::TryParse($coordinate, [Globalization.NumberStyles]::Float,
                [Globalization.CultureInfo]::InvariantCulture, [ref] $value) -or
            [double]::IsNaN($value) -or [double]::IsInfinity($value)) {
            throw 'Non-finite entity position.'
        }
        $value
    }
}

function Get-BowProofItem([string] $Mode, [switch] $ExactPredicate) {
    $item = 'minecraft:bow[minecraft:item_model="foundry_settlements:{0}",minecraft:item_name={{translate:"item.foundry_settlements.{0}"}},minecraft:custom_data={{foundry_settlements:{{weapon_profile:"foundry_settlements:{0}"}}}}]' -f $Mode
    if ($ExactPredicate) { return $item.TrimEnd(']') + ',minecraft:count=1]' }
    $item
}

function Invoke-Proof($Control, [string] $Colonist, [string] $Bow, [string] $Evidence) {
    $warmup = @{ short_bow = 81; recurve_bow = 87; greatbow = 120 }[$Bow]
    $archer = '@e[type=foundry_settlements:colonist,tag=fs495_archer,distance=..16]'
    $target = '@e[type=minecraft:cow,tag=fs495_target,distance=..16]'
    $arrow = '@e[type=minecraft:arrow]'
    # Count all matches first. The /data parser separately requires a singleton selector.
    $archerData = $archer.Substring(0, $archer.Length - 1) + ',limit=1]'
    $targetData = $target.Substring(0, $target.Length - 1) + ',limit=1]'
    $arrowData = $arrow.Substring(0, $arrow.Length - 1) + ',limit=1]'
    $observationTimer = [Diagnostics.Stopwatch]::StartNew()
    function Command([string] $Text) {
        $reply = & $Control command $Text
        if ($reply.success -ne $true) { throw "World command failed: /$Text ($($reply.chat -join ' '))" }
        $reply
    }
    function Chat([string] $Text) { (Command $Text).chat -join "`n" }
    function Sole-Entity([string] $Selector, [string] $Type) {
        if ((Command "execute if entity $Selector").result -ne 1) { throw "Expected one tagged $Type." }
        $visible = @((& $Control entities 16 $Type).entities | Where-Object { $_.type -eq $Type })
        if ($visible.Count -ne 1) { throw "Expected one visible $Type, got $($visible.Count)." }
        $visible[0].id
    }
    function Aim([int] $Id, [string] $Type) {
        & $Control look-at-entity $Id | Out-Null
        $hit = & $Control looking-at
        if ($hit.kind -ne 'entity' -or $hit.entity.id -ne $Id -or $hit.entity.type -ne $Type -or $hit.entity.distance -gt 4) {
            throw "Crosshair did not pick entity $Id ($Type) within use reach."
        }
    }
    function Snapshot {
        if ($observationTimer.Elapsed.TotalSeconds -gt 90) { throw 'Server observation deadline reached.' }
        $result = & $Control simulation
        if ($null -eq $result.game_time -or $null -eq $result.PSObject.Properties['projectiles']) {
            throw 'Missing authoritative simulation snapshot.'
        }
        $result
    }
    function Arrows($Snapshot) {
        $Snapshot.projectiles | Where-Object { $_.kind -in 'Arrow', 'minecraft:arrow' }
    }

    function Observe-MainHand([string] $Phase) {
        try {
            $before = (Snapshot).game_time
            # Read the exact singleton already checked by UUID, independently of Foundry's sheet.
            $hand = & $Control command "data get entity $archerData equipment.mainhand"
            $after = (Snapshot).game_time
            Add-Content -LiteralPath "$Evidence/transcript.txt" -Value "MAINHAND $Phase ticks=$before..$after success=$($hand.success) $($hand.chat -join ' ')"
        } catch {
            Add-Content -LiteralPath "$Evidence/transcript.txt" -Value "MAINHAND $Phase unavailable: $($_.Exception.Message)"
        }
    }

    $trusted = $false
    try {
        $archerId = Sole-Entity $archer 'foundry_settlements:colonist'
        $targetId = Sole-Entity $target 'minecraft:cow'
        $archerUuid = Read-Uuid (Chat "data get entity $archerData UUID")
        $targetUuid = Read-Uuid (Chat "data get entity $targetData UUID")
        $archerActor = [guid]::ParseExact($archerUuid, 'N').ToString('D')
        $targetActor = [guid]::ParseExact($targetUuid, 'N').ToString('D')
        $archerStart = @(Read-BowProofPosition (Chat "data get entity $archerActor Pos"))
        $targetStart = @(Read-BowProofPosition (Chat "data get entity $targetActor Pos"))
        # Bound the later UUID lookup to the original arena, independent of the observer.
        $margin = @(8, 4, 8)
        $low = @(for ($axis = 0; $axis -lt 3; $axis++) { [Math]::Min($archerStart[$axis], $targetStart[$axis]) - $margin[$axis] })
        $high = @(for ($axis = 0; $axis -lt 3; $axis++) { [Math]::Max($archerStart[$axis], $targetStart[$axis]) + $margin[$axis] })
        $trusted = $true
        $offhand = Chat "data get entity $archerData equipment.offhand"
        if ($offhand -notmatch '\bcount\s*:\s*1\b' -or $offhand -notmatch '\bid\s*:\s*"minecraft:arrow"') {
            throw 'Expected exactly one plain arrow in the archer offhand.'
        }
        Aim $archerId 'foundry_settlements:colonist'
        Observe-MainHand 'before-draft'
        & $Control key r tap | Out-Null
        $draftDeadline = (Snapshot).game_time + 40
        do {
            $info = Chat "foundry info $Colonist"
            $drafted = $info -match '(?m)^Archer: draw target none, ticks inactive, live ammo minecraft:arrow$'
        } until ($drafted -or (Snapshot).game_time -ge $draftDeadline)
        if (!$drafted -or $info -notmatch "(?m)^Gear: .*MainHand ${Bow}(?:,|$)" -or $info -match '(?m)^Archer last release:') {
            Observe-MainHand 'failed-draft-gate'
            throw 'Expected a freshly drafted archer with the selected profile and no prior order or release.'
        }

        Command "execute at $target run tp @s ~ ~ ~3" | Out-Null
        Aim $targetId 'minecraft:cow'
        $before = Snapshot
        if (@(Arrows $before).Count -ne 0) { throw 'Stale arrow in the immediate pre-click snapshot.' }
        & $Control mouse right click | Out-Null
        $drawDeadline = $before.game_time + 40
        do {
            $draw = Chat "foundry info $Colonist"
            $drawing = $draw -match "(?m)^Archer: draw target ${targetUuid}, ticks \d+/${warmup}, live ammo minecraft:arrow$"
            $observed = Snapshot
        } until ($drawing -or $observed.game_time -ge $drawDeadline)
        if (!$drawing) { throw 'No verified server-side draw for the ordered target and warm-up.' }

        $releaseDeadline = $observed.game_time + $warmup + 25
        do {
            $after = Snapshot
            $arrows = @(Arrows $after)
        } until ($arrows.Count -gt 0 -or $after.game_time -ge $releaseDeadline)
        if ($after.game_time -le $before.game_time -or $arrows.Count -ne 1 -or
            $null -eq $arrows[0].id -or $arrows[0].player_owned -ne $false) {
            throw "Expected one fresh non-player arrow, observed $($arrows.Count)."
        }
        if ((Command "execute if entity $arrow").result -ne 1) { throw 'The owner selector must match exactly one server arrow.' }
        $owner = Read-Uuid (Chat "data get entity $arrowData Owner")
        if ($owner -ne $archerUuid) { throw 'The observed arrow belongs to a different shooter.' }
        do { $confirmed = Snapshot } until ($confirmed.game_time -gt $after.game_time)
        $same = @(Arrows $confirmed)
        if ($same.Count -ne 1 -or $same[0].id -ne $arrows[0].id -or $same[0].player_owned -ne $false) {
            throw 'The arrow changed across the owner query.'
        }
        $retainedBow = Get-BowProofItem $Bow -ExactPredicate
        $postStart = $confirmed.game_time
        $postTick = $postStart
        $postTimer = [Diagnostics.Stopwatch]::StartNew()
        $postVerified = $false
        do {
            if ((Read-Uuid (Chat "data get entity $archerActor UUID")) -ne $archerUuid) {
                throw 'Archer identity changed after release.'
            }
            $archerPos = @(Read-BowProofPosition (Chat "data get entity $archerActor Pos"))
            for ($axis = 0; $axis -lt 3; $axis++) {
                if ($archerPos[$axis] -lt $low[$axis] -or $archerPos[$axis] -gt $high[$axis]) {
                    throw "Archer left the bounded proof arena after release (Pos $($archerPos -join ', '))."
                }
            }
            $gear = & $Control command "data get entity $archerActor equipment"
            $equipment = $gear.chat -join "`n"
            if ($gear.success -eq $true) {
                if ($equipment -match '\boffhand"?\s*:') { throw 'Expected the archer offhand to be empty after release.' }
                $outcome = Chat "foundry info $Colonist"
                if ($outcome -match '(?m)^Archer last release: refused:') { throw 'The server reported a refused release.' }
                $bowRetained = $false
                if ($equipment -match '\bmainhand"?\s*:') {
                    $exact = & $Control command "execute if items entity $archerActor weapon.mainhand $retainedBow"
                    if ($exact.success -ne $true -or $exact.result -ne 1) {
                        throw 'Post-release main hand does not contain the exact expected bow.'
                    }
                    $bowRetained = $true
                }
                $postVerified = $bowRetained -and $outcome -match "(?m)^Gear: .*MainHand ${Bow}(?:,|$)" -and
                    $outcome -match '(?m)^Archer last release: fired$' -and
                    $outcome -match '(?m)^Archer: .*live ammo none$'
            } elseif ($equipment -notmatch '^Found no elements matching equipment$') {
                throw "Post-release equipment read failed: $equipment"
            }

            $nextTick = (Snapshot).game_time
            if ($nextTick -lt $postTick) { throw 'Server tick moved backward after release.' }
            $postTick = $nextTick
            if ($postTick -gt ($postStart + 120) -or $postTimer.Elapsed.TotalSeconds -ge 20) {
                $postVerified = $false
                break
            }
        } until ($postVerified -or $postTick -ge ($postStart + 120))
        if (!$postVerified) { throw "Post-release gear and fired outcome were not verified (ticks $postStart..$postTick)." }
        Add-Content -LiteralPath "$Evidence/transcript.txt" -Value "POST-RELEASE ticks=$postStart..$postTick actor=${archerUuid}: bow retained, offhand empty, fired"
        & $Control screenshot (Join-Path $Evidence "$Bow.png") | Out-Null
        "$Bow arrow=$($same[0].id) owner=$owner target=$targetUuid ticks=$($before.game_time)..$($confirmed.game_time) offhand=1->0"
    } catch {
        Add-Content -LiteralPath "$Evidence/transcript.txt" -Value "FAIL $($_.Exception.Message)"
        if ($trusted) {
            try { Chat "foundry info $Colonist" | Out-Null } catch { Write-Warning "Final sheet: $_" }
            try { & $Control screenshot (Join-Path $Evidence 'failure.png') | Out-Null } catch { Write-Warning "Failure screenshot: $_" }
        }
        throw
    }
}

function Complete-Proof($Control, $WaitForExit, [string] $Evidence, [string] $Result) {
    $reply = & $Control quit
    if ($reply.ok -ne $true) { throw 'Control did not acknowledge quit.' }
    if (!(& $WaitForExit)) { throw 'Owned game did not exit cleanly after quit.' }
    Add-Content -LiteralPath "$Evidence/transcript.txt" -Value "PASS $Result"
}

if ($MyInvocation.InvocationName -eq '.') { return }

foreach ($value in @($Client, $Ctl, $Resources, $Profile, $Evidence, $ClientSha256, $CtlSha256, $FixtureSha256, $Colonist, $Bow)) {
    if (!$value) { throw 'Supply all proof parameters. See docs/issue-495-proof.md.' }
}
$Profile = (Resolve-Path -LiteralPath $Profile).Path
$Client = (Resolve-Path -LiteralPath $Client).Path
$Ctl = (Resolve-Path -LiteralPath $Ctl).Path
$Resources = (Resolve-Path -LiteralPath $Resources).Path
$Evidence = [IO.Path]::GetFullPath($Evidence)
if ((Split-Path $Client) -ne (Split-Path $Ctl)) { throw 'Use an approved colocated client and ctl pair.' }
foreach ($file in @{ $Client = $ClientSha256; $Ctl = $CtlSha256; "$Profile/saves/Proof495/level.dat" = $FixtureSha256 }.GetEnumerator()) {
    if ((Get-FileHash -LiteralPath $file.Key).Hash -ne $file.Value) { throw "Identity hash mismatch: $($file.Key)" }
}
$options = Get-Content -LiteralPath "$Profile/options.txt"
foreach ($category in 'master','music','record','weather','block','hostile','neutral','player','ambient','voice','ui') {
    $setting = @($options | Where-Object { $_ -like "soundCategory_${category}:*" })
    if ($setting.Count -ne 1 -or $setting[0] -ne "soundCategory_${category}:0.0") { throw "Unmuted or ambiguous profile: $category" }
}
if (Test-Path -LiteralPath $Evidence) { throw 'Choose a fresh private evidence directory.' }
New-Item -ItemType Directory -Path $Evidence | Out-Null
$socket = Join-Path $Evidence 'control.json'
$log = Join-Path $Evidence 'transcript.txt'
$timer = [Diagnostics.Stopwatch]::StartNew()
$endpointHash = $null
$game = $null
$clean = $false
$control = {
    if ($timer.Elapsed.TotalSeconds -gt 565) { throw 'Proof deadline reached.' }
    if ($game.HasExited -or (Get-FileHash -LiteralPath $socket).Hash -ne $endpointHash) {
        throw 'Owned control endpoint changed or process exited.'
    }
    Add-Content -LiteralPath $log -Value "> $($args -join ' ')"
    $timeout = if ($args[0] -eq 'wait-ready') { 60 } else { 8 }
    $response = & $Ctl --socket $socket --timeout $timeout @args
    $code = $LASTEXITCODE
    Add-Content -LiteralPath $log -Value $response
    if ($code -ne 0) { throw "Control call failed ($code): $args" }
    $response | Out-String | ConvertFrom-Json
}
try {
    $game = Start-Process -FilePath $Client -WorkingDirectory $Profile -ArgumentList @(
        '--resources', ('"{0}"' -f $Resources), '--game-dir', ('"{0}"' -f $Profile),
        '--home', ('"{0}"' -f $Evidence), '--world', 'Proof495', '--offscreen',
        '--control', '--control-socket', ('"{0}"' -f $socket)
    ) -PassThru -WindowStyle Hidden -RedirectStandardOutput "$Evidence/game.stdout" -RedirectStandardError "$Evidence/game.stderr"
    # The owner must be the process we started, even if a foreign endpoint file appears.
    $socketReady = [Diagnostics.Stopwatch]::StartNew()
    do {
        if ($game.HasExited -or $socketReady.Elapsed.TotalSeconds -gt 45) { throw 'Owned control listener did not start.' }
        if (Test-Path -LiteralPath $socket) { break }
        $game.WaitForExit(100) | Out-Null
    } while ($true)
    $candidateHash = (Get-FileHash -LiteralPath $socket).Hash
    $endpoint = Get-Content -LiteralPath $socket -Raw | ConvertFrom-Json
    if ($endpoint.transport -ne 'tcp' -or $endpoint.port -isnot [int] -or
        $endpoint.port -lt 1 -or $endpoint.port -gt 65535) { throw 'Invalid private TCP endpoint.' }
    $listeners = @(Get-NetTCPConnection -State Listen -LocalPort $endpoint.port -ErrorAction SilentlyContinue |
        Where-Object { $_.LocalAddress -eq '127.0.0.1' -and $_.OwningProcess -eq $game.Id })
    if ($listeners.Count -ne 1 -or (Get-FileHash -LiteralPath $socket).Hash -ne $candidateHash) {
        throw 'Control listener is not owned by the launched process.'
    }
    $endpointHash = $candidateHash
    Add-Content -LiteralPath $log -Value "Fixture=$Profile sha256=$FixtureSha256 client=$ClientSha256 ctl=$CtlSha256 pid=$($game.Id)"
    & $control wait-ready 55 | Out-Null
    $result = Invoke-Proof $control $Colonist $Bow $Evidence
    Complete-Proof $control { $game.WaitForExit(12000) -and $game.ExitCode -eq 0 } $Evidence $result
    $clean = $true
} catch {
    Add-Content -LiteralPath $log -Value "SUPERVISOR FAIL $($_.Exception.Message)"
    if ($endpointHash -and $game -and !$game.HasExited -and $timer.Elapsed.TotalSeconds -lt 550) {
        try {
            $reply = & $control quit
            if ($reply.ok -ne $true -or !$game.WaitForExit(12000) -or $game.ExitCode -ne 0) {
                throw 'Shutdown did not complete cleanly.'
            }
        } catch { Add-Content -LiteralPath $log -Value "CLEANUP FAIL $($_.Exception.Message)" }
    }
    throw
} finally {
    if ($game -and !$game.HasExited -and !$clean) {
        # Only this Process object can be ended on a failed ownership or cleanup check.
        $game.Kill()
        if (!$game.WaitForExit(10000)) { throw 'Owned game did not terminate.' }
    }
}
