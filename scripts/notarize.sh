#!/usr/bin/env bash
# Signs the macOS programs of a release with the author's Developer ID, has Apple notarize them, and publishes the release.
#
#   scripts/notarize.sh v0.2.3                once the workflow «release» has left its draft
#   scripts/notarize.sh v0.2.3 --no-upload    leaves the signed files in a folder and GitHub as it was
#
# It runs on the author's Mac: the certificate «Developer ID Application» stays in the Keychain, and no secret of Apple's goes
# to GitHub. It needs `gh` and `asc` (App Store Connect CLI), both signed in, and `jq`. It builds nothing: it signs what the CI
# built, after checking it against SHA256SUMS. A second run signs again and is harmless.
set -euo pipefail

TAG="${1:?usage: scripts/notarize.sh v<version> [--no-upload]}"
REPO=denya/don-verifactu
TEAM=9734E5N739
# macOS tells programs apart by this name and the team: a change makes the Keychain ask everybody again.
IDENTIFIER=com.denyamsk.verifactu
TARGETS="aarch64-apple-darwin x86_64-apple-darwin"

fail() { echo "ERROR: $*" >&2; exit 1; }
case "${2:-}" in "" | --no-upload) ;; *) fail "unknown argument $2" ;; esac
for tool in gh asc jq codesign ditto shasum; do command -v "$tool" >/dev/null || fail "$tool is missing"; done
identity=$(security find-identity -v -p codesigning | awk -v team="($TEAM)" '/Developer ID Application/ && index($0, team) { print $2; exit }')
[ -n "$identity" ] || fail "no certificate «Developer ID Application» of the team $TEAM in the Keychain"

dir=$(mktemp -d "${TMPDIR:-/tmp}/verifactu-notarize.XXXXXX")
echo "Working in $dir" >&2
mkdir "$dir/dist" "$dir/submit"
gh release download "$TAG" --repo "$REPO" --dir "$dir/dist"
(cd "$dir/dist" && shasum -a 256 --check --strict SHA256SUMS) >&2

for target in $TARGETS; do
  mkdir "$dir/$target"
  tar -xzf "$dir/dist/verifactu-$target.tar.gz" -C "$dir/$target" verifactu LICENSE OFL.txt
  codesign --force --sign "$identity" --identifier "$IDENTIFIER" --options runtime --timestamp "$dir/$target/verifactu"
  cp "$dir/$target/verifactu" "$dir/submit/verifactu-$target"
done

ditto -c -k "$dir/submit" "$dir/verifactu.zip"
asc notarization submit --file "$dir/verifactu.zip" --wait --output json >"$dir/answer.json"
status=$(jq -r '.data.attributes.status // .status // empty' "$dir/answer.json")
[ "$status" = Accepted ] || fail "Apple did not accept it: $(cat "$dir/answer.json")"

for target in $TARGETS; do
  # A bare program cannot carry the ticket: macOS asks Apple for it, and so does this check.
  codesign --verify --strict --check-notarization --test-requirement="=notarized and certificate leaf[subject.OU] = \"$TEAM\"" \
    "$dir/$target/verifactu" || fail "the program for $target is not notarized"
  COPYFILE_DISABLE=1 tar --no-xattrs --uid 0 --gid 0 --uname root --gname root \
    -czf "$dir/dist/verifactu-$target.tar.gz" -C "$dir/$target" verifactu LICENSE OFL.txt
done

(cd "$dir/dist" && shasum -a 256 verifactu-* >SHA256SUMS)
[ -z "${2:-}" ] || { echo "Not uploaded: $dir/dist" >&2; exit 0; }
gh release upload "$TAG" --repo "$REPO" --clobber "$dir"/dist/verifactu-*-apple-darwin.tar.gz "$dir/dist/SHA256SUMS"
gh release edit "$TAG" --repo "$REPO" --draft=false
