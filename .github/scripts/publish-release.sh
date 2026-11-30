#!/usr/bin/env bash
set -euo pipefail

tag=${GITHUB_REF_NAME:?Release tag is required}
commit=${RELEASE_COMMIT:?Verified build commit is required}
tag_object=${RELEASE_TAG_OBJECT:?Verified tag object is required}

fail() {
  printf '::error::%s\n' "$*" >&2
  exit 1
}

[[ "$GITHUB_EVENT_NAME" == push ]] || fail "Publishing requires a tag push."

target_list=$(jq -er '.include[].target' <<< "$RELEASE_MATRIX")
mapfile -t targets <<< "$target_list"
shopt -s nullglob dotglob
artifact_dirs=(artifacts/*)
if (( ${#artifact_dirs[@]} != ${#targets[@]} )); then
  fail "Expected ${#targets[@]} release artifacts, found ${#artifact_dirs[@]}."
fi

mkdir dist
archives=()
for target in "${targets[@]}"; do
  artifact="artifacts/release-$target"
  archive="meta-lang-$tag-$target.tar.gz"
  entries=("$artifact"/*)
  archive_path="$artifact/$archive"
  if (( ${#entries[@]} != 1 )) || [[ "${entries[0]}" != "$archive_path" || ! -s "$archive_path" || ! -f "$archive_path" || -L "$archive_path" ]]; then
    fail "Expected exactly one nonempty archive $archive in $artifact."
  fi
  mv -- "$archive_path" "dist/$archive"
  archives+=("$archive")
done
(cd dist && sha256sum -- "${archives[@]}" > SHA256SUMS)

releases=$(gh api --paginate --slurp "repos/$GITHUB_REPOSITORY/releases?per_page=100")
existing=$(jq -r --arg tag "$tag" \
  'first(.[][] | select(.tag_name == $tag) | if .draft then "draft" else "published" end) // empty' \
  <<< "$releases")
if [[ -n "$existing" ]]; then
  fail "A $existing release for $tag already exists. Inspect it before retrying."
fi

bash .github/scripts/verify-release-tag.sh "$commit" "$tag_object" > /dev/null
(
  cd dist
  gh release create "$tag" --repo "$GITHUB_REPOSITORY" \
    --draft --verify-tag --target "$commit" --title "Meta-lang $tag" --generate-notes \
    "${archives[@]}" SHA256SUMS
)
bash .github/scripts/verify-release-tag.sh "$commit" "$tag_object" > /dev/null
gh release edit "$tag" --repo "$GITHUB_REPOSITORY" --tag "$tag" --verify-tag --draft=false
