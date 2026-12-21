$ErrorActionPreference='Stop'
Push-Location $PSScriptRoot
try {
 $version=(Get-Content Cargo.toml|Select-String '^version\s*=\s*"([^"]+)"').Matches.Groups[1].Value
 if ($version -notmatch '^\d+\.\d+\.\d+$'){throw 'Invalid version'}
 $source="builds\v$version"
 $out="$source\EmberMods-Setup-$version-x64.msi"
 $wix=".dependencies\wix3"
 if (!(Test-Path "$wix\candle.exe")) {
  $wix=Split-Path (Get-Command candle.exe -ErrorAction Stop).Source
 }
 & "$wix\candle.exe" -nologo -arch x64 "-dVersion=$version" "-dSource=$source" -out .dependencies\EmberMods.wixobj installer\EmberMods.wxs
 if($LASTEXITCODE){throw 'Installer compilation failed'}
 & "$wix\light.exe" -nologo -ext WixUIExtension -spdb -out $out .dependencies\EmberMods.wixobj
 if($LASTEXITCODE){throw 'Installer link failed'}
 Get-Item -LiteralPath $out|Select-Object FullName,Length
} finally {Pop-Location}
