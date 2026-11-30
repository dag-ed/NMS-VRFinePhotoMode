param([string] $Language = 'ja')

# Windows PowerShell projects WinRT IAsyncOperation into .NET Framework tasks.
$ErrorActionPreference = 'Stop'
[Console]::InputEncoding = [Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)
Add-Type -AssemblyName System.Runtime.WindowsRuntime
$asTask = [System.WindowsRuntimeSystemExtensions].GetMethods() | Where-Object {
    $_.Name -eq 'AsTask' -and $_.IsGenericMethod -and $_.GetParameters().Count -eq 1 -and
    $_.GetParameters()[0].ParameterType.Name -eq 'IAsyncOperation`1'
} | Select-Object -First 1

function Await($Operation, [type] $Type) {
    $task = $asTask.MakeGenericMethod($Type).Invoke($null, @($Operation))
    $task.GetAwaiter().GetResult()
}

$null = [Windows.Storage.Streams.IRandomAccessStream, Windows.Storage.Streams, ContentType=WindowsRuntime]
$decoderType = [Windows.Graphics.Imaging.BitmapDecoder, Windows.Graphics.Imaging, ContentType=WindowsRuntime]
$bitmapType = [Windows.Graphics.Imaging.SoftwareBitmap, Windows.Graphics.Imaging, ContentType=WindowsRuntime]
$resultType = [Windows.Media.Ocr.OcrResult, Windows.Media.Ocr, ContentType=WindowsRuntime]
$languageType = [Windows.Globalization.Language, Windows.Globalization, ContentType=WindowsRuntime]
$engineType = [Windows.Media.Ocr.OcrEngine, Windows.Media.Ocr, ContentType=WindowsRuntime]
$engine = $engineType::TryCreateFromLanguage($languageType::new($Language))
if (!$engine) { throw "Windows OCR language unavailable: $Language" }

while ($null -ne ($line = [Console]::ReadLine())) {
    try {
        $timer = [Diagnostics.Stopwatch]::StartNew()
        $image = ConvertFrom-Json -InputObject $line
        $file = [IO.File]::OpenRead($image)
        try {
            $stream = [IO.WindowsRuntimeStreamExtensions]::AsRandomAccessStream($file)
            try {
                $decoder = Await ($decoderType::CreateAsync($stream)) $decoderType
                $bitmap = Await ($decoder.GetSoftwareBitmapAsync()) $bitmapType
                try { $result = Await ($engine.RecognizeAsync($bitmap)) $resultType }
                finally { $bitmap.Dispose() }
            } finally { $stream.Dispose() }
        } finally { $file.Dispose() }
        $lines = @(foreach ($item in $result.Lines) {
            $x = [double]::PositiveInfinity
            $y = [double]::PositiveInfinity
            $right = $bottom = 0.0
            foreach ($word in $item.Words) {
                $rect = $word.BoundingRect
                $x = [Math]::Min($x, $rect.X)
                $y = [Math]::Min($y, $rect.Y)
                $right = [Math]::Max($right, $rect.X + $rect.Width)
                $bottom = [Math]::Max($bottom, $rect.Y + $rect.Height)
            }
            if ($item.Words.Count -gt 0) {
                @{text = $item.Text; box = @($x, $y, ($right - $x), ($bottom - $y))}
            }
        })
        $reply = @{lines = $lines; ocr_ms = $timer.ElapsedMilliseconds}
    } catch {
        $reply = @{error = $_.Exception.Message}
    }
    [Console]::WriteLine((ConvertTo-Json -InputObject $reply -Compress -Depth 5))
}
