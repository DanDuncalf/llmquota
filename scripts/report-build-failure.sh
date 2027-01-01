#!/usr/bin/env bash
# Usage: BUILD_RESULT=<success|failure|cancelled> report-build-failure.sh
# Called by the `report` job of each workflow; pushes buildfailure.md to the branch.
set -euo pipefail

result="${BUILD_RESULT:-}"
if [ "$result" = "cancelled" ] || [ -z "$result" ]; then
  exit 0
fi

repo="${GITHUB_REPOSITORY:?GITHUB_REPOSITORY required}"
branch="${GITHUB_REF_NAME:?GITHUB_REF_NAME required}"
if [ "${GITHUB_REF_TYPE:-branch}" = "tag" ]; then
  branch="$(gh api "repos/$repo" --jq .default_branch)"
fi
server="${GITHUB_SERVER_URL:-https://github.com}"
sha="${GITHUB_SHA:-$(git rev-parse HEAD)}"
run_id="${GITHUB_RUN_ID:-0}"
workflow="${GITHUB_WORKFLOW:-CI}"

git config user.name "github-actions[bot]"
git config user.email "github-actions[bot]@users.noreply.github.com"
git fetch origin "$branch"
git checkout -B "$branch" FETCH_HEAD

file="buildfailure.md"
if [ "$result" = "success" ]; then
  if [ ! -f "$file" ]; then
    exit 0
  fi
  git rm -q "$file"
  msg="ci: clear buildfailure.md (builds pass) [skip ci]"
else
  failed_jobs=""
  if [ "$run_id" != "0" ] && [ -n "${GH_TOKEN:-}" ]; then
    failed_jobs="$(gh api "repos/$repo/actions/runs/$run_id/jobs?per_page=100" \
      --jq '.jobs[] | select(.conclusion == "failure") | "- **\(.name)**" + (([.steps[]? | select(.conclusion == "failure") | .name] | join(", ")) as $s | if $s == "" then "" else " — failed step(s): " + $s end)' \
      2>/dev/null || true)"
  fi
  {
    echo "# Build failure"
    echo
    echo "- Workflow: $workflow (result: $result)"
    echo "- Branch: \`$branch\`"
    echo "- Commit: $server/$repo/commit/$sha"
    echo "- Run: $server/$repo/actions/runs/$run_id"
    echo "- Reported: $(date -u +%Y-%m-%dT%H:%M:%SZ)"
    if [ -n "$failed_jobs" ]; then
      echo
      echo "## Failed jobs"
      echo
      echo "$failed_jobs"
    fi
  } > "$file"
  git add "$file"
  if git diff --cached --quiet; then
    exit 0
  fi
  msg="ci: record build failure in buildfailure.md [skip ci]"
fi

git commit -q -m "$msg"
for _ in 1 2 3 4 5; do
  if git push origin "HEAD:$branch"; then
    exit 0
  fi
  git pull --rebase origin "$branch" || git rebase --abort
  sleep 5
done
echo "Failed to push $file to $branch" >&2
exit 1
