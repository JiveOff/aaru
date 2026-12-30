#!/usr/bin/env bash
# Signs the archives and the installer of a draft release with the maintainer's GPG key, and adds the signatures to
# the draft. Aaru refuses to install an update without it. Needs `gh` and `gpg`.
#
#   tools/sign_release.sh v0.2.0
set -euo pipefail

key=5618D8142A9C85A89BE0072B2AE3B4CFA2406B91
repository=JiveOff/aaru
tag=${1:?usage: tools/sign_release.sh v<version>}
windows=aaru-${tag#v}-windows-x64.zip
setup=aaru-${tag#v}-setup.exe
# Experimental: a draft may come without it.
linux=aaru-${tag#v}-linux-x64.tar.gz

if [[ $(gh release view "$tag" --repo "$repository" --json isDraft --jq .isDraft) != true ]]; then
  echo "$tag is not a draft: sign before publishing" >&2
  exit 1
fi

folder=$(mktemp -d)
trap 'rm -r -- "$folder"' EXIT
gh release download "$tag" --repo "$repository" \
  --pattern "$windows" --pattern "$setup" --pattern "$linux" --dir "$folder"
archives=("$windows" "$setup")
if [[ -e "$folder/$linux" ]]; then
  archives+=("$linux")
else
  echo "No Linux archive in this draft."
fi

# Signing says "this is mine": first make sure that every file was built by the release
# workflow, from this tag.
for archive in "${archives[@]}"; do
  gh attestation verify "$folder/$archive" --repo "$repository" \
    --signer-workflow "$repository/.github/workflows/release.yml" --source-ref "refs/tags/$tag"
done

for archive in "${archives[@]}"; do
  gpg --local-user "$key!" --armor --detach-sign "$folder/$archive"
  gpg --verify "$folder/$archive.asc" "$folder/$archive"
  gh release upload "$tag" "$folder/$archive.asc" --repo "$repository"
done
echo "Signed. Try the installer and the archive on the PC, then publish $tag on GitHub."
