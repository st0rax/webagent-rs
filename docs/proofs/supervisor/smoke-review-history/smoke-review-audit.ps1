$ErrorActionPreference = 'Stop'
$repo = 'C:\Users\lonov\AppData\Local\Temp\opencode\review-smoke-bc1c781'
$run = 'C:\Users\lonov\AppData\Local\Temp\opencode\teamleiter-smoke-v2-20261214-172420'
$exe = 'C:\Users\lonov\AppData\Local\Temp\opencode\webagent-rs-origin-fix-target\release\webagent.exe'
$dll = 'C:\Users\lonov\AppData\Local\Temp\opencode\webagent-rs-origin-fix-target\release\WebView2Loader.dll'
$transcript = 'C:\Users\lonov\AppData\Local\webagent\data\agents\teamleiter.chat.jsonl'
$guardianPath = 'C:\Users\lonov\AppData\Local\Temp\opencode\teamleiter-smoke-v2-cleanup-guardian.json'
$paths = [ordered]@{
    final_evidence = (Join-Path $run 'final-evidence.json')
    response = (Join-Path $run 'response.json')
    stderr = (Join-Path $run 'stderr.log')
    controller_summary = (Join-Path $run 'summary.json')
    session_log = 'C:\Users\lonov\AppData\Local\webagent\data\logs\sessions\20261214-172421-launcher-15748.log'
    session_jsonl = 'C:\Users\lonov\AppData\Local\webagent\data\logs\sessions\20261214-172421-launcher-15748.jsonl'
    exe = $exe
    loader = $dll
    transcript = $transcript
}
$hashes = [ordered]@{}
foreach ($entry in $paths.GetEnumerator()) {
    $item = Get-Item -LiteralPath $entry.Value
    $hashes[$entry.Key] = [ordered]@{
        path = $item.FullName
        length = $item.Length
        sha256 = (Get-FileHash -Algorithm SHA256 -LiteralPath $item.FullName).Hash.ToLowerInvariant()
    }
}
$finalEvidence = Get-Content -Raw -LiteralPath $paths.final_evidence | ConvertFrom-Json
$controller = Get-Content -Raw -LiteralPath $paths.controller_summary | ConvertFrom-Json
$guardian = Get-Content -Raw -LiteralPath $guardianPath | ConvertFrom-Json
$unique = @($guardian.captured_tree | Group-Object pid | ForEach-Object { $_.Group[0] } | Sort-Object { [int]$_.pid })
$tail = @(Get-Content -LiteralPath $transcript -Tail 2 | ForEach-Object { $_ | ConvertFrom-Json })
$processes = @(Get-CimInstance Win32_Process | Where-Object {
    $_.ExecutablePath -eq $exe -or $_.ExecutablePath -eq 'C:\Users\lonov\Desktop\spielewiese\webagent.exe'
} | Select-Object ProcessId, ParentProcessId, Name, ExecutablePath, CreationDate)
$source = Get-Content -LiteralPath (Join-Path $repo 'crates\webagent-webui\src\launcher.rs')
$readSite = ($source[190..205] -join "`n")
$parseSite = ($source[495..530] -join "`n")
$result = [ordered]@{
    audited_at = (Get-Date).ToUniversalTime().ToString('o')
    git = [ordered]@{
        head = (& git -C $repo rev-parse HEAD)
        status = @(& git -C $repo status --short)
        diff_stat = @(& git -C $repo diff --stat f0f4aa3205cb55a5607fa10010838618564c4598..bc1c781d0262ce518e7fa9dacf017bebd6b5b260)
    }
    hashes = $hashes
    smoke_claim = [ordered]@{
        classification = $finalEvidence.classification
        request_started_at = $finalEvidence.request_started_at
        request_finished_at = $finalEvidence.request_finished_at
        http_status = $finalEvidence.request.http_status
        reply = $finalEvidence.request.reply
        tools_used = @($finalEvidence.request.tools_used)
        delegations = @($finalEvidence.request.delegations)
        transcript_before_bytes = $finalEvidence.transcript.before_bytes
        transcript_before_sha256 = $finalEvidence.transcript.before_sha256
        transcript_after_bytes = $finalEvidence.transcript.after_bytes
        transcript_after_sha256 = $finalEvidence.transcript.after_sha256
        transcript_delta_bytes = $finalEvidence.transcript.delta_bytes
        panic_markers_session = $finalEvidence.session.panic_markers_present
        panic_markers_stderr = $finalEvidence.stderr.panic_markers_present
    }
    transcript_tail = $tail
    controller_cleanup = [ordered]@{
        launcher_exited_before_cleanup = $controller.launcher_exited_before_cleanup
        cleanup_forced = $controller.cleanup_forced
        cleanup_exit_code = $controller.cleanup_exit_code
        fallback_cleanup_exit_codes = @($controller.fallback_cleanup_exit_codes)
        survivors_after_cleanup = @($controller.survivors_after_cleanup)
        new_target_exe_pids_after_cleanup = @($controller.new_target_exe_pids_after_cleanup)
    }
    guardian_cleanup = [ordered]@{
        started_at = $guardian.started_at
        finished_at = $guardian.finished_at
        error = $guardian.error
        controller_exited_normally = $guardian.controller_exited_normally
        controller_stopped_after_deadline = $guardian.controller_stopped_after_deadline
        cleanup_roots = @($guardian.cleanup_roots)
        cleanup_exit_codes = @($guardian.cleanup_exit_codes)
        captured_observation_rows = @($guardian.captured_tree).Count
        captured_unique_pid_count = $unique.Count
        captured_unique = @($unique | ForEach-Object { [ordered]@{ pid = [int]$_.pid; name = $_.name } })
        survivors_after_cleanup = @($guardian.survivors_after_cleanup)
        unrelated_api_bridge_pids_observed = @($guardian.unrelated_api_bridge_pids_observed)
    }
    current_processes = $processes
    launcher_source = [ordered]@{
        read_site = $readSite
        parse_site = $parseSite
        read_once_observed = ($readSite -match 'read\(&mut buf\)' -or $readSite -match 'read\(&mut')
        content_length_complete_body_loop_observed = ($readSite -match 'Content-Length' -or $parseSite -match 'Content-Length')
    }
    limitations = [ordered]@{
        pre_smoke_transcript_bytes_retained_separately = $false
        raw_wire_http_capture_retained = $false
        original_panic_reproduced = $false
    }
}
$result | ConvertTo-Json -Depth 12
