$ErrorActionPreference='Stop'
$version=(Get-Content Cargo.toml | Select-String '^version\s*=\s*"([^"]+)"').Matches.Groups[1].Value
$current=(Get-Item "builds/v$version/EmberMods-Setup-$version-x64.msi").FullName
$old='.dependencies/version-switch-old'
gh release download v1.0.4 --pattern EmberMods-Setup-1.0.4-x64.msi --dir $old
if ($LASTEXITCODE) { throw 'Downgrade fixture download failed' }
$oldMsi=(Get-Item "$old/EmberMods-Setup-1.0.4-x64.msi").FullName
if ((Get-FileHash $oldMsi -Algorithm SHA256).Hash.ToLowerInvariant() -ne '14eccbe0188c99dd030dd0da5649dfdfbcb20011b2183e4c025900f9d5ca4b2d') { throw 'Downgrade fixture checksum mismatch' }
function Switch-Version($name,$msi,$rollback,$expected) {
 Get-Process EmberMods -ErrorAction SilentlyContinue | Stop-Process
 $folder=Join-Path (Get-Location) ".dependencies/switch-$name"
 New-Item -ItemType Directory -Force $folder | Out-Null
 Copy-Item $msi (Join-Path $folder 'EmberMods.msi')
 Copy-Item $rollback (Join-Path $folder 'rollback.msi')
 (Get-Content src/version-switch.ps1 -Raw).Replace('__PID__','2147483647').Replace('__UPGRADE_CODE__','{8CE05628-2B37-4E2F-91D1-856F79704DB2}') | Set-Content (Join-Path $folder 'switch.ps1')
 & powershell.exe -NoProfile -NonInteractive -ExecutionPolicy Bypass -File (Join-Path $folder 'switch.ps1') -Headless
 if ($LASTEXITCODE) { throw "Version switch failed: $name" }
 $installed=(Get-ItemProperty 'HKCU:/Software/EmberMods/Setup').Version
 if ($installed -ne $expected) { throw "Expected $expected, found $installed" }
 for ($i=0;$i -lt 20;$i++) { if (Get-Process EmberMods -ErrorAction SilentlyContinue) { return };Start-Sleep -Seconds 1 }
 throw "Switched app did not launch: $name"
}
Switch-Version downgrade $oldMsi $current '1.0.4'
Switch-Version return $current $oldMsi $version
Get-Process EmberMods -ErrorAction SilentlyContinue | Stop-Process
Write-Output '::notice::Developer version switching passed: downgrade to 1.0.4 and return to current version'
