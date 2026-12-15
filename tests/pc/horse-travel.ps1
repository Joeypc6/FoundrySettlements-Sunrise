# Dot-source through the Windows proof driver in a disposable colony world.
$ok = $false
$phase = $env:FOUNDRY_HORSE_CASE
if ($phase -notin 'arrival','cancel','danger','blocked','rule-off','save','reload') { throw 'Unknown horse proof phase.' }
if ($env:FOUNDRY_HORSE_ORIGIN -notmatch '^(-?\d+) (-?\d+) (-?\d+)$') { throw 'Set the fixture origin to three integers.' }
[int]$startX, [int]$feetY, [int]$startZ = $Matches[1], $Matches[2], $Matches[3]
$riderName = $env:FOUNDRY_HORSE_RIDER
if ($riderName -notmatch '^[A-Za-z]+$') { throw 'Set a unique rider roster name.' }
$horseSelector = '@e[type=minecraft:horse,tag=foundry_proof_532]'
$horse = $horseSelector.Insert($horseSelector.Length - 1, ',limit=1')
$goal = @(($startX + 64.5), $feetY, ($startZ + 0.5))
$saveProof = $env:FOUNDRY_HORSE_STATE

function Invoke-HorseCommand([string]$command, [string[]]$allowedFailures = $null) {
    $reply = Ctl command $command | ConvertFrom-Json
    $chat = $reply.chat -join ' | '
    Note "/$command -> $chat"
    if ($reply.ok -eq $true -and $reply.success -eq $true) { return $chat }
    if ($reply.ok -eq $true -and $reply.success -eq $false -and $chat -and $allowedFailures -ccontains $chat) { return $null }
    throw "Command failed: $command ($chat)"
}

function Get-HorseUuid([string]$entity, [string]$path = 'UUID') {
    $allowed = if ($path -eq 'Passengers[0].UUID') {
        @('Found no elements matching Passengers','Found no elements matching Passengers[0]')
    } else { $null }
    $chat = Invoke-HorseCommand "data get entity $entity $path" $allowed
    if ($null -eq $chat) { return $null }
    if ($chat -notmatch ':\s*\[I;\s*(-?\d+),\s*(-?\d+),\s*(-?\d+),\s*(-?\d+)\]$') { throw "Unreadable UUID: $chat" }
    return "$($Matches[1]),$($Matches[2]),$($Matches[3]),$($Matches[4])"
}

function Get-HorsePosition([string]$entity) {
    $chat = Invoke-HorseCommand "data get entity $entity Pos"
    if ($chat -notmatch ':\s*\[([-+\d.eE]+)d,\s*([-+\d.eE]+)d,\s*([-+\d.eE]+)d\]$') { throw "Unreadable position: $chat" }
    foreach ($index in 1..3) {
        $coordinate = [double]::Parse($Matches[$index], [Globalization.CultureInfo]::InvariantCulture)
        if ([double]::IsNaN($coordinate) -or [double]::IsInfinity($coordinate)) { throw 'Non-finite position.' }
        $coordinate
    }
}

function Get-HorseRiderSelector([string]$name) {
    $selector = "@e[type=foundry_settlements:colonist,name=$name]"
    Assert-HorseUnique $selector
    $selector.Insert($selector.Length - 1, ',limit=1')
}

function Assert-HorseUnique([string]$selector) {
    if ((Invoke-HorseCommand "execute if entity $selector") -notmatch '^Test passed\. Count: 1$') {
        throw "Expected exactly one matching entity: $selector"
    }
}

function Assert-HorsePair {
    Assert-HorseUnique ($rider.Replace(',limit=1]', ']'))
    Assert-HorseUnique $horseSelector
    if ((Get-HorseUuid $rider) -ne $riderUuid -or (Get-HorseUuid $horse) -ne $horseUuid) { throw 'The proof entities changed UUID.' }
}

function Get-HorizontalDistance($a, $b) {
    [math]::Sqrt([math]::Pow($a[0] - $b[0], 2) + [math]::Pow($a[2] - $b[2], 2))
}

function Test-HorseRiderGrounded {
    $chat = Invoke-HorseCommand "data get entity $rider OnGround"
    if ($chat -notmatch ':\s*([01])b$') { throw "Unreadable OnGround: $chat" }
    $Matches[1] -eq '1'
}

