#!/bin/sh
# Prépare une version publiable du firmware, sans rien publier :
#
#   tools/release.sh 0.1.0
#
# Vérifie que le dépôt est propre et que la version demandée est celle de
# firmware/Cargo.toml, construit le firmware, puis rassemble dans dist/minirust-VERSION/
# les deux images, les licences, NOTICE.md et les notes de version (docs/RELEASE.md), et en
# fait une archive .zip avec ses sommes SHA-256. La version de diagnostic (etapes/) n'en
# fait pas partie.
#
# Publier ensuite, après relecture : créer le tag vVERSION sur le commit construit, le pousser,
# puis créer la release GitHub avec l'archive (voir la fin de la sortie).
set -e
VERSION="$1"
[ -n "$VERSION" ] || { echo "usage : tools/release.sh VERSION (ex. 0.1.0)"; exit 1; }
cd "$(dirname "$0")/.."

CARGO_VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' firmware/Cargo.toml | head -1)
[ "$CARGO_VERSION" = "$VERSION" ] || { echo "firmware/Cargo.toml dit $CARGO_VERSION, pas $VERSION : abandon."; exit 1; }
[ -z "$(git status --porcelain)" ] || { echo "Le dépôt a des changements non commités : abandon."; exit 1; }
COMMIT=$(git rev-parse --short HEAD)

./firmware/build.sh

NAME="minirust-$VERSION"
OUT="dist/$NAME"
rm -rf "$OUT" "dist/$NAME.zip"
mkdir -p "$OUT/LICENSES/fonts"
cp firmware/HIFIRUST.IMG firmware/MINIRUST.IMG NOTICE.md "$OUT/"
sed -e "s/@VERSION@/$VERSION/g" -e "s/@COMMIT@/$COMMIT/g" docs/RELEASE.md > "$OUT/LISEZMOI-README.md"
cp LICENSE-MIT LICENSE-APACHE "$OUT/LICENSES/"
cp firmware/core1/helix/LICENSE.txt "$OUT/LICENSES/HELIX-LICENSE.txt"
cp firmware/core1/helix/RPSL.txt firmware/core1/helix/RCSL.txt "$OUT/LICENSES/"
cp -r firmware/fonts/LICENSES/fusion-pixel firmware/fonts/LICENSES/unifont "$OUT/LICENSES/fonts/"
(cd "$OUT" && sha256sum HIFIRUST.IMG MINIRUST.IMG > SHA256SUMS)
(cd dist && rm -f "$NAME.zip" && zip -q -r -X "$NAME.zip" "$NAME")
(cd dist && sha256sum "$NAME.zip" > "$NAME.zip.sha256")

echo
echo "Prêt : dist/$NAME.zip (commit $COMMIT)"
cat "$OUT/SHA256SUMS"
echo
echo "Pour publier, après relecture :"
echo "  git tag -a v$VERSION -m \"minirust $VERSION\" $COMMIT && git push origin v$VERSION"
echo "  gh release create v$VERSION dist/$NAME.zip dist/$NAME.zip.sha256 --title \"minirust $VERSION\" --notes-file $OUT/LISEZMOI-README.md --prerelease"
