#!/usr/bin/env bash
set -euo pipefail

expected_commit=${1:?Expected build commit is required}
expected_tag_object=${2:-}
tag=${GITHUB_REF_NAME:?Release tag is required}

fail() {
  printf '::error::%s\n' "$*" >&2
  exit 1
}

if [[ "${GITHUB_REF:-}" != "refs/tags/$tag" || ! "$tag" =~ ^v(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)$ ]]; then
  fail "Expected a stable release tag of the form vX.Y.Z, got $tag."
fi

if ! ref=$(gh api "repos/$GITHUB_REPOSITORY/git/ref/tags/$tag"); then
  fail "Could not read the GitHub ref for $tag."
fi
if ! tag_object=$(jq -er '.object | select(.type == "tag") | .sha' <<< "$ref"); then
  fail "Release tag $tag must be annotated and signed."
fi
if [[ -n "$expected_tag_object" && "$tag_object" != "$expected_tag_object" ]]; then
  fail "Tag $tag moved from $expected_tag_object to $tag_object."
fi

if ! object=$(gh api "repos/$GITHUB_REPOSITORY/git/tags/$tag_object"); then
  fail "Could not read the GitHub tag object $tag_object for $tag."
fi
reason=$(jq -r '.verification.reason // "no verification reason returned"' <<< "$object")
if ! jq -e '.verification.verified == true' <<< "$object" > /dev/null; then
  fail "GitHub did not verify the signature on $tag ($tag_object): $reason."
fi

if ! jq -e --arg tag "$tag" --arg tag_object "$tag_object" --arg commit "$expected_commit" \
  '.sha == $tag_object and .tag == $tag and .object.type == "commit" and .object.sha == $commit' \
  <<< "$object" > /dev/null; then
  actual_target=$(jq -r '"\(.tag) points to \(.object.type) \(.object.sha)"' <<< "$object")
  fail "Expected signed tag $tag ($tag_object) to point directly to build commit $expected_commit; $actual_target."
fi

printf 'GitHub verified %s (%s) for build commit %s: %s.\n' "$tag" "$tag_object" "$expected_commit" "$reason" >&2
printf '%s\n' "$tag_object"
