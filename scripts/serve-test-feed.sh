#!/bin/bash
# Serves releases/feed/ at http://127.0.0.1:8765/ for local update tests (this Mac only).
cd "$(dirname "$0")/../releases/feed" && exec python3 -m http.server 8765 --bind 127.0.0.1
