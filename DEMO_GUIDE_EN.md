# ANP Demo Guide — Complete Step-by-Step

This guide walks you through every ANP demo from start to finish. No prior knowledge required.

---

## 0. Prerequisites

### Required: Install Rust

```bash
# Install Rust (takes ~1 minute)
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh

# Load environment
source $HOME/.cargo/env

# Verify
rustc --version   # prints a version number
cargo --version
```

> If Rust is already installed, bring it to the latest stable version with `rustup update`.

### Required: Clone & Install

```bash
# 1. Clone
git clone https://github.com/dbwls99706/ANP.git
cd ANP

# 2. Install the anp command (the first build takes a few minutes)
cargo install --path crates/anp-cli

# On success the last line reads:
#   Installed package `anp-cli v0.1.0 (...)` (executable `anp`)

# 3. Check
anp --version   # anp 0.1.0
```

The `anp` command now works everywhere. Run every demo below **from inside the ANP folder** (the example paths are relative to it).

> To run without installing, use `cargo run -p anp-cli --` in place of `anp`.
> Example: `cargo run -p anp-cli -- run examples/hello.anp.json`

### Optional: API Key (for AI demos)

The example graphs of the AI demos (chatbot, smart API, agent) use OpenAI:

```bash
export OPENAI_API_KEY=sk-xxxxxxxxxxxxxxxxxxxxxxxx
```

To run them with Anthropic, set `export ANTHROPIC_API_KEY=sk-ant-...` and, in the `llm_call` / `tool_router` nodes of the example graph, change `"provider"` to `"anthropic"` and `"model"` to a Claude model name. The commands that generate and edit graphs (`anp prompt`, `anp edit`) use whichever key is set.

> Demos 1-4, 8 and 9 work perfectly **without any API key**.

### Reading the output

Every log line starts with a timestamp such as `2026-01-01T00:00:00.000000Z`, and `run_id` and `elapsed_ms` differ from run to run. The expected outputs below leave the timestamp out.

---

## Demo 1: Hello World (No API key needed)

**What it does:** Reads a file and prints it. The simplest possible graph.

**Graph:**
```
file_read → console
```

### Run

```bash
anp run examples/hello.anp.json
```

### Expected Output

```
 INFO starting ANP engine name=Hello ANP
 INFO execution plan created stages=2 entry_nodes=["source"]
 INFO starting batch execution run_id=...
Hello, ANP!
 INFO batch execution completed run_id=... elapsed_ms=0 nodes_executed=2 nodes_failed=0
 INFO ANP engine finished
```

### Key Takeaways
- `nodes_executed=2` — two nodes ran: file_read (source) + console (sink)
- `nodes_failed=0` — zero errors
- `elapsed_ms=0` — about a millisecond
- **Zero lines of source code.** Just a JSON graph.

---

## Demo 2: Data Pipeline — Read, Transform, Filter, Format (No API key)

**What it does:** Reads JSON data, extracts fields, filters by condition, formats with a template, and prints.

**Graph:**
```
file_read → transform → filter (score >= 80) → template → console
```

### Run

```bash
anp run examples/data_pipeline.anp.json
```

### Expected Output

```
 INFO starting ANP engine name=AI Data Pipeline
 INFO execution plan created stages=5 entry_nodes=["source"]
 INFO starting batch execution run_id=...
[pipeline] Top performer: Alice (Engineering) — Score: 95
[pipeline] Top performer: Charlie (Design) — Score: 88
[pipeline] Top performer: Eve (Engineering) — Score: 91
 INFO batch execution completed run_id=... elapsed_ms=0 nodes_executed=5 nodes_failed=0
 INFO ANP engine finished
```

### Key Takeaways
- 5 employees in → filter keeps only score >= 80 → 3 out
- `{{name}}`, `{{department}}`, `{{score}}` placeholders are resolved automatically
- Bob (72) and Diana (64) are filtered out
- 5-stage pipeline executed in under 1ms

### Source Data (for reference)

```bash
cat examples/sample_data.json
```

