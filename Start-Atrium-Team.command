#!/bin/zsh
cd "${0:A:h}" || exit 1
export PATH="$HOME/.cargo/bin:/opt/homebrew/bin:$HOME/.local/bin:/usr/local/bin:$PATH"
mkdir -p .team || exit 1
touch .team/workers.lock || exit 1
zmodload zsh/system || exit 1
if ! zsystem flock -t 0 -f lockfd .team/workers.lock; then
  echo 'The team is already running.'
  exit 1
fi
node docs/team/review.mjs --run --phase5
team_result=$?
zsystem flock -u $lockfd
echo "Team exit $team_result"
if [[ -t 0 ]]; then read -r '?Press Return to close.'; fi
exit $team_result
