#!/usr/bin/env bash
# Signs the archive of a draft release with Antoine's GPG key, and adds the signature to
# the draft. Aaru refuses to install an update without it. Needs `gh` and `gpg`.
#
#   tools/sign_release.sh v0.2.0
set -euo pipefail

key=5618D8142A9C85A89BE0072B2AE3B4CFA2406B91
repository=JiveOff/aaru
tag=${1:?usage: tools/sign_release.sh v<version>}
archive=aaru-${tag#v}-windows-x64.zip

if [[ $(gh release view "$tag" --repo "$repository" --json isDraft --jq .isDraft) != true ]]; then
  echo "$tag is not a draft: sign before publishing" >&2
  exit 1
fi

folder=$(mktemp -d)
trap 'rm -r -- "$folder"' EXIT
gh release download "$tag" --repo "$repository" --pattern "$archive" --dir "$folder"

# Signing says "this is mine": first make sure that the archive was built by the release
# workflow, from this tag.
gh attestation verify "$folder/$archive" --repo "$repository" \
  --signer-workflow "$repository/.github/workflows/release.yml" --source-ref "refs/tags/$tag"

gpg --local-user "$key!" --armor --detach-sign "$folder/$archive"
gpg --verify "$folder/$archive.asc" "$folder/$archive"
gh release upload "$tag" "$folder/$archive.asc" --repo "$repository"
echo "Signed. Try the archive on the PC, then publish $tag on GitHub."
