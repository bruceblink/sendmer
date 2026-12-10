#!/usr/bin/env bash
# Read-only preflight for the existing formal release workflow.
set -euo pipefail

api_token="${RELEASE_ADMIN_TOKEN:-${GITHUB_TOKEN:-}}"
if [ -z "$api_token" ]; then
  echo "No token available to verify immutable releases." >&2
  exit 1
fi
if ! settings="$(GH_TOKEN="$api_token" gh api --method GET "repos/${GITHUB_REPOSITORY}/immutable-releases" 2>/dev/null)"; then
  echo "Cannot verify immutable releases. Check RELEASE_ADMIN_TOKEN administration:read access." >&2
  exit 1
fi
if ! jq -e '.enabled == true' <<<"$settings" >/dev/null 2>&1; then
  echo "Repository immutable releases are disabled or unverified." >&2
  exit 1
fi
echo "Repository immutable releases are enabled."

if [ -z "${CARGO_REGISTRY_TOKEN:-}" ]; then
  echo "CARGO_REGISTRY_TOKEN is not configured." >&2
  exit 1
fi
echo "CARGO_REGISTRY_TOKEN is configured; publish permission is not tested."
echo "Read-only preflight passed. No Tag, Release or crate created."
