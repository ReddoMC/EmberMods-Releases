param([Parameter(Mandatory)][string]$Directory)
$ErrorActionPreference='Stop'
$layouts=New-Item (Join-Path $Directory layouts) -ItemType Directory
$packs=Get-Content (Join-Path $Directory packs.json) -Raw | ConvertFrom-Json -NoEnumerate
$packs | ForEach-Object -Parallel {
    $ErrorActionPreference='Stop'
    $id="$($_[0])-$($_[1])"
    if($id -notmatch '^[\w.]+-[\w.]+-\d+\.\d+\.\d+$'){throw 'Invalid package'}
    $file=Join-Path $using:layouts "$id.json"
    $client=[Net.Http.HttpClient]::new()
    $client.MaxResponseContentBufferSize=180MB
    try {
        $url="https://thunderstore.io/package/download/$($id.Replace('-','/'))/"
        $data=$client.GetByteArrayAsync($url).GetAwaiter().GetResult()
        $stream=[IO.MemoryStream]::new($data)
        $zip=[IO.Compression.ZipArchive]::new($stream)
        $ini=''
        $names=foreach($e in $zip.Entries){
            if(!$e.FullName.EndsWith('/')){$e.FullName}
            if($e.FullName -match 'doorstop_config.ini$' -and $e.Length -lt 32000){
                $r=[IO.StreamReader]::new($e.Open())
                try {$ini=$r.ReadToEnd()} finally {$r.Dispose()}
            }
        }
        @{files=@($names);ini=$ini} | ConvertTo-Json -Compress | Set-Content -Encoding utf8 $file
    } finally {
        if($zip){$zip.Dispose()}
        if($stream){$stream.Dispose()}
        $client.Dispose()
    }
} -ThrottleLimit 3
