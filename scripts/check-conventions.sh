#!/usr/bin/env bash
# Checks the docs/rust-guidelines.md rules that clippy can't express.
# Run by the Claude edit hook, the pre-commit hook and CI. Exit 1 on any violation.
# Pattern checks are deliberately simple; what they can't see is left to [review].
set -euo pipefail
cd "$(dirname "$0")/.."

MAIN_MAX_LINES=60     # S1: main.rs stays thin
MODULE_MAX_LINES=500  # S4: split big modules (test code included)

fail=0
report() { echo "$1"; fail=1; }

dirs=(); for d in src tests benches examples; do [[ -d $d ]] && dirs+=("$d"); done
files=$(find "${dirs[@]}" -name '*.rs' | sort)

# S1: thin binary
if [[ -f src/main.rs ]]; then
  n=$(wc -l < src/main.rs | tr -d ' ')
  (( n <= MAIN_MAX_LINES )) || report "src/main.rs: $n lines > $MAIN_MAX_LINES (S1: move logic into the library)"
fi

for f in $files; do
  # S4: module size
  n=$(wc -l < "$f" | tr -d ' ')
  (( n <= MODULE_MAX_LINES )) || report "$f: $n lines > $MODULE_MAX_LINES (S4: split the module)"

  # X8: the fn after #[test] must name a behaviour, not test_* / it_works / tN
  awk -v f="$f" '
    /#\[(tokio::)?test\]/ { want = 1; next }
    want && /fn [A-Za-z0-9_]+/ {
      match($0, /fn [A-Za-z0-9_]+/); name = substr($0, RSTART + 3, RLENGTH - 3)
      if (name ~ /^test_|^test$|^it_works$|^t[0-9]*$/) printf "%s:%d: test name `%s` (X8: name the behaviour)\n", f, NR, name
      want = 0
    }' "$f" | grep . && fail=1

  # X10: assert the value, not assert!(x.is_ok() / is_some() / is_err()), also with a message
  # or split over lines by rustfmt. Whole-file match so multi-line asserts are seen.
  perl -0777 -ne '
    while (/assert!\(\s*([^;]*?)\.(is_ok|is_some|is_err)\(\)\s*[,)]/g) {
      my $line = 1 + (substr($_, 0, $-[0]) =~ tr/\n//);
      print "'"$f"':$line: assert!(...$2()) (X10: assert the value, e.g. assert_eq!/assert_matches!)\n";
    }' "$f" | grep . && fail=1

  # E4: `_ = fallible();` discards a Result (clippy only catches `let _ =`). Not `_ =>`: that is a
  # match arm.
  grep -nE '^\s*_\s*=([^=>]|$)' "$f" | sed "s|^|$f:|; s|\$| (E4: handle or propagate the error)|" | grep . && fail=1

  # Y3: no commented-out code: a plain // comment that starts like a statement and ends like one
  grep -nE '^\s*//\s*(let |fn |use |pub |mod |impl |struct |enum |if |for |while |match |return |[A-Za-z_][A-Za-z0-9_.:]*\s*(\(|=[^=])).*[;{}]\s*$' "$f" \
    | sed "s|^|$f:|; s|\$| (Y3: delete commented-out code)|" | grep . && fail=1
done

exit $fail
