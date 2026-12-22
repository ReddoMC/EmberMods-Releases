param([Parameter(Mandatory=$true)][string]$Executable,[string]$Version='1.1.0')
$ErrorActionPreference='Stop'
trap { Write-Output "::error::$($_.Exception.Message)"; exit 1 }
$testRoot=Join-Path (Get-Location) '.dependencies/developer-api-data'
New-Item -ItemType Directory -Force $testRoot | Out-Null
$oldLocal=$env:LOCALAPPDATA
$app=$null
$legacyApp=$null
try {
 $env:LOCALAPPDATA=$testRoot
 $stdout=Join-Path $testRoot 'stdout.txt'
 $app=Start-Process -FilePath $Executable -ArgumentList '--no-browser' -RedirectStandardOutput $stdout -RedirectStandardError (Join-Path $testRoot 'stderr.txt') -PassThru
 $env:LOCALAPPDATA=$oldLocal
 $origin=$null
 for ($i=0;$i -lt 50;$i++) {
  $text=Get-Content $stdout -Raw -ErrorAction SilentlyContinue
  if ($text -match 'http://127\.0\.0\.1:\d+') { $origin=$Matches[0];break }
  if ($app.HasExited) { throw 'Developer API app exited early' }
  Start-Sleep -Milliseconds 100
 }
 if (!$origin) { throw 'Developer API did not start' }
 function Api($body) { Invoke-RestMethod "$origin/api" -Method Post -ContentType 'application/json' -Headers @{Origin=$origin} -Body ($body | ConvertTo-Json -Compress) }
 $blocked=$false
 try { Api @{op='developerVersions'} | Out-Null } catch { $blocked=$_.Exception.Response.StatusCode -eq 400 }
 if (!$blocked) { throw 'Disabled developer API was accessible' }
 Api @{op='developerMode';enabled=$true} | Out-Null
 $releases=Api @{op='developerVersions';token=$env:GH_TOKEN}
 if (!($releases | Where-Object tag -EQ 'v1.0.4')) { throw 'Public stable release missing from native catalog' }
 $current=$releases | Where-Object tag -EQ "v$Version"
 if (!$current.draft -or !$current.installable) { throw 'Authenticated native catalog did not expose the installable draft' }
 $v060=$releases | Where-Object tag -EQ 'v0.6.0'
 if ($v060.legacy) { throw '0.6.0 was incorrectly marked legacy' }
 foreach ($minor in 1..5) {
  $legacy=$releases | Where-Object tag -EQ "v0.$minor.0"
  if (!$legacy.legacy -or !$legacy.installable) { throw "Legacy portable build missing: 0.$minor.0" }
 }
 Api @{op='switchDeveloperVersion';tag='v0.5.0';token=$env:GH_TOKEN;confirmed=$true} | Out-Null
 for ($i=0;$i -lt 50;$i++) {
  $legacyApp=Get-Process EmberMods -ErrorAction SilentlyContinue | Where-Object { $_.Path -like "$testRoot\EmberMods\Legacy\v0.5.0\app-*\EmberMods.exe" } | Select-Object -First 1
  if ($legacyApp) { break };Start-Sleep -Milliseconds 100
 }
 if (!$legacyApp -or $app.HasExited) { throw 'Legacy build did not open separately alongside the current app' }
 if (!(Test-Path (Join-Path $testRoot 'EmberMods/Legacy/v0.5.0/Data'))) { throw 'Legacy data was not isolated' }
 Stop-Process -Id $legacyApp.Id;$legacyApp=$null
 Api @{op='developerMode';enabled=$false} | Out-Null
 $saved=Get-Content (Join-Path $testRoot 'EmberMods/library.json') -Raw
 if ($saved.Contains($env:GH_TOKEN)) { throw 'GitHub token was saved to disk' }
 if (($saved | ConvertFrom-Json).preferences.developerMode) { throw 'Developer disable did not persist' }
 Write-Output '::notice::Native developer API passed: opt-in gate, authenticated draft catalog, stable catalog, 0.6.0 label, separate legacy launch and session-only credentials'
} finally {
 $env:LOCALAPPDATA=$oldLocal
 if ($legacyApp -and !$legacyApp.HasExited) { Stop-Process -Id $legacyApp.Id }
 if ($app -and !$app.HasExited) { Stop-Process -Id $app.Id }
}
