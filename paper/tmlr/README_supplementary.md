# Supplementary material

Code, data and raw results for "Risk Certificates That Survive Edits: Separable,
Route-Indexed Calibration for Decision Workflows". Everything here is anonymous.

## Contents

- `experiments/` — the experiment code.
  - `riskcert.py` — the method (charging rules, certificate, knapsack, edit-local
    recertification) and the baselines.
  - `prep_data.py` — datasets and node models for the CLINC150 and MASSIVE workflows.
  - `llm_nodes.py` — the same workflow answered by a hosted language model.
  - `kg_agent.py` — the knowledge-graph agent on WebQSP and CWQ.
  - `run_experiments.py`, `make_figures.py` — every experiment, table, figure and number.
  - `check_theorems.py` — the two guarantees checked for every threshold assignment on the
    grid at once.
  - `test_claims.py` — the lemma and the propositions checked exactly on random workflows.
  - `data/` — the answers of the hosted language models and the runs of the agents, so these
    experiments run without calling a model.
- `results/` — raw results of every experiment, as reported in the paper.
- `numbers.tex`, `tables/`, `figures/` — the numbers, tables and figures of the paper,
  generated from `results/` by `make_figures.py`.
- `runtime/` — the certification module of the workflow runtime described in the section
  "A static check" (`risk.rs`, with its unit tests) and the real workflow, traces and
  reference numbers its tests check against (`example/`). The rest of the runtime is public
  and is left out to keep the submission anonymous, so this file does not compile on its own.

## Reproduce

```bash
python3 -m venv venv && ./venv/bin/pip install numpy scipy scikit-learn pandas matplotlib \
    datasets huggingface_hub sentence-transformers httpx
PYTHON=./venv/bin/python experiments/run_all.sh     # under three hours on 4 CPU cores
```

The script downloads CLINC150, MASSIVE and the sentence-embedding models from the Hugging
Face Hub on first use, reruns every experiment and rewrites `results/`, `numbers.tex`,
`tables/` and `figures/`. The runs are seeded; the files it writes are the ones shipped here.

The language-model tables and the agent runs in `experiments/data/` are enough to rerun those
experiments. Regenerating them calls a hosted model and needs an API key in `OPENAI_API_KEY`:

```bash
./venv/bin/python experiments/llm_nodes.py            # zero-shot, about 24,000 requests
./venv/bin/python experiments/llm_nodes.py --shots    # with in-context examples
./venv/bin/python experiments/kg_agent.py webqsp --source DIR \
    --edit answer=answer:gpt-5.4-mini --edit late=rel3:gpt-5.4-mini
./venv/bin/python experiments/kg_agent.py cwq --source DIR \
    --edit answer=answer:gpt-5.4-mini --edit late=rel4:gpt-5.4-mini
```

`DIR` holds the question subgraphs released with RoG (`rmanluo/RoG-webqsp`, all splits, and
`rmanluo/RoG-cwq`, validation and test, on the Hugging Face Hub), saved as
`webqsp_{train,val,test}*.parquet` and `cwq_{val,test}*.parquet`. Answers are cached by
prompt, so an interrupted run resumes.
