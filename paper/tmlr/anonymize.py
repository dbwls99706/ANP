"""Derive the anonymous TMLR submission from the paper sources.

Writes the TMLR-format manuscript sources and the supplementary material into an output
directory. The paper itself is edited only in ../main.tex, ../experiments.tex and
../appendix.tex; this script changes the layout and removes what identifies the author.
"""
import os
import re
import shutil
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
PAPER = os.path.dirname(HERE)
REPO = os.path.dirname(PAPER)

# Anything matching this must not appear in what is submitted.
IDENTIFYING = re.compile(r"yujin|hong\b|dbwls|\banp\b|anp[-_]|\\anp|github\.com/|independent researcher",
                         re.IGNORECASE)


def swap(text, old, new, count=1):
    if text.count(old) != count:
        raise SystemExit(f"expected {count} occurrence(s) of {old!r}, found {text.count(old)}")
    return text.replace(old, new)


def manuscript(out):
    s = open(os.path.join(PAPER, "main.tex")).read()
    # Layout: the journal style sets the page, the fonts and author-year citations.
    s = swap(s, "\\documentclass[11pt]{article}\n", "\\documentclass[10pt]{article}\n\\usepackage{tmlr}\n")
    for line in ("\\usepackage[margin=1in]{geometry}\n", "\\usepackage[T1]{fontenc}\n",
                 "\\usepackage{mathptmx}\n", "\\renewcommand{\\ttdefault}{lmtt}\n",
                 "\\usepackage[numbers,sort&compress]{natbib}\n", "\\newcommand{\\anp}{\\textsc{anp}}\n",
                 "\\newcommand{\\authorname}{Yujin Hong}\n", "\\date{}\n"):
        s = swap(s, line, "")
    s = swap(s, "\\author{\\authorname\\\\ Independent Researcher}\n",
             "\\author{\\name Anonymous \\\\ \\addr Anonymous}\n")
    s = swap(s, "\\bibliographystyle{plainnat}", "\\bibliographystyle{tmlr}")
    # The runtime is public under the author's account: describe it without naming it.
    s = swap(s, "The methods are implemented in \\anp, an\nopen-source graph workflow runtime,",
             "The methods are implemented in an\nopen-source graph workflow runtime,")
    s = swap(s, "We implemented the certificate in \\anp, a runtime that executes",
             "We implemented the certificate in an open-source runtime, not named here to keep the\n"
             "submission anonymous, that executes")
    s = swap(s, "The command \\texttt{anp certify} turns", "The command \\texttt{certify} turns")
    s = swap(s, "\\texttt{anp verify -{}-risk}", "\\texttt{verify -{}-risk}")
    s = swap(s, "\\texttt{anp certify -{}-fresh}", "\\texttt{certify -{}-fresh}")
    s = swap(s, "The experiment code, the exported traces of one workflow and the\n"
                "runtime implementation are available at \\url{https://github.com/dbwls99706/ANP}, under\n"
                "\\texttt{paper/} and \\texttt{examples/certify/}. One script",
             "The experiment code, the exported traces of one workflow and the\n"
             "certification module of the runtime are in the supplementary material; the repository\n"
             "will be linked once the paper is no longer under anonymous review. One script")
    open(os.path.join(out, "main.tex"), "w").write(s)
    for name in ("experiments.tex", "appendix.tex", "numbers.tex", "refs.bib"):
        shutil.copy(os.path.join(PAPER, name), out)
    for name in ("tables", "figures"):
        shutil.copytree(os.path.join(PAPER, name), os.path.join(out, name))
    for name in ("tmlr.sty", "tmlr.bst"):
        shutil.copy(os.path.join(HERE, name), out)


def tracked(path):
    """Files under a repository path that are committed (caches and build files are not)."""
    names = subprocess.run(["git", "ls-files", path], cwd=REPO, capture_output=True, text=True,
                           check=True).stdout.split()
    return [n for n in names if os.path.isfile(os.path.join(REPO, n))]


def supplementary(out):
    # Code, stored model answers and agent runs, raw results and the generated tables.
    skip = ("paper/experiments/export_example.py",)   # writes files for the runtime's own tests
    for path in ("paper/experiments", "paper/results", "paper/tables", "paper/figures", "paper/numbers.tex"):
        for name in tracked(path):
            if name in skip:
                continue
            dest = os.path.join(out, os.path.relpath(name, "paper"))
            os.makedirs(os.path.dirname(dest), exist_ok=True)
            shutil.copy(os.path.join(REPO, name), dest)
    for name in os.listdir(os.path.join(out, "experiments")):
        if name.endswith(".py"):
            p = os.path.join(out, "experiments", name)
            open(p, "w").write(open(p).read().replace("ANP_CACHE", "RISKCERT_CACHE"))
    # The runtime: its certification module and the traces its tests check against.
    rt = os.path.join(out, "runtime")
    os.makedirs(os.path.join(rt, "example"))
    src = open(os.path.join(REPO, "crates/anp-core/src/graph/risk.rs")).read()
    src = src.replace("AnpGraph", "Graph").replace(".anp.json", ".graph.json")
    open(os.path.join(rt, "risk.rs"), "w").write(src)
    for name in os.listdir(os.path.join(REPO, "examples/certify")):
        text = open(os.path.join(REPO, "examples/certify", name)).read()
        text = text.replace("`anp certify`", "the certify command")
        open(os.path.join(rt, "example", name.replace(".anp.json", ".graph.json")), "w").write(text)
    shutil.copy(os.path.join(HERE, "README_supplementary.md"), os.path.join(out, "README.md"))


def check(root):
    """Fail if a text file under root still names the author, the runtime or the repository."""
    bad = []
    for folder, _, names in os.walk(root):
        for name in names:
            p = os.path.join(folder, name)
            if name in ("tmlr.sty", "tmlr.bst") or not name.endswith(
                    (".tex", ".bib", ".bbl", ".py", ".sh", ".md", ".json", ".jsonl", ".rs", ".txt")):
                continue
            for i, line in enumerate(open(p, errors="replace"), 1):
                m = IDENTIFYING.search(line)
                if m:
                    bad.append(f"{os.path.relpath(p, root)}:{i}: {m.group(0)}")
    if bad:
        raise SystemExit("identifying text left:\n" + "\n".join(bad[:40]))


if __name__ == "__main__":
    out = sys.argv[1]
    shutil.rmtree(out, ignore_errors=True)
    os.makedirs(os.path.join(out, "manuscript"))
    os.makedirs(os.path.join(out, "supplementary"))
    manuscript(os.path.join(out, "manuscript"))
    supplementary(os.path.join(out, "supplementary"))
    check(out)
