#!/bin/sh
# Build the anonymous TMLR submission from the paper sources:
#   submission.pdf      the manuscript in the TMLR style, without author or repository
#   supplementary.zip   code, data, results and the certification module of the runtime
set -e
cd "$(dirname "$0")"
OUT=build
python3 anonymize.py "$OUT"
# Date everything by the last commit of the sources, so that unchanged sources rebuild to
# the same files.
SOURCES="../main.tex ../experiments.tex ../appendix.tex ../numbers.tex ../refs.bib ../tables ../figures
  ../experiments ../results anonymize.py README_supplementary.md tmlr.sty tmlr.bst
  ../../crates/anp-core/src/graph/risk.rs ../../examples/certify"
SOURCE_DATE_EPOCH=$(git log -1 --format=%ct -- $SOURCES 2>/dev/null || true)
: "${SOURCE_DATE_EPOCH:=$(date +%s)}"
export SOURCE_DATE_EPOCH FORCE_SOURCE_DATE=1
(
  cd "$OUT/manuscript"
  pdflatex -interaction=nonstopmode main.tex > /dev/null
  bibtex main > /dev/null
  pdflatex -interaction=nonstopmode main.tex > /dev/null
  pdflatex -interaction=nonstopmode main.tex > /dev/null
  pdflatex -interaction=nonstopmode main.tex > build.log
  grep -E "^!|undefined" build.log && { echo "LaTeX reported problems, see $OUT/manuscript/build.log"; exit 1; }
  exit 0
)
cp "$OUT/manuscript/main.pdf" submission.pdf
# The PDF must not name the author either (text or metadata).
if pdftotext submission.pdf - 2>/dev/null | grep -Eiq "yujin|dbwls|github\.com/|independent researcher"; then
  echo "identifying text in submission.pdf"; exit 1
fi
if pdfinfo submission.pdf | grep -Eiq "^(Author|Title|Subject|Keywords):.*[A-Za-z]"; then
  echo "identifying metadata in submission.pdf"; exit 1
fi
rm -f supplementary.zip
(
  cd "$OUT/supplementary"
  find . -exec touch -d "@$SOURCE_DATE_EPOCH" {} +
  find . -type f | LC_ALL=C sort | zip -X -q ../../supplementary.zip -@
)
echo "built submission.pdf ($(grep -o 'Output written on main.pdf ([0-9]* pages' "$OUT/manuscript/build.log" | grep -o '[0-9]* pages')) and supplementary.zip ($(du -h supplementary.zip | cut -f1))"
