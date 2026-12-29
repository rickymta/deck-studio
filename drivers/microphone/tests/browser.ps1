<#
Runs in the test machine, beside phone.exe, deckstudio-microphone.exe and an installed driver. Edge records the
microphone with getUserMedia as a video call does, while the real plugin plays a tone of 440 Hz, and while
something else listens as SoundStudio does. Ends with 1 if one of them does not hear the tone.
#>
$ErrorActionPreference = 'Stop'
$page = @"
<!doctype html><meta charset="utf-8"><title>Microphone</title><script type="module">
const say = (body) => fetch('/result', { method: 'POST', body: JSON.stringify(body) })
try {
  ;(await navigator.mediaDevices.getUserMedia({ audio: true })).getTracks().forEach((t) => t.stop())
  const names = (await navigator.mediaDevices.enumerateDevices()).filter((d) => d.kind === 'audioinput')
  const ours = names.find((d) => d.label.startsWith('DeckStudio Microphone'))
  const audio = { deviceId: { exact: ours.deviceId }, echoCancellation: false, noiseSuppression: false, autoGainControl: false }
  const stream = await navigator.mediaDevices.getUserMedia({ audio })
  const context = new AudioContext()
  const analyser = new AnalyserNode(context, { fftSize: 32768, smoothingTimeConstant: 0 })
  context.createMediaStreamSource(stream).connect(analyser)
  await context.resume()
  await new Promise((done) => setTimeout(done, 4000))
  const bins = new Float32Array(analyser.frequencyBinCount)
  analyser.getFloatFrequencyData(bins)
  const loudest = bins.indexOf(Math.max(...bins))
  await say({ microphone: stream.getAudioTracks()[0].label, hertz: (loudest * context.sampleRate) / 32768, dB: bins[loudest] })
} catch (e) { await say({ error: String(e) }) }
</script>
"@
$web = [Net.HttpListener]::new()
$web.Prefixes.Add('http://localhost:8123/')
$web.Start()
$pipe = [IO.Pipes.NamedPipeServerStream]::new('SoundStudio-phone', 'In', 1, 'Byte', 'Asynchronous', 1MB, 0)
$connected = $pipe.WaitForConnectionAsync()
$phone = Start-Process "$PSScriptRoot\phone.exe" "$PSScriptRoot\deckstudio-microphone.exe", 45 -NoNewWindow -PassThru -RedirectStandardOutput "$PSScriptRoot\phone.txt"
$edge = Start-Process "${env:ProgramFiles(x86)}\Microsoft\Edge\Application\msedge.exe" '--no-first-run', '--use-fake-ui-for-media-stream', '--autoplay-policy=no-user-gesture-required', "--user-data-dir=$PSScriptRoot\edge", 'http://localhost:8123/' -PassThru
try {
    if (-not $connected.Wait(10000)) { throw 'The plugin did not come to the pipe of SoundStudio.' }
    $heard = [byte[]]::new(8 + 96000 * 2)
    $reading = 0
    while ($reading -lt $heard.Length) { $reading += $pipe.Read($heard, $reading, $heard.Length - $reading) }
    $loudest = 0
    for ($i = 8 + 96000; $i -lt $heard.Length; $i += 2) { $loudest = [Math]::Max($loudest, [BitConverter]::ToInt16($heard, $i)) }
    "SoundStudio hears at most $([Math]::Round($loudest / 32768, 3)) of 0.25"
    # It goes on listening.
    $rest = $pipe.CopyToAsync([IO.Stream]::Null)
    $until = (Get-Date).AddSeconds(35)
    $result = $null
    while (-not $result) {
        $request = $web.GetContextAsync()
        while (-not $request.Wait(500)) { if ((Get-Date) -gt $until) { throw 'Edge says nothing.' } }
        $context = $request.Result
        if ($context.Request.HttpMethod -eq 'POST') {
            $result = [IO.StreamReader]::new($context.Request.InputStream).ReadToEnd()
        } elseif ($context.Request.Url.AbsolutePath -eq '/') {
            $bytes = [Text.Encoding]::UTF8.GetBytes($page)
            $context.Response.ContentType = 'text/html'
            $context.Response.OutputStream.Write($bytes, 0, $bytes.Length)
        } else { $context.Response.StatusCode = 404 }
        $context.Response.Close()
    }
    "Edge: $result"
    Get-Content "$PSScriptRoot\phone.txt" -Tail 1
    # 0.25 is -12 dB, half of a sine is at the negative frequency (-6 dB), and the Blackman window takes 7.5 dB.
    $edgeHears = $result | ConvertFrom-Json
    if ($loudest -lt 7000 -or $edgeHears.error -or [Math]::Abs($edgeHears.hertz - 440) -gt 3 -or [Math]::Abs($edgeHears.dB + 25.6) -gt 2) { throw 'The tone is missing.' }
} finally {
    $web.Close()
    $pipe.Dispose()
    Stop-Process $phone -ErrorAction SilentlyContinue
    Stop-Process $edge -ErrorAction SilentlyContinue
}
