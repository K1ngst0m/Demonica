#!/usr/bin/env bash
# Sign in directly to RetroAchievements. Keep credentials out of argv.
set +x
set -eu
echo 'Powered by RetroAchievements (retroachievements.org)'
read -r -p 'RetroAchievements user name > ' username
read -rs -p 'Password > ' password
printf '\n'
printf '%s\n%s\n' "$username" "$password" | "${DEMONICA_BIN:-./demonica}" --ra-login "$@"