function Assert-HorseVehicle([bool]$mounted) {
    # A vehicle fork sets 2 for any mount. The verified rider on foot has zero forks.
    Invoke-HorseCommand 'scoreboard players set fs532_vehicle fs532proof 1' | Out-Null
    $command = "execute as $rider on vehicle run scoreboard players set fs532_vehicle fs532proof 2"
    $reply = Ctl command $command | ConvertFrom-Json
    if ($reply.ok -ne $true -or -not $reply.PSObject.Properties['result'] -or
        ($mounted -and ($reply.success -ne $true -or $reply.result -ne 2)) -or
        (-not $mounted -and ($reply.success -ne $false -or $null -ne $reply.result -or @($reply.chat).Count -ne 0))) {
        throw "Unexpected vehicle probe for $($riderName): success=$($reply.success) result=$($reply.result) chat=$($reply.chat -join ' | ')."
    }
    $value = if ($mounted) { 2 } else { 1 }
    if ((Invoke-HorseCommand 'scoreboard players get fs532_vehicle fs532proof') -notmatch "^fs532_vehicle has $value (?:fs532proof|\[fs532proof\])$") {
        throw "Vehicle score did not confirm the expected state for $riderName."
    }
}

function Set-HorseTripGoal([string]$name, $destination) {
    $cell = @($destination | ForEach-Object { [int][math]::Floor($_) })
    $coordinates = $cell -join ' '
    if ((Invoke-HorseCommand "foundry move $name $coordinates") -cne "$name is heading to $coordinates.") {
        throw "The movement order for $name was not confirmed."
    }
}

function Get-HorseInterruptionPosition {
    Assert-HorsePair
    if ((Get-HorseUuid $horse 'Passengers[0].UUID') -ne $riderUuid) { throw 'The interruption requires the expected mounted pair.' }
    Get-HorsePosition $horse
}

function Get-ShortHorseOrder($horseAt) {
    $cell = @(([int][math]::Floor($horseAt[0] - 6)), $feetY, $startZ)
    $center = @(($cell[0] + 0.5), $cell[1], ($cell[2] + 0.5))
    $distance = Get-HorizontalDistance @(Get-HorsePosition $rider) $center
    if ($distance -le 2 -or $distance -gt 16) { throw "Changed order must be outside hold radius and within 16 blocks: $distance." }
    Note "532 $riderName changed order $($cell -join ' '), distance=$distance"
    $cell
}

function Wait-HorseTravel([double]$minimum) {
    $start = @(Get-HorsePosition $rider)
    $initialGap = Get-HorizontalDistance $start @(Get-HorsePosition $horse)
    if ($initialGap -le 2 -or $initialGap -gt 16) { throw "Invalid approach fixture gap: $initialGap" }
    Set-HorseTripGoal $riderName $goal
    $approached = $false
    $firstMounted = $null
    for ($sample = 0; $sample -lt 100; $sample++) {
        $passenger = Get-HorseUuid $horse 'Passengers[0].UUID'
        if (-not $passenger) {
            if ($null -ne $firstMounted) { throw 'Passenger left before the required mounted travel.' }
            if (-not $approached) {
                $riderAt = @(Get-HorsePosition $rider)
                $gap = Get-HorizontalDistance $riderAt @(Get-HorsePosition $horse)
                if ($gap -gt 2 -and $gap -lt $initialGap - 1 -and (Get-HorizontalDistance $start $riderAt) -ge 1) {
                    $approached = $true
                    Note "532 approach: rider=$riderUuid gap=$gap"
                }
            }
        } else {
            if ($passenger -ne $riderUuid) { throw "Unexpected passenger UUID $passenger." }
            if (-not $approached) { throw 'No unmounted approach was observed.' }
            $mountedAt = @(Get-HorsePosition $horse)
            if ($null -eq $firstMounted) {
                Assert-HorsePair
                $firstMounted = $mountedAt
                Note "532 mount: horse=$horseUuid passenger=$riderUuid at $($mountedAt -join ' ')"
                Assert-HorseVehicle $true
                Shot "$phase-$riderName-mounted"
            }
            # Net XZ movement must also close the distance to the assigned goal.
            if ((Get-HorizontalDistance $firstMounted $mountedAt) -ge $minimum -and
                (Get-HorizontalDistance $firstMounted $goal) - (Get-HorizontalDistance $mountedAt $goal) -ge $minimum) {
                if ((Get-HorseUuid $horse 'Passengers[0].UUID') -ne $riderUuid) { throw 'Passenger changed during travel sample.' }
                Note "532 mounted travel >=${minimum}: horse=$horseUuid passenger=$riderUuid at $($mountedAt -join ' ')"
                return $mountedAt
            }
        }
        Ctl wait 4 | Out-Null
    }
    throw "No verified approach, mount and $minimum blocks of mounted travel."
}

