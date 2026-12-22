#!/bin/zsh
cd "${0:A:h}" || exit 1
export PATH="$HOME/.cargo/bin:/opt/homebrew/bin:$HOME/.local/bin:/usr/local/bin:$PATH"
mkdir -p .team
echo 'Atrium Phase 1 — collecting source proposals and fetching Rust dependencies.'
export CARGO_HOME="$PWD/.local/cargo"
cargo fetch --target "$(rustc -vV | awk '/^host:/ {print $2}')" >.team/fetch.log 2>&1 &
fetch_pid=$!
node docs/team/review.mjs --run --login --phase1
team_result=$?
wait $fetch_pid
fetch_result=$?
if (( fetch_result )); then tail -10 .team/fetch.log; else echo 'Rust dependencies ready.'; fi
echo "Team exit $team_result, Cargo exit $fetch_result"
read -r '?Press Return to close.'
exit $((team_result || fetch_result))
