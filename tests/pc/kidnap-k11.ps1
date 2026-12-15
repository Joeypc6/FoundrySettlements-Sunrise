# K11 capture and immediate UI evidence. Run in an English scratch world as an operator.
# Dot-source in the Foundry PC scenario driver. It supplies the capture settings check and control helpers.
$ok = $false
$center = @(0, 100, 0)
$residence = @(-22, 100, -12)
$previousRescue = $null
$raidStarted = $false
$chunksForced = $false
$victim = $null

function Recruit-K11Colonist {
    $reply = Say 'foundry recruit'
    if ($reply -notmatch '([^|]+?) joined the camp\.') { throw "Could not identify recruit: $reply" }
    $Matches[1].Trim()
}

function Show-K11Tab([string] $name, [string] $tab, [string] $label) {
    Say "foundry menu $name $tab" | Out-Null
    Ctl wait 20 | Out-Null
    Note "$label screen: $(Ctl screen | Out-String)"
    Shot $label
    Ctl close | Out-Null
}

try {
    Ctl wait-ready | Out-Null
    Initialize-K11CaptureEnvironment
    Set-K11CaptureVolume @(-30,100,-30) @(30,106,8) air
    Set-K11CaptureVolume @(-30,100,9) @(30,106,46) air
    Set-K11CaptureVolume @(-30,99,-30) @(30,99,46) grass_block

    Confirm-K11CaptureAnchor $center
    $founded = @(Confirm-K11FoundedAnchor (Say 'foundry found K11') $center)
    $bedXs = @(7..12)
    Assert-K11CaptureBedScan $founded $bedXs
    $observer = Recruit-K11Colonist
    foreach ($other in 1..4) { Recruit-K11Colonist | Out-Null }
    Cmd 'setblock 8 100 40 minecraft:chest' | Out-Null
    Cmd 'item replace block 8 100 40 container.0 with minecraft:emerald 64' | Out-Null
    Say 'foundry zone stockpile 7 100 39 9 100 43' | Out-Null
    Say 'foundry learn masonry' | Out-Null
    Finish-Hut 'medievaloak.residence1' $residence[0] $residence[1] $residence[2] 0 8 100 40 | Out-Null

    foreach ($x in $bedXs) { Set-K11CaptureBed $x }
    Ctl wait 100 | Out-Null
    $status = Say 'foundry raids status'
    if ($status -notmatch '(\d+) home beds' -or [int]$Matches[1] -lt 6) {
        throw "Expected at least six recognized home beds: $status"
    }

    foreach ($box in '-192 -176 -1 -1', '0 -176 176 -1', '-192 0 -1 176', '0 0 176 176') {
        Cmd "forceload add $box" | Out-Null
        $chunksForced = $true
    }
    foreach ($direction in 0..23) {
        $x = [int]($residence[0] + 144 * [math]::Cos($direction * [math]::PI / 12))
        $z = [int]($residence[2] + 144 * [math]::Sin($direction * [math]::PI / 12))
        Set-K11CaptureVolume @(($x-12),99,($z-12)) @(($x+12),99,($z+12)) stone
        Set-K11CaptureVolume @(($x-12),100,($z-12)) @(($x+12),103,($z+12)) air
    }
    $previousRescue = Get-K11FoundrySetting rescue_downed
    Set-K11FoundrySetting rescue_downed false
    Set-K11FoundrySetting captive_tend_percent 100
    Ctl wait 20 | Out-Null

    $start = Say 'foundry raid barbarian 10'
    if ($start -notmatch 'raid started with \d+ raiders') { throw "Raid setup failed: $start" }
    $raidStarted = $true
    foreach ($attempt in 1..20) {
        $state = Say 'foundry debug raid state'
        if ($state -match ', raiding,.*?started from (-?\d+) (-?\d+) (-?\d+)\.') { break }
        Ctl wait 100 | Out-Null
    }
    if ($state -notmatch ', raiding,.*?started from (-?\d+) (-?\d+) (-?\d+)\.') {
        throw "Raid never reached the raiding phase: $state"
    }

    # Spawn B beside the known raid exit instead of racing a path order from home.
    $x = [int]$Matches[1]
    $y = [int]$Matches[2]
    $z = [int]$Matches[3]
    $offset = if ($x -ge $center[0]) { 3 } else { -3 }
    $targetX = $x + $offset
    $dx = $targetX - $center[0]
    $dz = $z - $center[2]
    if ($dx * $dx + $dz * $dz -lt 30 * 30) { throw 'Raid exit is too close to the observer' }
    Set-K11CaptureVolume @(($targetX-1),($y-1),($z-1)) @(($targetX+1),($y-1),($z+1)) stone
    Set-K11CaptureVolume @(($targetX-1),$y,($z-1)) @(($targetX+1),($y+1),($z+1)) air
    Cmd "tp @s $($targetX - 1) $y $z" | Out-Null
    $nearby = (Ctl entities 8 | ConvertFrom-Json).entities
    if ($nearby | Where-Object { $_.type -eq 'foundry_settlements:colonist' }) {
        throw 'An existing colonist is near the planned pickup site'
    }
    $victim = Recruit-K11Colonist
    Say "foundry kin $observer $victim lover" | Out-Null
    if ((Say "foundry body down $victim") -notmatch 'is down \(bleeding, alive\)') { throw 'Target was not downed alive' }
    Shot 'kidnap-0-down'

    $namePattern = [regex]::Escape($victim)
    $captureObserved = $false
    foreach ($sample in 1..12) {
        Ctl wait 75 | Out-Null
        $known = Say 'foundry captives'
        if ($known -match "(?:^|\|\s*)${namePattern}:") {
            $captureObserved = $true
            break
        }
        Say 'foundry debug raid state' | Out-Null
    }
    if (-not $captureObserved) { throw "No real captive record for $victim within 900 ticks" }

    $knownRows = @($known -split '\s+\|\s+')
    if ($knownRows.Count -ne 1 -or $knownRows[0] -notmatch "^${namePattern}: Kidnapped by [\p{L}][\p{L} '-]* \(alive\)$") {
        throw "Pre-letter public status disclosed an unexpected detail: $known"
    }
    $chat = Ctl chat-log 100 | Out-String
    Note "Capture chat: $chat"
    if ($chat -notmatch "${namePattern} was carried off by raiders!") {
        throw "Captive record arrived without the carry-off notification for $victim"
    }
    Cmd 'tp @s 0 100 0' | Out-Null
    if ((Say 'foundry roster') -match "${namePattern}\s+\(lv ") { throw "$victim is still on the roster" }
    Say 'foundry captive truth' | Out-Null
    Say 'foundry raid end' | Out-Null
    $raidStarted = $false
    Show-K11Tab $observer social 'kidnap-1-social'
    Show-K11Tab $observer mood 'kidnap-2-mood'
    Note "Capture and UI evidence recorded for $observer and $victim. Review the carry-off log and screenshots. K11 evidence collected, pending screenshot review and steps 3-6 on this save."
    $ok = $true
} finally {
    $cleanup = {
        $cleanupErrors = @()
        if ($null -ne $previousRescue) {
            try { Set-K11FoundrySetting rescue_downed $previousRescue } catch { $cleanupErrors += $_ }
        }
        if ($raidStarted) {
            try { Say 'foundry raid end' | Out-Null } catch { $cleanupErrors += $_ }
        }
        if ($chunksForced) {
            try { Cmd 'forceload remove all' | Out-Null } catch { $cleanupErrors += $_ }
        }
        try { Ctl save | Out-Null } catch { $cleanupErrors += $_ }
        if ($cleanupErrors.Count) { throw "K11 world cleanup failed: $($cleanupErrors -join '; ')" }
    }
    if (Get-Command Invoke-K11Cleanup -ErrorAction SilentlyContinue) {
        Invoke-K11Cleanup $cleanup
    } else {
        & $cleanup
    }
}
