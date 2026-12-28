$ErrorActionPreference = 'Continue'
"PS $($PSVersionTable.PSVersion) $([Environment]::OSVersion.VersionString) $env:PROCESSOR_ARCHITECTURE"
Add-Type -AssemblyName System.Runtime.WindowsRuntime
$null = [Windows.Media.SpeechRecognition.SpeechRecognizer, Windows.Media, ContentType = WindowsRuntime]
$null = [Windows.Globalization.Language, Windows.Globalization, ContentType = WindowsRuntime]
$op = ([System.WindowsRuntimeSystemExtensions].GetMethods() | ? { $_.Name -eq 'AsTask' -and $_.GetParameters().Count -eq 1 -and $_.GetParameters()[0].ParameterType.Name -eq 'IAsyncOperation`1' })[0]
$act = ([System.WindowsRuntimeSystemExtensions].GetMethods() | ? { $_.Name -eq 'AsTask' -and $_.GetParameters().Count -eq 1 -and !$_.IsGenericMethod })[0]
function Await($o, $t) { $k = $op.MakeGenericMethod($t).Invoke($null, @($o)); if ($k.Wait(20000)) { $k.Result } else { 'timed out' } }
function AwaitAct($o) { $k = $act.Invoke($null, @($o)); if ($k.Wait(20000)) { 'done' } else { 'timed out' } }
function Why($e) { $x = $e.Exception; while ($x) { '  {0:X8} {1}: {2}' -f $x.HResult, $x.GetType().Name, $x.Message; $x = $x.InnerException } }
$T = [Windows.Media.SpeechRecognition.SpeechRecognizer]
"system language: $($T::SystemSpeechLanguage.LanguageTag)"
"topics: $(($T::SupportedTopicLanguages | % LanguageTag) -join ' ')"
"grammars: $(($T::SupportedGrammarLanguages | % LanguageTag) -join ' ')"
function Try-It($tag) {
  "--- $tag"
  try { $r = $T::new([Windows.Globalization.Language]::new($tag)); "made: $($r.CurrentLanguage.LanguageTag)" } catch { 'could not be made'; Why $_; return }
  try { $c = Await $r.CompileConstraintsAsync() ([Windows.Media.SpeechRecognition.SpeechRecognitionCompilationResult]); "compiled: $($c.Status)" } catch { 'compile failed'; Why $_ }
  try { "start: $(AwaitAct $r.ContinuousRecognitionSession.StartAsync())"; Start-Sleep 1; "state: $($r.State)"; "stop: $(AwaitAct $r.ContinuousRecognitionSession.StopAsync())" } catch { 'start failed'; Why $_ }
  $r.Dispose()
}
foreach ($k in 'HKCU:\Software\Microsoft\Speech_OneCore\Settings\OnlineSpeechPrivacy','HKLM:\SOFTWARE\Microsoft\Speech_OneCore\Recognizers\Tokens') { "$k"; Get-Item $k -EA SilentlyContinue | Out-String; Get-ChildItem $k -EA SilentlyContinue | % Name }
'en-US','ko-KR' | % { Try-It $_ }
'=== with online speech allowed'
$null = New-Item -Force 'HKCU:\Software\Microsoft\Speech_OneCore\Settings\OnlineSpeechPrivacy'
Set-ItemProperty 'HKCU:\Software\Microsoft\Speech_OneCore\Settings\OnlineSpeechPrivacy' HasAccepted 1 -Type DWord
'en-US','ko-KR' | % { Try-It $_ }
'=== sound devices'
Get-CimInstance Win32_SoundDevice | % { "$($_.Name) $($_.Status)" }
Get-PnpDevice -Class AudioEndpoint -EA SilentlyContinue | % { "$($_.FriendlyName) $($_.Status)" }
Get-Service Audiosrv,AudioEndpointBuilder | % { "$($_.Name) $($_.Status)" }
Add-Type -AssemblyName System.Speech
"voices: $(([System.Speech.Synthesis.SpeechSynthesizer]::new().GetInstalledVoices() | % { $_.VoiceInfo.Name }) -join ', ')"