```json
[
  { "name": "Alice", "email": "alice@example.com", "score": 95, "department": "Engineering" },
  { "name": "Bob", "email": "bob@example.com", "score": 72, "department": "Marketing" },
  { "name": "Charlie", "email": "charlie@example.com", "score": 88, "department": "Design" },
  { "name": "Diana", "email": "diana@example.com", "score": 64, "department": "Sales" },
  { "name": "Eve", "email": "eve@example.com", "score": 91, "department": "Engineering" }
]
```

---

## Demo 3: Nested Field Extraction Pipeline (No API key)

**What it does:** Extracts nested fields via dot-path notation and filters by condition.

**Graph:**
```
file_read → transform (extract address.city) → filter (age >= 20) → console
```

### Run

```bash
anp run examples/pipeline.anp.json
```

### Expected Output

```
 INFO starting ANP engine name=Data Pipeline
 INFO execution plan created stages=4 entry_nodes=["reader"]
 INFO starting batch execution run_id=...
[result] [
  {
    "age": 25,
    "city": "Seoul",
    "name": "Alice"
  },
  {
    "age": 30,
    "city": "Incheon",
    "name": "Charlie"
  }
]
 INFO batch execution completed run_id=... elapsed_ms=0 nodes_executed=4 nodes_failed=0
 INFO ANP engine finished
```

### Key Takeaways
- Input: `{"address": {"city": "Seoul"}}` → transform extracts `address.city` into `city` via **dot-path**
- 4 people in → age >= 20 filter → Alice (25) and Charlie (30) pass; Bob (17) and Diana (19) excluded

---

## Demo 4: REST API Server — HTTP + In-Memory DB (No API key)

**What it does:** A full REST API with CRUD operations. No code — just a graph.

**Graph:**
```
http_server(:3000) → database (in-memory) → console
```

### Run — Two terminals needed!

**Terminal 1: Start the server**

```bash
anp run examples/simple_api.anp.json
```

Output:
```
 INFO starting ANP engine name=Simple REST API
 INFO execution plan created stages=3 entry_nodes=["server"]
 INFO starting service mode execution
 INFO starting service node node_id=server
 INFO HTTP server listening port=3000
 INFO all service nodes started, waiting for shutdown signal...
```

The server is now running. **Leave this terminal open.**

**Terminal 2: Send API requests**

Open a new terminal and run these commands one by one:

```bash
# 1. List users (pre-populated with 2 users)
curl http://localhost:3000/users
# Output: {"count":2,"keys":["user:1","user:2"],"op":"list"}

# 2. Create a new user
curl -X POST http://localhost:3000/users \
  -H "Content-Type: application/json" \
  -d '{"op": "set", "key": "user:3", "value": {"name": "Charlie", "age": 35}}'
# Output: {"key":"user:3","op":"set","success":true}

# 3. Read the user back
curl -X POST http://localhost:3000/users \
  -H "Content-Type: application/json" \
  -d '{"op": "get", "key": "user:3"}'
# Output: {"found":true,"key":"user:3","op":"get","value":{"age":35,"name":"Charlie"}}

# 4. List all keys
curl -X POST http://localhost:3000/users \
  -H "Content-Type: application/json" \
  -d '{"op": "list"}'
# Output: {"count":3,"keys":["user:1","user:2","user:3"],"op":"list"}

# 5. Delete a user
curl -X POST http://localhost:3000/users \
  -H "Content-Type: application/json" \
  -d '{"op": "delete", "key": "user:3"}'
# Output: {"existed":true,"key":"user:3","op":"delete"}

# 6. A route that is not wired to any node
curl http://localhost:3000/health
# Output: null  (the health route leads nowhere in this graph, so there is no result)
```

> JSON keys are printed in alphabetical order.

**Stop server:** `Ctrl+C` in Terminal 1

### Key Takeaways
- **Service mode**: http_server runs as a long-lived event loop
- Full CRUD REST API with zero lines of code
- Initial data (`user:1`, `user:2`) is defined in the database node's config
- Every request prints its result in Terminal 1 with the `[api]` prefix
- The data lives in memory only: stop the server and your changes are gone

---

## Demo 5: AI Chatbot — LLM-Powered HTTP Chat (API key required!)

