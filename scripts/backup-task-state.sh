#!/usr/bin/env bash
set -uo pipefail
ROOT="D:/DSH-XCj"
DEST="$ROOT/.temp/task-backups/$(date +%Y%m%d-%H%M%S)"
mkdir -p "$DEST"
cd "$ROOT" || exit 1
case "${1:-backup}" in
  backup)
    git diff > "$DEST/worktree.patch" 2>&1
    git status --short > "$DEST/status.txt" 2>&1
    git diff --name-only > "$DEST/files.txt" 2>&1
    cp docs/plans/task.md "$DEST/task.md" 2>/dev/null || true
    echo "BACKUP=$DEST"
    echo "FILES=$(wc -l < "$DEST/files.txt")"
    ;;
  *) echo "usage: backup-task-state.sh backup" >&2; exit 2 ;;
esac