function Wait-HorseExit([double]$minimumGoalDistance = 0, [double]$maximumGoalDistance = [double]::PositiveInfinity,
    [double[]]$interruption = $null, [switch]$allowCompletedRecovery) {
    $leftHorse = $false
    $observedMounted = $false
    for ($sample = 0; $sample -lt 60; $sample++) {
        $passenger = Get-HorseUuid $horse 'Passengers[0].UUID'
        if ($passenger) {
            if ($leftHorse -or $passenger -ne $riderUuid) { throw "Unexpected passenger $passenger during exit." }
            $observedMounted = $true
        } else {
            # Sample both entities on the first passenger-less observation, before other commands.
            $riderAt = @(Get-HorsePosition $rider)
            $horseAt = @(Get-HorsePosition $horse)
            if (-not $leftHorse) {
                Note "532 $riderName passenger loss: rider=$riderUuid $($riderAt -join ' ') horse=$horseUuid $($horseAt -join ' ')"
                if ($allowCompletedRecovery -and $observedMounted -and (Get-HorizontalDistance $riderAt $horseAt) -gt 3) {
                    throw 'Observed reload dismount was more than three blocks from the horse.'
                }
                foreach ($at in @($riderAt, $horseAt)) {
                    if ((Get-HorizontalDistance $at $goal) -gt $maximumGoalDistance -or
                        ($interruption -and (Get-HorizontalDistance $at $interruption) -gt 8)) {
                        throw 'Passenger loss was outside the required area.'
                    }
                }
            }
            $leftHorse = $true
            if (-not (Test-HorseRiderGrounded)) {
                Ctl wait 4 | Out-Null
                continue
            }
            Assert-HorsePair
            Assert-HorseVehicle $false
            $distance = Get-HorizontalDistance $riderAt $goal
            # A rider already recovered on reload may have walked toward the saved short order.
            $requireHorseProximity = -not $allowCompletedRecovery -or $observedMounted
            if (($requireHorseProximity -and (Get-HorizontalDistance $riderAt $horseAt) -gt 3) -or
                [math]::Abs($riderAt[1] - $feetY) -gt 0.1 -or
                $distance -lt $minimumGoalDistance -or $distance -gt $maximumGoalDistance -or
                (Get-HorizontalDistance $horseAt $goal) -gt $maximumGoalDistance -or
                ($interruption -and ((Get-HorizontalDistance $riderAt $interruption) -gt 8 -or
                    (Get-HorizontalDistance $horseAt $interruption) -gt 8))) {
                throw "First grounded dismount was outside the required area: rider=$($riderAt -join ' ') horse=$($horseAt -join ' ') goalDistance=$distance."
            }
            Note "532 grounded exit: rider=$riderUuid $($riderAt -join ' ') horse=$horseUuid $($horseAt -join ' ')"
            Shot "$phase-$riderName-exit"
            return
        }
        Ctl wait 4 | Out-Null
    }
    throw "No grounded $phase dismount."
}

function Save-HorseWorld {
    $reply = Ctl save-all | ConvertFrom-Json
    if ($reply.ok -ne $true) { throw 'Integrated save-all failed.' }
    Note '532 integrated save-all returned ok.'
}

