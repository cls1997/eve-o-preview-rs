param([ValidateRange(10,7200)][int]$Seconds=30,[switch]$Live)
$ErrorActionPreference='Stop'
Set-Location "$PSScriptRoot\.."
New-Item -ItemType Directory -Force .bench | Out-Null
$exe=Resolve-Path '.bench/eve-o-preview-rs.exe'
if(Get-Process -Name eve-o-preview-rs -ErrorAction SilentlyContinue){throw '请先退出预览工具'}
$env:EVE_BENCH="$Seconds"
$env:EVE_SIM_PID=$null
$start=Get-Date
if(!$Live){
 $duration=$Seconds+25
 $mock=Start-Process powershell.exe -WindowStyle Hidden -PassThru -ArgumentList "-NoProfile -File `"$PSScriptRoot\capture-test-window.ps1`" -Seconds $duration" -RedirectStandardError .bench/simulator.err
 Start-Sleep 4
 if($mock.HasExited){Get-Content .bench/simulator.err;throw '模拟窗口未启动'}
 $env:EVE_SIM_PID="$($mock.Id)"
}
$proc=Start-Process $exe -PassThru -WindowStyle Hidden
$rows=while(!$proc.HasExited -and ((Get-Date)-$start).TotalSeconds -lt ($Seconds+40)){
 $proc.Refresh()
 [pscustomobject]@{elapsed=[math]::Round(((Get-Date)-$start).TotalSeconds,2);cpuSeconds=$proc.TotalProcessorTime.TotalSeconds;privateMiB=[math]::Round($proc.PrivateMemorySize64/1MB,1);handles=$proc.HandleCount}
 Start-Sleep 1
}
$rows | Export-Csv -NoTypeInformation .bench/process.csv
if(!$proc.HasExited){throw '超时，请确认构建启用了 simulator'}
if(!(Test-Path .bench/results.txt) -or (Get-Item .bench/results.txt).LastWriteTime -lt $start){throw '未收到结果'}
$result=Get-Content .bench/results.txt
$result
if(!$Live -and $result[0] -notmatch 'clients=4 views=12 shown=12 sessions=0 starts=0 error=$'){throw '模拟负载不符合预期'}
if($result[-1] -ne 'hidden sessions=0'){throw '捕获会话未释放'}

if($result[2] -notmatch '^snapshot result=Ok\([1-9]\d*\) sessions=0 starts=1 pending=0' -or
   $result[3] -notmatch '^refresh result=Ok\([1-9]\d*\) sessions=0 starts=2 pending=0' -or
   $result[4] -notmatch '^timeout result=Err.* sessions=0 starts=3 pending=0'){throw 'Snapshot lifecycle failed'}