**What it does:** An HTTP endpoint answered by an LLM (gpt-4o-mini).

**Graph:**
```
http_server(:3000) → template → llm_call(gpt-4o-mini) → console
```

### Prerequisites

```bash
# Check that the API key is set
echo $OPENAI_API_KEY
# Should print sk-... If it is empty:
export OPENAI_API_KEY=sk-your-key-here
```

### Run — Two terminals needed!

**Terminal 1: Start the server**

```bash
anp run examples/ai_chatbot.anp.json
```

Output:
```
 INFO starting ANP engine name=AI Chatbot
 INFO execution plan created stages=4 entry_nodes=["server"]
 INFO starting service mode execution
 INFO starting service node node_id=server
 INFO HTTP server listening port=3000
 INFO all service nodes started, waiting for shutdown signal...
```

**Terminal 2: Talk to the chatbot**

```bash
# Question 1
curl -X POST http://localhost:3000/chat \
  -H "Content-Type: application/json" \
  -d '{"message": "What is AI Native Programming?"}'
# Shape of the output (the answer differs every time):
# {"model":"gpt-4o-mini","response":"AI Native Programming refers to ...","usage":{...}}

# Question 2
curl -X POST http://localhost:3000/chat \
  -H "Content-Type: application/json" \
  -d '{"message": "Explain quantum computing in simple terms"}'

# Question 3 (other languages work too)
curl -X POST http://localhost:3000/chat \
  -H "Content-Type: application/json" \
  -d '{"message": "프로그래밍이란 무엇인가요?"}'
# "response" holds an answer in Korean
```

> To see the answer alone, append `| python3 -c "import sys,json; print(json.load(sys.stdin)['response'])"`.

**Stop server:** `Ctrl+C`

### Key Takeaways
- The `template` node extracts `{{message}}` and passes it to the LLM
- The `llm_call` node calls the OpenAI API; the answer is in `response`, token counts in `usage`
- **"AI calling AI"** — an AI-generated graph that calls an AI
- System prompt: "You are a helpful, concise assistant. Answer in 2-3 sentences max."

---

## Demo 6: Smart API — REST Endpoints + AI Analysis (API key required!)

**What it does:** An ordinary REST API with an AI analysis endpoint next to it.

**Graph:**
```
http_server(:3000) ─┬─ /items (POST) ──→ database → console
                    ├─ /items (GET)  ──→ database → console
                    └─ /analyze (POST) ──→ llm_call → console
```

### Run — Two terminals needed!

**Terminal 1:**

```bash
anp run examples/smart_api.anp.json
```

**Terminal 2:**

```bash
# 1. Store an item
curl -X POST http://localhost:3000/items \
  -H "Content-Type: application/json" \
  -d '{"op": "set", "key": "item:1", "value": {"name": "Laptop", "price": 999}}'
# Output: {"key":"item:1","op":"set","success":true}

# 2. List items
curl http://localhost:3000/items
# Output: {"count":1,"keys":["item:1"],"op":"list"}

# 3. Ask for an AI analysis (the point of this demo)
curl -X POST http://localhost:3000/analyze \
  -H "Content-Type: application/json" \
  -d '{"prompt": "Analyze this customer feedback: Great product but shipping was slow"}'
# Shape of the output: {"model":"gpt-4o-mini","response":"{\n  \"sentiment\": \"mixed\", ...}","usage":{...}}
# "response" holds a JSON document with sentiment / category / summary

# 4. Other languages work too
curl -X POST http://localhost:3000/analyze \
  -H "Content-Type: application/json" \
  -d '{"prompt": "이 리뷰를 분석해줘: 맛은 좋은데 배달이 너무 느렸어요"}'
```

**Stop server:** `Ctrl+C`

### Key Takeaways
- Plain CRUD and AI analysis live in the same server
- `/items` is routed to the database node, `/analyze` to the llm_call node
- Routing is set by `output_port` in the http_server config

---

## Demo 7: Autonomous AI Agent — LLM Picks Its Own Tools (API key required!)

**This is the killer demo.**

**What it does:** Given a question, the AI decides **on its own** which tool to use: search, calculate or respond.

