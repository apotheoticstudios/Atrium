#!/bin/zsh
cd "${0:A:h}" || exit 1
export PATH="$HOME/.cargo/bin:/opt/homebrew/bin:$HOME/.local/bin:/usr/local/bin:$PATH"
mkdir -p .team || exit 1
touch .team/phase3.lock || exit 1
zmodload zsh/system || exit 1
if ! zsystem flock -t 0 -f lockfd .team/phase3.lock; then
  echo 'The Phase 3 team is already running.'
  exit 1
fi
echo 'Atrium Phase 3 — running two Claude Code workers in separate local checkouts.'
node docs/team/review.mjs --run --phase3
team_result=$?
zsystem flock -u $lockfd
echo "Team exit $team_result"
read -r '?Press Return to close.'
exit $team_result
