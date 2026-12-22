param([switch]$Headless)
$ErrorActionPreference='Stop'
$folder=$PSScriptRoot
$installer=Join-Path $folder 'EmberMods.msi'
$msiexec=Join-Path $env:SystemRoot 'System32/msiexec.exe'
$rollback=Join-Path $folder 'rollback.msi'
try {
 $app=Get-Process -Id __PID__ -ErrorAction SilentlyContinue
 if ($app -and !$app.WaitForExit(60000)) { throw 'Close Ember Mods before switching versions.' }
 $engine=New-Object -ComObject WindowsInstaller.Installer
 # A newer MSI blocks downgrades. Remove this product family first, keeping
 # profiles in their separate LOCALAPPDATA directory. Cache the old MSI for recovery.
 foreach ($product in @($engine.RelatedProducts('__UPGRADE_CODE__'))) {
  $cached=$engine.ProductInfo($product,'LocalPackage')
  if (!(Test-Path -LiteralPath $rollback) -and $cached -and (Test-Path -LiteralPath $cached)) {
   $rollback=Join-Path $folder 'rollback.msi'
   Copy-Item -LiteralPath $cached -Destination $rollback
  }
  $process=Start-Process $msiexec -ArgumentList @('/x',$product,'/passive','/norestart','/L*v',('"'+(Join-Path $folder 'uninstall.log')+'"')) -Wait -PassThru
  if ($process.ExitCode -notin @(0,1605,3010)) { throw "Could not remove the previous installation (code $($process.ExitCode))." }
 }
 $process=Start-Process $msiexec -ArgumentList @('/i',('"'+$installer+'"'),'/passive','/norestart','/L*v',('"'+(Join-Path $folder 'install.log')+'"')) -Wait -PassThru
 if ($process.ExitCode -notin @(0,3010)) { throw "Installation failed (code $($process.ExitCode))." }
 # Older installers do not launch the app themselves.
 $exe=Join-Path $env:LOCALAPPDATA 'EmberModsApp/EmberMods.exe'
 if ((Test-Path -LiteralPath $exe) -and !(Get-Process EmberMods -ErrorAction SilentlyContinue)) { Start-Process -FilePath $exe }
} catch {
 $failure=$_.Exception.Message
 if ($rollback -and (Test-Path -LiteralPath $rollback)) {
  Start-Process $msiexec -ArgumentList @('/i',('"'+$rollback+'"'),'/passive','/norestart') -Wait
 }
 $failure | Set-Content (Join-Path $folder 'switch-error.txt')
 if ($Headless) { Write-Error $failure; exit 1 }
 Add-Type -AssemblyName System.Windows.Forms
 [System.Windows.Forms.MessageBox]::Show("$failure`n`nInstaller, logs and settings backup: $folder",'Ember Mods version switch') | Out-Null
}