**Graph:**
```
http_server → memory → tool_router ─┬─ search → llm_call(search) → console
                                     ├─ calculate → llm_call(calc) → console
                                     └─ respond → llm_call(chat) → console
```

### Run — Two terminals needed!

**Terminal 1:** start with detailed logs, so that the tool the AI picks is visible.

```bash
RUST_LOG=info,anp_core=debug anp run examples/ai_agent.anp.json
```

Output:
```
 INFO starting ANP engine name=Autonomous AI Agent
 INFO execution plan created stages=5 entry_nodes=["server"]
 INFO starting service mode execution
 INFO starting service node node_id=server
 INFO HTTP server listening port=3000
 INFO all service nodes started, waiting for shutdown signal...
```

**Terminal 2: Ask the agent different kinds of questions**

```bash
# Question 1: math → the AI picks "calculate"
curl -X POST http://localhost:3000/agent \
  -H "Content-Type: application/json" \
  -d '{"prompt": "What is the square root of 144?"}'
# "response" holds the answer 12 with the working

# Question 2: small talk → the AI picks "respond"
curl -X POST http://localhost:3000/agent \
  -H "Content-Type: application/json" \
  -d '{"prompt": "Tell me a joke"}'

# Question 3: a fact → the AI picks "search"
curl -X POST http://localhost:3000/agent \
  -H "Content-Type: application/json" \
  -d '{"prompt": "What is the capital of France?"}'
# "response": "The capital of France is Paris."

# Question 4: does it remember? "its" is never spelled out
curl -X POST http://localhost:3000/agent \
  -H "Content-Type: application/json" \
  -d '{"prompt": "And what is its population?"}'
# Answers with the population of Paris, because the memory node passed the earlier question on

# Question 5: other languages work too
curl -X POST http://localhost:3000/agent \
  -H "Content-Type: application/json" \
  -d '{"prompt": "대한민국의 수도는 어디인가요?"}'
# "response": "대한민국의 수도는 서울입니다."
```

What **Terminal 1** prints for question 1 (the highlight of the demo):

```
DEBUG pipeline trigger fired run_id=... source=server port=agent
DEBUG executing node node_id=memory node_type=memory
DEBUG executing node node_id=router node_type=tool_router
DEBUG tool_router: LLM chose tool 'calculate' node_id=router
DEBUG skipped: no upstream branch delivered data node_id=search_handler
DEBUG executing node node_id=calc_handler node_type=llm_call
DEBUG skipped: no upstream branch delivered data node_id=chat_handler
DEBUG LLM call to openai model=gpt-4o-mini node_id=calc_handler
DEBUG executing node node_id=log node_type=console
[agent] { ... }
DEBUG trigger pipeline completed run_id=... elapsed_ms=1995
```

**Stop server:** `Ctrl+C`

### Key Takeaways
- **No if/else. No routing code.** The AI decides
- The `tool_router` node asks the LLM which tool fits the question → `LLM chose tool '...'` in the log
- Data flows only to the output port of the chosen tool; the other two branches are `skipped`
- The `memory` node remembers the questions so far and passes them on as `history` (20 at most, cleared when the server stops)
- One question costs two LLM calls (one to pick the tool, one to answer)

---

## Demo 8: Hand Over When Unsure — the decision node (No API key)

**What it does:** The AI decides, but **hands the case to a human when it is not confident enough**. A support ticket goes to refunds, support or sales, and to a human review queue when it is ambiguous.

**Graph:**
```
file_read → decision(threshold 0.7) ─┬─ refund    → [refund]
                                      ├─ support   → [support]
                                      ├─ sales     → [sales]
                                      └─ uncertain → [human review]
```

This example scores the choices with keyword rules (`"provider": "rules"`), so it needs no API key.

### Run 1 — a clear ticket

```bash
cat examples/triage_ticket.txt
# The app shows an error every time I log in and the export button is broken.

anp run examples/support_triage.anp.json
```

