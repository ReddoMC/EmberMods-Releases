$ErrorActionPreference="Stop"
Push-Location $PSScriptRoot
try {
 $version=(Get-Content Cargo.toml|Select-String '^version\s*=\s*"([^"]+)"').Matches.Groups[1].Value
 if ($version -notmatch '^\d+\.\d+\.\d+$'){throw "Invalid version"}
 $destination="builds/v$version"
 if (!(Test-Path src/assets/secret.mp3) -or (Get-Item src/assets/secret.mp3).Length -lt 100000) { throw 'Restore the original soundtrack before packaging a release; empty audio is not allowed' }
 if (Test-Path .dependencies/cargo/bin/cargo.exe) {
  ./cargo.ps1 build --release --locked -j 4
 } else {
  cargo build --release --locked -j 4
 }
 if($LASTEXITCODE){throw "Compilation failed"}
 $loader=Get-ChildItem target/release -Filter WebView2Loader.dll -Recurse | Where-Object FullName -Match '[\\/]x64[\\/]' | Select-Object -First 1
 if (!$loader) { throw 'The x64 WebView2 loader was not produced by the build' }
 Copy-Item -LiteralPath $loader.FullName -Destination target/release/WebView2Loader.dll
 New-Item -ItemType Directory -Force $destination|Out-Null
 Copy-Item target/release/embermods-preview.exe "$destination/EmberMods.exe"
 Copy-Item target/release/WebView2Loader.dll,src/LICENSE-catalog.txt,src/assets/Poppins-LICENSE.txt,README.txt -Destination $destination
 Write-Host "Packaged $destination"
}finally{Pop-Location}

