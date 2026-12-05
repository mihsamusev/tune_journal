#!/bin/sh
# Installs tune_journal on a Mac with Apple Silicon, or updates it: the latest release replaces the
# app where it is (/Applications, or ~/Applications). Your journal, settings and notes are elsewhere
# and are not touched. Run it with:
#
#   curl -fsSL https://github.com/mihsamusev/tune_journal/releases/latest/download/install.sh | sh
set -eu

repo=mihsamusev/tune_journal
asset=tune_journal-macos-arm64.zip
name=tune_journal.app

fail() {
  echo "tune_journal: $*" >&2
  exit 1
}

[ "$(uname -s)" = Darwin ] || fail "it runs on macOS only."
[ "$(uname -m)" = arm64 ] || fail "it needs a Mac with Apple Silicon."
if pgrep -xq tune_journal; then
  fail "quit tune_journal first, then run this again."
fi

# Where it is already installed, else /Applications if it can be written, else ~/Applications.
if [ -d "/Applications/$name" ]; then
  dest=/Applications
elif [ -d "$HOME/Applications/$name" ]; then
  dest="$HOME/Applications"
elif [ -w /Applications ]; then
  dest=/Applications
else
  dest="$HOME/Applications"
  mkdir -p "$dest"
fi
[ -w "$dest" ] || fail "cannot write to $dest."

version_of() {
  defaults read "$1/Contents/Info" CFBundleShortVersionString 2>/dev/null || echo "?"
}

tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
echo "Downloading the latest tune_journal…"
curl -fsSL "https://github.com/$repo/releases/latest/download/$asset" -o "$tmp/$asset" ||
  fail "the download failed."
ditto -x -k "$tmp/$asset" "$tmp"
[ -d "$tmp/$name" ] || fail "the download holds no $name."
new=$(version_of "$tmp/$name")

# Next to the old app first, so a failed download leaves the old one in place. The old app is then
# renamed aside, which happens fully or not at all, so a failure never leaves half an app.
rm -rf "$dest/.$name.new"
mv "$tmp/$name" "$dest/.$name.new"
if [ -d "$dest/$name" ]; then
  old=$(version_of "$dest/$name")
  rm -rf "$dest/.$name.old" 2>/dev/null || true
  if ! mv "$dest/$name" "$dest/.$name.old"; then
    rm -rf "$dest/.$name.new"
    fail "cannot replace $dest/$name; the old version is still installed."
  fi
  mv "$dest/.$name.new" "$dest/$name"
  rm -rf "$dest/.$name.old" 2>/dev/null ||
    echo "tune_journal: could not remove $dest/.$name.old; delete it by hand." >&2
  echo "Updated tune_journal $old to $new in $dest."
else
  mv "$dest/.$name.new" "$dest/$name"
  echo "Installed tune_journal $new in $dest."
fi
echo "Open it with: open -a tune_journal"