Output (INFO log lines left out):
```
[support] {
  "_decision": {
    "choice": "support",
    "confidence": 1.0,
    "decided": true,
    "probabilities": {
      "refund": 0.0,
      "sales": 0.0,
      "support": 1.0
    },
    "provider": "rules",
    "question": "What does the customer need?",
    "threshold": 0.7
  },
  "value": "The app shows an error every time I log in and the export button is broken.\n"
}
```

Confidence 1.0 ≥ threshold 0.7 → the ticket went to the `support` queue.

### Run 2 — an ambiguous ticket

```bash
echo "I was charged twice and the app shows an error." > examples/triage_ticket.txt
anp run examples/support_triage.anp.json
```

Output (INFO log lines left out):
```
[human review] {
  "_decision": {
    "choice": "refund",
    "confidence": 0.5,
    "decided": false,
    "probabilities": {
      "refund": 0.5,
      "sales": 0.0,
      "support": 0.5
    },
    ...
```

Refund and support are tied (0.5 < 0.7) → the node **did not decide** and handed the ticket to a human.

```bash
# Restore the example file
git checkout examples/triage_ticket.txt
```

### Run 3 — what if the way to a human is missing?

```bash
anp verify examples/support_triage.anp.json
```

Output:
```
╔═══════════════════════════════════════════════════════════════╗
║  ANP Graph Verification Report                                ║
║  Graph: Support Triage                                        ║
╠═══════════════════════════════════════════════════════════════╣
║  ✓ PASS Reachability     All 6 nodes reachable                ║
║  ✓ PASS Completeness     All outputs connected                ║
║  ✓ PASS Determinism      No ambiguous data flow               ║
║  ✓ PASS Port Coverage    All declared output ports connected  ║
║  ✓ PASS Termination      All paths reach sinks                ║
║  ✓ PASS Decision Paths   All decision outcomes handled        ║
╠═══════════════════════════════════════════════════════════════╣
║  Metrics                                                      ║
║    Nodes: 6  Edges: 5  Depth: 3                               ║
║    Parallelism: 0.67  Branching: 0.83                         ║
║    AI: yes                                                    ║
╠═══════════════════════════════════════════════════════════════╣
║  VERIFIED ✓  Graph is provably correct                        ║
╚═══════════════════════════════════════════════════════════════╝
```

The `Decision Paths` check fails a graph whose `uncertain` port leads nowhere, **before it ever runs**.

### Key Takeaways
- A `decision` node gives a probability to every choice and takes the port of the best one only when it reaches `threshold`
- Below that, the input leaves through `uncertain` → human review. A branch that can say "I don't know"
- Change `provider` to `openai` (token probabilities) or `anthropic` and the same graph decides with an LLM
- `_decision` in the result records the choice, the confidence and the probabilities for later audits

---

## Demo 9: Certify the Error Rate — "at most 5% wrong and unescalated" (No API key)

**What it does:** The threshold 0.7 was a guess. `anp certify` takes runs labelled with the right answer and finds **thresholds for which the rate of runs that are wrong and were not handed to a human is provably below a target**. A real workflow of 12 decision nodes (CLINC150 intent classification) with 3,000 labelled runs is in `examples/certify/`.

### Step 1 — issue a certificate from labelled runs

```bash
anp certify examples/certify/workflow.anp.json \
    --traces examples/certify/traces.jsonl --out cert.json
```

Output:
```
Certified 12 decision node(s) in 3 module(s) from 3000 runs.
Certificate written to cert.json
```

### Step 2 — choose thresholds for a 5% error target

```bash
anp certify examples/certify/workflow.anp.json --cert cert.json \
    --epsilon 0.05 --apply tuned.anp.json
```

Output:
```
Thresholds for a target error rate of 0.05:
  module                                   threshold     errors charged
  scope                                    0.850         57
  domain                                   0.700         12
  intent_auto_and_commute (+9 more)        0.750         27
  certified error rate <= 0.0484 with probability >= 0.900
  estimated human review rate: 37.2%
Graph with these thresholds written to tuned.anp.json
```

How to read it: with these thresholds at most 4.84% of runs are wrong and unescalated (with 90% confidence), and about 37% of requests go to a human.

### Step 3 — check a graph against the certificate

