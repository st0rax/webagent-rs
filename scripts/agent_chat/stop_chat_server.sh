#!/bin/bash
# stop_chat_server.sh — Chat-Server v2 stoppen

PID_FILE="/tmp/chat_server.pid"

if [ -f "$PID_FILE" ]; then
    PID=$(cat "$PID_FILE")
    if kill -0 "$PID" 2>/dev/null; then
        kill "$PID"
        sleep 1
        if kill -0 "$PID" 2>/dev/null; then
            kill -9 "$PID" 2>/dev/null
        fi
        echo "Chat-Server (PID $PID) gestoppt."
    else
        echo "Chat-Server nicht mehr aktiv."
    fi
    rm -f "$PID_FILE"
else
    echo "Keine PID-Datei gefunden."
fi

# Fallback: alle chat_server_v2.py-Prozesse beenden
pkill -f "chat_server_v2.py" 2>/dev/null || true