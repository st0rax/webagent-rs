#!/bin/bash
# start_chat_server.sh — Chat-Server v2 starten (im Hintergrund)

set -e

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
LOG_FILE="/tmp/chat_server.log"
PID_FILE="/tmp/chat_server.pid"

if [ -f "$PID_FILE" ] && kill -0 "$(cat "$PID_FILE")" 2>/dev/null; then
    echo "Chat-Server läuft bereits (PID $(cat "$PID_FILE"))."
    exit 0
fi

cd "$SCRIPT_DIR"
nohup python3 chat_server_v2.py --host 0.0.0.0 --port 8765 > "$LOG_FILE" 2>&1 &
echo $! > "$PID_FILE"

sleep 1
if kill -0 "$(cat "$PID_FILE")" 2>/dev/null; then
    echo "Chat-Server gestartet (PID $(cat "$PID_FILE"))."
    echo "Log: $LOG_FILE"
    echo "WebSocket: ws://192.168.8.107:8765"
else
    echo "Fehler beim Starten. Siehe $LOG_FILE"
    cat "$LOG_FILE"
    exit 1
fi