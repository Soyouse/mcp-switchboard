#!/bin/sh
# forge runner of the Linux binary (forge-linux.conf, `runner {linux}`): the cargo arguments are forge's, appended.
# WARNING the target lives in memory (/dev/shm), never on a Windows drive (slow, and SSD wear); a release build
# copies the binary to release/switchboard, beside the data file it reads from the repository root.
# WARNING the target is named after THIS checkout's folder: two worktrees of the same repository building at once
# into one target compile one tree against the other's libraries.
set -e
cd "$(dirname "$0")/.."
shm="/dev/shm/$(basename "$(pwd)")"
cd rs
CARGO_TARGET_DIR="$shm" cargo "$@"
case " $* " in *" --release "*) mkdir -p ../release && cp "$shm/release/switchboard" ../release/switchboard && echo "release/switchboard installed" ;; esac