$rider = Get-HorseRiderSelector $riderName
$riderUuid = Get-HorseUuid $rider
if ($phase -eq 'reload') {
    $saved = Get-Content -LiteralPath $saveProof -Raw | ConvertFrom-Json
    $horseUuid = $saved.horse
    if ($riderUuid -ne $saved.rider) { throw 'Reload resolved a different colonist.' }
    Assert-HorseUnique $horseSelector
    Assert-HorsePair
    if ((Invoke-HorseCommand 'foundry config horse_riding') -notmatch '^horse_riding = true$') { throw 'Opt-in was lost on reload.' }
    Wait-HorseExit 8 -interruption $saved.position -allowCompletedRecovery
    Save-HorseWorld
} else {
    if ((Invoke-HorseCommand 'foundry config horse_riding') -notmatch '^horse_riding = false$') { throw 'Fresh fixture must start with riding off.' }
    Invoke-HorseCommand 'scoreboard objectives add fs532proof dummy' | Out-Null
    Invoke-HorseCommand "tp @s $startX $feetY $startZ" | Out-Null
    $minX = $startX - 8
    $maxX = $startX + 68
    $minZ = $startZ - 4
    $maxZ = $startZ + 4
    $floor = $feetY - 1
    Invoke-HorseCommand "fill $minX $floor $minZ $maxX $floor $maxZ minecraft:stone" 'No blocks were filled' | Out-Null
    Invoke-HorseCommand "fill $minX $feetY $minZ $maxX $($feetY + 3) $maxZ minecraft:air" 'No blocks were filled' | Out-Null
    Invoke-HorseCommand 'foundry config vehicle_riding false' | Out-Null
    if ($phase -ne 'rule-off') { Invoke-HorseCommand 'foundry config horse_riding true' | Out-Null }
    Invoke-HorseCommand "tp $rider $startX $feetY $startZ" | Out-Null
    $horseX = $startX + 8
    Invoke-HorseCommand "summon minecraft:horse $horseX $feetY $startZ {Tags:[foundry_proof_532]}" | Out-Null
    Assert-HorseUnique $horseSelector
    $horseUuid = Get-HorseUuid $horse
    Invoke-HorseCommand "tp @s $horseX $feetY $($startZ + 1)" | Out-Null
    Invoke-HorseCommand "item replace entity $horse saddle with minecraft:saddle" | Out-Null
    Invoke-HorseCommand 'foundry animal tame' | Out-Null
    if ((Invoke-HorseCommand "data get entity $horse Tags") -notmatch '"foundry\.tamed"') { throw 'The fixture horse was not tamed.' }
    if (Get-HorseUuid $horse 'Passengers[0].UUID') { throw 'Horse is occupied before the proof.' }

    if ($phase -eq 'rule-off') {
        Set-HorseTripGoal $riderName $goal
        $walked = $false
        for ($sample = 0; $sample -lt 120; $sample++) {
            if (Get-HorseUuid $horse 'Passengers[0].UUID') { throw 'Horse was mounted with the rule off.' }
            if ((Get-HorizontalDistance @(Get-HorsePosition $rider) $goal) -le 4 -and (Test-HorseRiderGrounded)) {
                Assert-HorsePair
                Assert-HorseVehicle $false
                $walked = $true
                break
            }
            Ctl wait 8 | Out-Null
        }
        if (-not $walked) { throw 'Rule-off rider did not reach the goal on foot.' }
    } else {
        $mountedAt = @(Wait-HorseTravel $(if ($phase -eq 'arrival') { 32 } else { 8 }))
        switch ($phase) {
            'arrival' { Wait-HorseExit 0 4 }
            'cancel' {
                $interruptedAt = @(Get-HorseInterruptionPosition)
                $cancelCell = @(Get-ShortHorseOrder $interruptedAt)
                Set-HorseTripGoal $riderName $cancelCell
                Wait-HorseExit 8 -interruption $interruptedAt
                # A different rider must be able to acquire the same horse immediately.
                $riderName = 'Brenna'
                $rider = Get-HorseRiderSelector $riderName
                $riderUuid = Get-HorseUuid $rider
                $nextX = [math]::Floor(@(Get-HorsePosition $horse)[0]) - 8
                Invoke-HorseCommand "tp $rider $nextX $feetY $startZ" | Out-Null
                Wait-HorseTravel 8 | Out-Null
                Wait-HorseExit 0 4
            }
            'danger' {
                $interruptedAt = @(Get-HorseInterruptionPosition)
                # Incapacitate the verified mount using Foundry's animal danger test command.
                Invoke-HorseCommand "execute at $horse run tp @s ~ ~ ~" | Out-Null
                Invoke-HorseCommand 'foundry animal down' | Out-Null
                if ((Invoke-HorseCommand "data get entity $horse Tags") -notmatch '"foundry\.downed"') { throw 'Danger injection did not affect the mount.' }
                Wait-HorseExit 8 -interruption $interruptedAt
            }
            'blocked' {
                $wallX = [math]::Floor($mountedAt[0]) + 7
                Invoke-HorseCommand "fill $wallX $feetY $minZ $($wallX + 2) $($feetY + 3) $maxZ minecraft:stone" | Out-Null
                Wait-HorseExit 8
                if (@(Get-HorsePosition $horse)[0] -ge $wallX) { throw 'Horse crossed the blocked route.' }
            }
            'save' {
                if (Test-Path -LiteralPath $saveProof) { throw 'Mounted witness already exists.' }
                Invoke-HorseCommand 'tick freeze' | Out-Null
                $position = @(Get-HorseInterruptionPosition)
                $remainingOrder = @(Get-ShortHorseOrder $position)
                Set-HorseTripGoal $riderName $remainingOrder
                $position = @(Get-HorseInterruptionPosition)
                Assert-HorseVehicle $true
                Save-HorseWorld
                @{ rider = $riderUuid; horse = $horseUuid; position = $position; remainingOrder = $remainingOrder } |
                    ConvertTo-Json | Set-Content -LiteralPath $saveProof -Encoding UTF8
            }
        }
    }
}
$ok = $true
Note "PASS #532 $phase"