```bash
anp verify tuned.anp.json --risk cert.json --epsilon 0.05
# Last line: ✓ PASS Risk: certified error rate <= 0.0484 (target 0.0500, probability >= 0.900)

# The original graph, before tuning, fails
anp verify examples/certify/workflow.anp.json --risk cert.json --epsilon 0.05
# Last line: ✗ FAIL Risk: certified error rate <= 0.0631 (target 0.0500, probability >= 0.900)
# Error: verification failed
```

### Step 4 — after editing a node, relabel only the runs that pass through it

`workflow_edited.anp.json` is the same graph with a different model in the `intent_banking` node. Checked against the old certificate, it is reported as stale.

```bash
anp verify examples/certify/workflow_edited.anp.json --risk cert.json --epsilon 0.05
# Last line: ✗ FAIL Risk: certificate is stale for: intent_banking — recertify the traffic through them
```

Label 300 fresh runs through that node and update the certificate.

```bash
anp certify examples/certify/workflow_edited.anp.json --cert cert.json \
    --fresh examples/certify/fresh_intent_banking.jsonl --edited intent_banking \
    --out cert_edited.json --epsilon 0.05 --apply tuned_edited.anp.json
```

Output:
```
Recertified after editing intent_banking: kept 2744 earlier runs, added 300 fresh runs.
Certificate written to cert_edited.json
Thresholds for a target error rate of 0.05:
  module                                   threshold     errors charged
  scope                                    0.950         26
  domain                                   0.600         29
  intent_auto_and_commute (+9 more)        0.700         30
  certified error rate <= 0.0498 with probability >= 0.800
  estimated human review rate: 43.8%
Graph with these thresholds written to tuned_edited.anp.json
```

```bash
anp verify tuned_edited.anp.json --risk cert_edited.json --epsilon 0.05
# Last line: ✓ PASS Risk: certified error rate <= 0.0498 (target 0.0500, probability >= 0.800)

# Remove the files made in this demo
rm cert.json cert_edited.json tuned.anp.json tuned_edited.anp.json
```

### Key Takeaways
- One certificate holds for **every threshold setting at once** → change the target from 5% to 3% and only step 2 is repeated (no recalibration)
- After an edit, the 2,744 runs that avoid the edited node are reused → labelling is paid only for the part that changed
- Each piece of added evidence spends some confidence (0.900 → 0.800)
- Put `anp verify --risk` in CI to stop a graph with lowered thresholds or a changed node from shipping without recertification
- Trace format: one run per line, `{"steps": [{"node": "scope", "confidence": 0.51, "correct": true}, ...]}`
- When only the result of a run can be judged (an agent, for instance), leave `correct` out and add `"failed": true` to a failed run → the default `--rule min` works as is
- Editing a processing node in front of a decision (a transform, say) marks that decision stale too, because it changes what the decision receives
- The theory and the experiments behind the method are in [`paper/`](paper/README.md)

---

## Bonus: CLI Utility Commands (No API key)

### Validate a Graph

Check a graph without running it:

```bash
anp validate examples/ai_agent.anp.json
```

Output:
```
Graph 'Autonomous AI Agent' is valid.
```

### Graph Info

A summary of the nodes and edges:

```bash
anp info examples/data_pipeline.anp.json
```

Output:
```
ANP Graph: AI Data Pipeline
Description: Reads data, fetches external API, enriches with AI, filters, and outputs — a complete ETL pipeline as a graph.
Version: 0.1
Nodes: 5
Edges: 4

Nodes:
  [source] source (type: file_read)
  [processor] parse (type: transform)
  [processor] high_score_filter (type: filter)
  [processor] format_report (type: template)
  [sink] output (type: console)

Edges:
  e1 source.default -> parse.default
  e2 parse.default -> high_score_filter.default
  e3 high_score_filter.default -> format_report.default
  e4 format_report.default -> output.default
```

### Explain a Graph

A description in plain language:

```bash
anp explain examples/ai_agent.anp.json
```

