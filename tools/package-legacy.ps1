param([Parameter(Mandatory=$true)][string]$Source)
$ErrorActionPreference='Stop'
$manifest=Get-Content legacy-builds.json -Raw | ConvertFrom-Json
$wix=Join-Path (Get-Location) '.dependencies/wix3'
New-Item -ItemType Directory -Force $wix | Out-Null
$url='https://github.com/wixtoolset/wix3/releases/download/wix3141rtm/wix314-binaries.zip'
Invoke-WebRequest $url -OutFile .dependencies/wix314-binaries.zip
if ((Get-FileHash .dependencies/wix314-binaries.zip -Algorithm SHA256).Hash.ToLowerInvariant() -ne '6ac824e1642d6f7277d0ed7ea09411a508f6116ba6fae0aa5f2c7daa2ff43d31') { throw 'WiX checksum mismatch' }
Expand-Archive .dependencies/wix314-binaries.zip -DestinationPath $wix -Force
foreach ($release in $manifest.PSObject.Properties) {
 $tag=$release.Name
 if ($tag -notmatch '^v0\.[1-5]\.0$') { throw 'Unexpected legacy tag' }
 $version=$tag.Substring(1)
 $inputFolder=Join-Path $Source $tag
 foreach ($file in $release.Value.PSObject.Properties) {
  $path=Join-Path $inputFolder $file.Name
  if ((Get-FileHash -LiteralPath $path -Algorithm SHA256).Hash.ToLowerInvariant() -ne $file.Value) { throw "Original legacy file changed: $tag/$($file.Name)" }
 }
 $out=Join-Path (Get-Location) "builds/$tag"
 New-Item -ItemType Directory -Force $out | Out-Null
 $msi=Join-Path $out "EmberMods-Setup-$version-x64.msi"
 if (Test-Path (Join-Path $inputFolder "EmberMods-Setup-$version-x64.msi")) {
  Copy-Item (Join-Path $inputFolder "EmberMods-Setup-$version-x64.msi") $msi
 } else {
  # Package the original executable, without rebuilding or modifying it.
  $xml=Get-Content installer/EmberMods.wxs -Raw
  if (!(Test-Path (Join-Path $inputFolder 'WebView2Loader.dll'))) { $xml=$xml -replace '<File Id="WebViewLoader"[^>]*/>','' }
  if (!(Test-Path (Join-Path $inputFolder 'Poppins-LICENSE.txt'))) { $xml=$xml -replace '<File Id="FontLicense"[^>]*/>','' }
  # These original versions predate .emberpack support.
  $xml=$xml -replace '(?s)<RegistryValue Root="HKCU" Key="Software\\Classes[^>]*/>',''
  $template=Join-Path $out 'legacy.wxs'
  $xml | Set-Content $template -Encoding utf8
  & "$wix/candle.exe" -nologo -arch x64 "-dVersion=$version" "-dSource=$inputFolder" -out "$out/legacy.wixobj" $template
  if ($LASTEXITCODE) { throw "Legacy installer compilation failed: $tag" }
  & "$wix/light.exe" -nologo -ext WixUIExtension -spdb -out $msi "$out/legacy.wixobj"
  if ($LASTEXITCODE) { throw "Legacy installer link failed: $tag" }
 }
 $portable=Join-Path $out "EmberMods-$tag-Windows-x64.zip"
 $originalZip=Join-Path $inputFolder "EmberMods-$tag-Windows-x64.zip"
 if (Test-Path $originalZip) { Copy-Item $originalZip $portable } else {
  $files=Get-ChildItem $inputFolder -File | Where-Object Extension -NE '.msi'
  Compress-Archive -LiteralPath $files.FullName -DestinationPath $portable
 }
 $sums=Join-Path $out 'SHA256SUMS.txt'
 @($msi,$portable) | ForEach-Object { ((Get-FileHash $_ -Algorithm SHA256).Hash.ToLowerInvariant()+'  '+(Split-Path $_ -Leaf)) } | Set-Content $sums -Encoding ascii
 $notes=Join-Path $out 'notes.md'
 @"
Legacy Ember Mods $version, archived from the original project files.

The portable ZIP contains the original application. Versions 0.1.0–0.4.0 also have newly packaged per-user MSI installers so the developer version chooser can install them. The 0.5.0 MSI is the original installer. Application executables are unchanged.

These builds predate the current updater and .emberpack support. Returning to a current version may require running a newer installer manually. Profiles remain in the separate local data directory, but older apps may not understand newer settings. Developer mode labels these builds [LEGACY].

This archival release is not promoted to latest and does not trigger stable update notifications. Checksums are included.
"@ | Set-Content $notes -Encoding utf8
 gh release view $tag --json isDraft --jq .isDraft 2>$null | Out-Null
 if ($LASTEXITCODE -eq 0) { throw "Release $tag already exists; refusing to overwrite" }
 gh release create $tag --draft --title "Ember Mods $version [LEGACY]" --target $env:GITHUB_SHA --notes-file $notes
 if ($LASTEXITCODE) { throw "Cannot create $tag" }
 gh release upload $tag $msi $portable $sums
 if ($LASTEXITCODE) { throw "Cannot upload $tag" }
 # Inspect uploaded asset hashes before exposing the archive.
 $assets=gh release view $tag --json assets --jq '.assets[].name'
 if ($LASTEXITCODE -or $assets.Count -lt 3) { throw "Incomplete upload for $tag" }
 gh release edit $tag --draft=false --latest=false
 if ($LASTEXITCODE) { throw "Cannot publish $tag" }
}
