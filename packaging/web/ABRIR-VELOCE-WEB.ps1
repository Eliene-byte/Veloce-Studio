# Veloce Studio (Web): abre o aplicativo no navegador, sem Python.
# Servidor local somente em 127.0.0.1, com os mesmos cabecalhos do `cargo xtask web`.
$ErrorActionPreference = 'Stop'
$root = [IO.Path]::GetFullPath((Split-Path -Parent $MyInvocation.MyCommand.Path))

$mime = @{
    'html' = 'text/html; charset=utf-8'; 'js' = 'text/javascript'; 'wasm' = 'application/wasm'
    'svg' = 'image/svg+xml'; 'png' = 'image/png'; 'json' = 'application/json'
    'mp4' = 'video/mp4'; 'webm' = 'video/webm'; 'css' = 'text/css'; 'ico' = 'image/x-icon'
}

$listener = $null
$port = 0
foreach ($candidate in 8080..8090) {
    $l = New-Object System.Net.HttpListener
    $l.Prefixes.Add("http://127.0.0.1:$candidate/")
    try { $l.Start(); $listener = $l; $port = $candidate; break }
    catch { $l.Close() }
}
if ($null -eq $listener) {
    Write-Host 'Nenhuma porta entre 8080 e 8090 esta livre. Feche outros programas e tente de novo.' -ForegroundColor Red
    exit 1
}

$url = "http://127.0.0.1:$port/"
Write-Host "Veloce Studio (Web) em $url"
Write-Host 'Para encerrar, feche esta janela.'
Start-Process $url

try {
    while ($listener.IsListening) {
        $ctx = $listener.GetContext()
        $req = $ctx.Request
        $res = $ctx.Response
        try {
            $rel = [Uri]::UnescapeDataString($req.Url.AbsolutePath).TrimStart('/')
            if ([string]::IsNullOrEmpty($rel)) { $rel = 'index.html' }
            $full = [IO.Path]::GetFullPath((Join-Path $root $rel))
            $inside = $full.StartsWith($root, [StringComparison]::OrdinalIgnoreCase)
            if ($inside -and (Test-Path -LiteralPath $full -PathType Leaf)) {
                $bytes = [IO.File]::ReadAllBytes($full)
                $ext = [IO.Path]::GetExtension($full).TrimStart('.').ToLowerInvariant()
                $res.StatusCode = 200
                $res.ContentType = if ($mime.ContainsKey($ext)) { $mime[$ext] } else { 'application/octet-stream' }
            }
            else {
                $bytes = [Text.Encoding]::UTF8.GetBytes('nao encontrado')
                $res.StatusCode = 404
                $res.ContentType = 'text/plain; charset=utf-8'
            }
            $res.Headers.Add('Cross-Origin-Opener-Policy', 'same-origin')
            $res.Headers.Add('Cross-Origin-Embedder-Policy', 'require-corp')
            $res.Headers.Add('Cache-Control', 'no-cache')
            $res.ContentLength64 = $bytes.Length
            $res.OutputStream.Write($bytes, 0, $bytes.Length)
        }
        finally {
            $res.OutputStream.Close()
        }
    }
}
finally {
    $listener.Stop()
    $listener.Close()
}
