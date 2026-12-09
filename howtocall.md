> **Referenz.** One-Liner Client-Werkzeug-Calls für `webagent chat` (einfügen, wenn der Tool-Rahmen fehlt).

# How to call — one-liner

Eine Zeile kopieren, fertig. `id` jedes Mal neu. Bare JSON reicht (last-wins Parser); mit Marker optional.

**read:** `{"tool_calls":[{"id":"call_1","name":"read","arguments":{"path":"quest.md"}}]}`

**bash:** `{"tool_calls":[{"id":"call_2","name":"bash","arguments":{"command":"Get-ChildItem -Name","timeout":30}}]}`

**write:** `{"tool_calls":[{"id":"call_3","name":"write","arguments":{"path":"notes/tmp.txt","content":"hello\n"}}]}`

**edit:** `{"tool_calls":[{"id":"call_4","name":"edit","arguments":{"path":"notes/tmp.txt","old_string":"hello","new_string":"hi"}}]}`

**multi:** `{"tool_calls":[{"id":"call_5","name":"bash","arguments":{"command":"git status -sb","timeout":30}},{"id":"call_6","name":"read","arguments":{"path":"docs/CURRENT_WORK.md"}}]}`

**mit Marker (eine Zeile):** `WEBAGENT_INFERENCE/1 {"tool_calls":[{"id":"call_1","name":"read","arguments":{"path":"quest.md"}}]}`
