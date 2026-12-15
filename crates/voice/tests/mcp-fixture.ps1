# No files, credentials or network. Wait after responding so the caller must reap us.
$ErrorActionPreference = 'Stop'
while ($null -ne ($line = [Console]::ReadLine())) {
    $request = ConvertFrom-Json -InputObject $line
    switch ($request.method) {
        'initialize' { $result = @{protocolVersion='2025-11-25';capabilities=@{tools=@{}}} }
        'notifications/initialized' { continue }
        'tools/list' { $result = @{tools=@(@{name='get_info';inputSchema=@{type='object'}},@{name='post_message';inputSchema=@{type='object'}})} }
        'tools/call' { $result = @{pid=$PID;name=$request.params.name;arguments=$request.params.arguments} }
        default { exit 2 }
    }
    if ($request.method -ne 'notifications/initialized') {
        [Console]::WriteLine((ConvertTo-Json -InputObject @{jsonrpc='2.0';id=$request.id;result=$result} -Compress -Depth 8))
    }
}
