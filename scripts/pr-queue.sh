#!/usr/bin/env bash
# Lets only the open pull request with the lowest number run its checks. Marks
# the others as waiting, and starts the checks that were held back while the
# first one waited. .github/workflows/pr-queue.yml runs this; see
# docs/design/checks.typ.
#
# Needs `gh` signed in and GITHUB_REPOSITORY (owner/name).
set -euo pipefail

repo="repos/$GITHUB_REPOSITORY"
context="Pull request queue"
wait="${QUEUE_WAIT:-10}"    # seconds between looks at a run
tries="${QUEUE_TRIES:-120}" # looks before giving up

# The open pull requests, lowest number first: "number commit" on each line.
open_prs() {
  local page=1 lines
  while :; do
    lines=$(gh api "$repo/pulls?state=open&sort=created&direction=asc&per_page=100&page=$page" \
      --jq '.[] | "\(.number) \(.head.sha)"')
    [ -z "$lines" ] || echo "$lines"
    [ "$(grep -c . <<< "$lines")" = 100 ] || break
    page=$((page + 1))
  done
}

# mark COMMIT STATE DESCRIPTION, unless the commit already says so.
mark() {
  local now
  now=$(gh api "$repo/commits/$1/status?per_page=100" \
    --jq ".statuses[] | select(.context == \"$context\") | \"\(.state) \(.description)\"")
  [ "$now" = "$2 $3" ] && return
  gh api -X POST "$repo/statuses/$1" -f state="$2" -f description="$3" \
    -f context="$context" --silent
}

# The newest run of each workflow on a commit: "id status".
runs() {
  gh api "$repo/actions/runs?head_sha=$1&event=pull_request&per_page=100" \
    --jq '.workflow_runs | group_by(.workflow_id)[] | max_by(.id) | "\(.id) \(.status)"'
}

# What became of a run's turn:
#   held     finished, with everything after the turn skipped
#   running  its checks run or ran, or it failed, or it has no turn
#   unknown  too early to say
verdict() { # ID STATUS
  gh api "$repo/actions/runs/$1/jobs?filter=latest&per_page=100" --jq '
    ([.jobs[] | select(.name == "turn" or (.name | endswith("turn / turn")))]) as $turn
    | (.jobs - $turn) as $rest
    | if any($rest[]; .conclusion != "skipped" and .status != "waiting") then "running"
      elif "'"$2"'" != "completed" then "unknown"
      elif ($turn | length) > 0 and all($turn[]; .conclusion == "success")
           and ($rest | length) > 0 then "held"
      else "running" end'
}

# Starts the held checks of a commit, and returns once none is held.
start() { # NUMBER COMMIT
  local try id status undecided
  for ((try = 0; try < tries; try++)); do
    [ "$(open_prs | head -n 1)" = "$1 $2" ] || return 0 # merged, closed or pushed to
    undecided=
    while read -r id status; do
      [ -n "$id" ] || continue
      case "$(verdict "$id" "$status")" in
        held)
          echo "#$1: starting run $id"
          # Refused when another queue run was faster: the next look tells.
          gh api -X POST "$repo/actions/runs/$id/rerun" --silent || true
          undecided=1
          ;;
        unknown) undecided=1 ;;
      esac
    done <<< "$(runs "$2")"
    [ -n "$undecided" ] || return 0
    sleep "$wait"
  done
  echo "::error::could not start the checks of #$1: push to it, or run them again by hand"
  return 1
}

# Asks again for the machines that GitHub had none of. It gives up on a job after
# 15 minutes in line. Three times at most, not counting the queue's own start.
retry() { # COMMIT
  local run job why
  while read -r run; do
    [ -n "$run" ] || continue
    while read -r job; do
      [ -n "$job" ] || continue
      why=$(gh api "$repo/check-runs/$job/annotations" --jq '.[].message')
      [[ "$why" == *"not acquired by Runner"* ]] || continue
      echo "No machine for job $job of run $run: asking again"
      gh api -X POST "$repo/actions/jobs/$job/rerun" --silent || true
    done <<< "$(gh api "$repo/actions/runs/$run/jobs?filter=latest&per_page=100" \
      --jq '.jobs[] | select(.conclusion == "cancelled" and (.steps | length) == 0) | .id')"
  done <<< "$(gh api "$repo/actions/runs?head_sha=$1&event=pull_request&per_page=100" \
    --jq '.workflow_runs[] | select(.status == "completed" and .conclusion != "success" and .run_attempt < 5) | .id')"
}

# Again from the top when the line moved in the meantime.
while :; do
  line=$(open_prs)
  [ -n "$line" ] || { echo "No open pull requests."; exit; }
  read -r first commit <<< "$line"
  echo "First in line: #$first"
  while read -r number sha; do
    [ "$number" = "$first" ] || mark "$sha" pending "Waiting for its turn: #$first is checked first"
  done <<< "$line"
  start "$first" "$commit"
  [ "$(open_prs)" = "$line" ] || continue
  mark "$commit" success "First in line: its checks may run"
  retry "$commit"
  break
done