Output:
```
This graph defines: Autonomous AI Agent
An AI agent that autonomously decides which tool to use — search, calculate, or respond. The LLM chooses the action; the graph executes it. No code, pure AI-native autonomy.

  [service] HTTP server (port 3000) starts as a long-running service
  [process] Session memory transforms data
  [process] AI tool router (agentic) transforms data
  [process] LLM call (gpt-4o-mini) transforms data
  [process] LLM call (gpt-4o-mini) transforms data
  [process] LLM call (gpt-4o-mini) transforms data
  [output] Console output consumes data

Data flow:
  server.agent -> memory
  memory -> router
  router.search -> search_handler
  router.calculate -> calc_handler
  router.respond -> chat_handler
  search_handler -> log
  calc_handler -> log
  chat_handler -> log
```

### Visualize — GraphViz DOT Output

```bash
anp graph examples/ai_agent.anp.json
```

Paste the output into [GraphViz Online](https://dreampuf.github.io/GraphvizOnline/) to see the graph as an image.

Or, with graphviz installed locally:

```bash
anp graph examples/ai_agent.anp.json > agent.dot
dot -Tpng agent.dot -o agent.png
open agent.png  # macOS
# or
xdg-open agent.png  # Linux
```

### Initialize a New Project

```bash
anp init my_project
```

Output:
```
Created ANP project 'my_project'

  cd my_project
  anp run main.anp.json
```

This creates `my_project/` with `main.anp.json` and `data.txt`.

---

## Bonus: Generate & Edit Graphs with AI (API key required!)

These commands use whichever of `OPENAI_API_KEY` and `ANTHROPIC_API_KEY` is set.

### Generate from Prompt

```bash
# Generate a graph and print it
anp prompt "read data.txt and print it"

# Generate and run at once
anp prompt "read data.txt and print it" --run

# Generate and explain
anp prompt "AI chatbot with memory" --explain

# Save to a file
anp prompt "REST API that stores user data" --output my_api.anp.json
```

### Edit with Natural Language

```bash
# Change the filter condition (preview with --dry-run)
anp edit examples/data_pipeline.anp.json \
  "change the filter to keep scores above 90" --dry-run

# Apply it
anp edit examples/data_pipeline.anp.json \
  "change the filter to keep scores above 90"
```

---

## Run All Tests (For developers)

```bash
# All tests (more than 1,000; all must pass)
cargo test --all

# Clippy static analysis (zero warnings)
cargo clippy --all -- -D warnings
```

---

## Recommended Demo Order (For presentations / recordings)

1. **Hello World** (10s) — "This is ANP. No code, only a JSON graph."
2. **Data Pipeline** (20s) — "A data pipeline in one JSON file. Read → transform → filter → print."
3. **REST API** (30s) — "An HTTP server with a database, still no code." Show CRUD with curl.
4. **AI Agent** (60s) — **The killer demo.** "The AI picks its own tool." Ask math, fact and chat questions and show the `LLM chose tool` lines in Terminal 1.
5. **Decision + Certify** (60s) — "When the AI is unsure it hands over to a human, and the error rate comes with a number." Run 2 of demo 8 and the output of step 2 of demo 9.
6. **GraphViz** (10s) — "See the structure of the graph."
7. **Prompt** (20s) — "One prompt generates a graph."

**Total: about 3-4 minutes**

---

## Troubleshooting

### "command not found: cargo"
Rust is not installed. Run `curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh`.

### "command not found: anp"
The install step was skipped. Run `cargo install --path crates/anp-cli` in the project folder. If it still fails, reload your PATH with `source $HOME/.cargo/env`. To run without installing, use `cargo run -p anp-cli --` in place of `anp` (for example `cargo run -p anp-cli -- run examples/hello.anp.json`).

### "OPENAI_API_KEY not set"
The example graphs of the AI demos (5-7) use OpenAI. Set `export OPENAI_API_KEY=sk-...`.

### "Address already in use (port 3000)"
A server started earlier is still running. Stop it with `Ctrl+C`, or `lsof -i :3000` → `kill <PID>`.

### "connection refused" (curl error)
The server is not up yet, or curl must be run in another terminal. Wait for "HTTP server listening" in the server log.

### Build errors
Update Rust with `rustup update`, then try a clean build: `cargo clean && cargo build`.
