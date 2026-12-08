# ANP Demo Guide — 완전 초보자용 데모 시연 가이드

이 문서는 ANP(AI Native Programming)의 모든 데모를 **처음부터 끝까지** 따라할 수 있는 완전 상세 가이드입니다.

---

## 0. 사전 준비 (Prerequisites)

### 필수: Rust 설치

Rust가 설치되어 있지 않다면:

```bash
# Rust 설치 (1분 소요)
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh

# 설치 후 환경변수 로드
source $HOME/.cargo/env

# 설치 확인
rustc --version   # 버전 번호가 출력되면 OK
cargo --version
```

> 이미 Rust가 설치되어 있다면 `rustup update`로 최신 stable 버전으로 올려 두세요.

### 필수: 프로젝트 클론 & 설치

```bash
# 1. 프로젝트 다운로드
git clone https://github.com/dbwls99706/ANP.git
cd ANP

# 2. anp 명령 설치 (첫 빌드는 몇 분 소요)
cargo install --path crates/anp-cli

# 성공하면 마지막에 이런 메시지가 나옴:
#   Installed package `anp-cli v0.1.0 (...)` (executable `anp`)

# 3. 설치 확인
anp --version   # anp 0.1.0
```

이제 어디서든 `anp` 명령을 쓸 수 있습니다. 아래 데모는 모두 **ANP 폴더 안에서** 실행하세요 (예제 파일 경로가 이 폴더 기준입니다).

> 설치하지 않고 실행하려면 `anp` 자리에 `cargo run -p anp-cli --`를 쓰면 됩니다.
> 예: `cargo run -p anp-cli -- run examples/hello.anp.json`

### 선택: AI 기능을 쓰려면 API 키 설정

AI 관련 데모(챗봇, 스마트 API, 에이전트)의 예제 그래프는 OpenAI를 사용합니다:

```bash
export OPENAI_API_KEY=sk-xxxxxxxxxxxxxxxxxxxxxxxx
```

Anthropic 키로 실행하려면 `export ANTHROPIC_API_KEY=sk-ant-...`를 설정하고, 예제 그래프의 `llm_call` / `tool_router` 노드에서 `"provider"`를 `"anthropic"`으로, `"model"`을 Claude 모델 이름으로 바꾸세요. 그래프 생성·편집 명령(`anp prompt`, `anp edit`)은 둘 중 설정된 키를 자동으로 사용합니다.

> API 키가 없어도 **데모 1~4, 8, 9**는 완벽하게 동작합니다!

### 출력 읽는 법

로그 줄 맨 앞에는 `2026-01-01T00:00:00.000000Z` 형태의 시각이 붙고, `run_id`와 `elapsed_ms` 값은 실행할 때마다 다릅니다. 아래 예상 출력에서는 시각을 생략했습니다.

---

## 데모 1: Hello World — 파일 읽고 출력 (API 키 불필요)

**이게 뭐냐:** 파일을 읽어서 화면에 출력하는 가장 단순한 그래프.

**그래프 구조:**
```
file_read → console
```

### 실행

```bash
anp run examples/hello.anp.json
```

### 예상 출력

```
 INFO starting ANP engine name=Hello ANP
 INFO execution plan created stages=2 entry_nodes=["source"]
 INFO starting batch execution run_id=...
Hello, ANP!
 INFO batch execution completed run_id=... elapsed_ms=0 nodes_executed=2 nodes_failed=0
 INFO ANP engine finished
```

### 핵심 포인트
- `nodes_executed=2` → source(file_read) + sink(console) 2개 노드가 실행됨
- `nodes_failed=0` → 에러 없이 성공
- `elapsed_ms=0` → 1밀리초 안팎 (빠름!)
- **소스 코드 0줄.** 오직 JSON 그래프 하나로 동작.

---

## 데모 2: 데이터 파이프라인 — 읽기→변환→필터→출력 (API 키 불필요)

**이게 뭐냐:** JSON 데이터를 읽고, 필드를 추출하고, 조건으로 필터링하고, 포맷해서 출력.

**그래프 구조:**
```
file_read → transform → filter (score >= 80) → template → console
```

### 실행

```bash
anp run examples/data_pipeline.anp.json
```

### 예상 출력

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

### 핵심 포인트
- 원본 데이터 5명 → score 80 이상만 필터 → 3명만 출력
- `stages=5` → 5개 노드가 순차적 파이프라인으로 실행
- `{{name}}`, `{{department}}`, `{{score}}` 템플릿이 자동으로 값으로 치환됨
- Bob(72점), Diana(64점)은 필터에 의해 제거됨

### 원본 데이터 확인 (궁금하면)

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

## 데모 3: 중첩 필드 추출 파이프라인 (API 키 불필요)

**이게 뭐냐:** 중첩된(nested) JSON에서 dot-path로 필드를 추출하고 조건 필터링.

**그래프 구조:**
```
file_read → transform (address.city 추출) → filter (age >= 20) → console
```

### 실행

```bash
anp run examples/pipeline.anp.json
```

### 예상 출력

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

### 핵심 포인트
- 원본: `{"address": {"city": "Seoul"}}` → transform이 `address.city`를 `city`로 **dot-path 추출**
- 4명 중 age >= 20인 Alice(25), Charlie(30)만 통과 (Bob 17, Diana 19 제외)

---

## 데모 4: REST API 서버 — HTTP 서버 + 인메모리 DB (API 키 불필요)

**이게 뭐냐:** JSON 파일 없이 HTTP 서버가 떠서 REST API로 데이터를 CRUD하는 서비스.

**그래프 구조:**
```
http_server(:3000) → database (in-memory) → console
```

### 실행 — 터미널 2개 필요!

**터미널 1: 서버 시작**

```bash
anp run examples/simple_api.anp.json
```

출력:
```
 INFO starting ANP engine name=Simple REST API
 INFO execution plan created stages=3 entry_nodes=["server"]
 INFO starting service mode execution
 INFO starting service node node_id=server
 INFO HTTP server listening port=3000
 INFO all service nodes started, waiting for shutdown signal...
```

서버가 떠서 대기 중입니다. **이 터미널은 그대로 두세요.**

**터미널 2: API 요청 보내기**

새 터미널을 열고 아래 명령을 하나씩 실행:

```bash
# 1. 유저 목록 조회 (GET) — 초기 데이터 2명이 들어있음
curl http://localhost:3000/users
# 출력: {"count":2,"keys":["user:1","user:2"],"op":"list"}

# 2. 새 유저 추가 (POST)
curl -X POST http://localhost:3000/users \
  -H "Content-Type: application/json" \
  -d '{"op": "set", "key": "user:3", "value": {"name": "Charlie", "age": 35}}'
# 출력: {"key":"user:3","op":"set","success":true}

# 3. 추가한 유저 조회
curl -X POST http://localhost:3000/users \
  -H "Content-Type: application/json" \
  -d '{"op": "get", "key": "user:3"}'
# 출력: {"found":true,"key":"user:3","op":"get","value":{"age":35,"name":"Charlie"}}

# 4. 전체 키 목록
curl -X POST http://localhost:3000/users \
  -H "Content-Type: application/json" \
  -d '{"op": "list"}'
# 출력: {"count":3,"keys":["user:1","user:2","user:3"],"op":"list"}

# 5. 유저 삭제
curl -X POST http://localhost:3000/users \
  -H "Content-Type: application/json" \
  -d '{"op": "delete", "key": "user:3"}'
# 출력: {"existed":true,"key":"user:3","op":"delete"}

# 6. 아무 노드에도 연결되지 않은 라우트
curl http://localhost:3000/health
# 출력: null  (health 라우트는 그래프에서 어디에도 연결되어 있지 않아 결과가 없음)
```

> JSON의 키는 알파벳 순서로 출력됩니다.

**서버 종료:** 터미널 1에서 `Ctrl+C`

### 핵심 포인트
- **Service 모드**: http_server는 장시간 실행 노드로 요청을 기다림
- 코드 한 줄 없이 REST API가 동작
- 초기 데이터(`user:1`, `user:2`)는 database 노드의 config에 정의
- 매 요청마다 터미널 1에 `[api]` 접두사로 결과가 출력됨
- 데이터는 메모리에만 있으므로 서버를 끄면 변경 내용은 사라짐

---

## 데모 5: AI 챗봇 — LLM이 답변하는 HTTP 챗봇 (API 키 필요!)

**이게 뭐냐:** HTTP 요청을 받으면 LLM(gpt-4o-mini)이 답변하는 챗봇.

**그래프 구조:**
```
http_server(:3000) → template → llm_call(gpt-4o-mini) → console
```

### 사전 확인

```bash
# API 키가 설정되어 있는지 확인
echo $OPENAI_API_KEY
# sk-... 가 출력되어야 함. 비어있으면:
export OPENAI_API_KEY=sk-여기에키입력
```

### 실행 — 터미널 2개 필요!

**터미널 1: 서버 시작**

```bash
anp run examples/ai_chatbot.anp.json
```

출력:
```
 INFO starting ANP engine name=AI Chatbot
 INFO execution plan created stages=4 entry_nodes=["server"]
 INFO starting service mode execution
 INFO starting service node node_id=server
 INFO HTTP server listening port=3000
 INFO all service nodes started, waiting for shutdown signal...
```

**터미널 2: 챗봇에게 말 걸기**

```bash
# 질문 1
curl -X POST http://localhost:3000/chat \
  -H "Content-Type: application/json" \
  -d '{"message": "What is AI Native Programming?"}'
# 출력 형태 (답변 내용은 매번 다름):
# {"model":"gpt-4o-mini","response":"AI Native Programming refers to ...","usage":{...}}

# 질문 2
curl -X POST http://localhost:3000/chat \
  -H "Content-Type: application/json" \
  -d '{"message": "Explain quantum computing in simple terms"}'

# 질문 3 (한국어도 됨!)
curl -X POST http://localhost:3000/chat \
  -H "Content-Type: application/json" \
  -d '{"message": "프로그래밍이란 무엇인가요?"}'
# "response"에 한국어 답변이 담김
```

> 답변만 보고 싶다면 끝에 `| python3 -c "import sys,json; print(json.load(sys.stdin)['response'])"`를 붙이세요.

**서버 종료:** `Ctrl+C`

### 핵심 포인트
- `template` 노드가 `{{message}}`를 추출해서 LLM에 전달
- `llm_call` 노드가 OpenAI API를 호출하여 답변 생성 (`response`), 사용한 토큰 수는 `usage`
- **"AI calling AI"** — 그래프 안에서 AI가 AI를 호출하는 구조
- 시스템 프롬프트: "You are a helpful, concise assistant. Answer in 2-3 sentences max."

---

## 데모 6: 스마트 API — REST + AI 분석 엔드포인트 (API 키 필요!)

**이게 뭐냐:** 일반 REST API에 AI 분석 기능이 결합된 서비스.

**그래프 구조:**
```
http_server(:3000) ─┬─ /items (POST) ──→ database → console
                    ├─ /items (GET)  ──→ database → console
                    └─ /analyze (POST) ──→ llm_call → console
```

### 실행 — 터미널 2개 필요!

**터미널 1:**

```bash
anp run examples/smart_api.anp.json
```

**터미널 2:**

```bash
# 1. 아이템 저장
curl -X POST http://localhost:3000/items \
  -H "Content-Type: application/json" \
  -d '{"op": "set", "key": "item:1", "value": {"name": "Laptop", "price": 999}}'
# 출력: {"key":"item:1","op":"set","success":true}

# 2. 아이템 목록 조회
curl http://localhost:3000/items
# 출력: {"count":1,"keys":["item:1"],"op":"list"}

# 3. AI 분석 요청 (이게 핵심!)
curl -X POST http://localhost:3000/analyze \
  -H "Content-Type: application/json" \
  -d '{"prompt": "Analyze this customer feedback: Great product but shipping was slow"}'
# 출력 형태: {"model":"gpt-4o-mini","response":"{\n  \"sentiment\": \"mixed\", ...}","usage":{...}}
# "response" 안에 sentiment / category / summary 가 담긴 JSON이 들어 있음

# 4. 한국어 분석도 가능
curl -X POST http://localhost:3000/analyze \
  -H "Content-Type: application/json" \
  -d '{"prompt": "이 리뷰를 분석해줘: 맛은 좋은데 배달이 너무 느렸어요"}'
```

**서버 종료:** `Ctrl+C`

### 핵심 포인트
- 같은 서버에서 일반 CRUD와 AI 분석이 공존
- `/items` → database 노드로 라우팅, `/analyze` → llm_call 노드로 라우팅
- 라우팅은 http_server의 `output_port` 설정으로 결정

---

## 데모 7: 자율 AI 에이전트 — LLM이 도구를 스스로 선택 (API 키 필요!)

**이게 가장 중요한 킬러 데모입니다.**

**이게 뭐냐:** 사용자 질문을 받으면 AI가 **스스로** "검색", "계산", "대화" 중 어떤 도구를 쓸지 결정하는 자율형 에이전트.

**그래프 구조:**
```
http_server → memory → tool_router ─┬─ search → llm_call(검색) → console
                                     ├─ calculate → llm_call(계산) → console
                                     └─ respond → llm_call(대화) → console
```

### 실행 — 터미널 2개 필요!

**터미널 1:** AI가 어떤 도구를 골랐는지 보이도록 상세 로그를 켜고 실행합니다.

```bash
RUST_LOG=info,anp_core=debug anp run examples/ai_agent.anp.json
```

출력:
```
 INFO starting ANP engine name=Autonomous AI Agent
 INFO execution plan created stages=5 entry_nodes=["server"]
 INFO starting service mode execution
 INFO starting service node node_id=server
 INFO HTTP server listening port=3000
 INFO all service nodes started, waiting for shutdown signal...
```

**터미널 2: 에이전트에게 다양한 질문 보내기**

```bash
# 질문 1: 수학 질문 → AI가 "calculate" 도구를 자동 선택
curl -X POST http://localhost:3000/agent \
  -H "Content-Type: application/json" \
  -d '{"prompt": "What is the square root of 144?"}'
# "response"에 12라는 답과 풀이가 담김

# 질문 2: 일반 대화 → AI가 "respond" 도구를 자동 선택
curl -X POST http://localhost:3000/agent \
  -H "Content-Type: application/json" \
  -d '{"prompt": "Tell me a joke"}'

# 질문 3: 사실 질문 → AI가 "search" 도구를 자동 선택
curl -X POST http://localhost:3000/agent \
  -H "Content-Type: application/json" \
  -d '{"prompt": "What is the capital of France?"}'
# "response": "The capital of France is Paris."

# 질문 4: 앞 질문을 기억하는지 확인 — "its"가 무엇인지 말하지 않음
curl -X POST http://localhost:3000/agent \
  -H "Content-Type: application/json" \
  -d '{"prompt": "And what is its population?"}'
# 파리의 인구를 답함 → memory 노드가 앞의 질문을 전달했기 때문

# 질문 5: 한국어도 됨!
curl -X POST http://localhost:3000/agent \
  -H "Content-Type: application/json" \
  -d '{"prompt": "대한민국의 수도는 어디인가요?"}'
# "response": "대한민국의 수도는 서울입니다."
```

질문 1을 보냈을 때 **터미널 1**에 찍히는 로그 (이게 시연의 하이라이트):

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

**서버 종료:** `Ctrl+C`

### 핵심 포인트
- **if/else 없음. 라우팅 코드 없음.** AI가 판단함
- `tool_router` 노드가 LLM에게 "이 질문에 어떤 도구가 적합한지" 물어봄 → 로그의 `LLM chose tool '...'`
- 선택된 도구의 output port로만 데이터가 흘러가고, 나머지 두 갈래는 `skipped`
- `memory` 노드가 지금까지의 질문을 기억해 `history`로 함께 넘김 (최대 20개, 서버를 끄면 초기화)
- 질문 하나에 LLM을 두 번 호출함 (도구 선택 1번 + 답변 1번)

---

## 데모 8: 확신이 없으면 사람에게 — decision 노드 (API 키 불필요)

**이게 뭐냐:** AI가 판단하되, **확신이 부족하면 스스로 사람에게 넘기는** 분기. 고객 문의를 환불/기술지원/영업 중 하나로 보내고, 애매하면 사람 검토 대기열로 보냅니다.

**그래프 구조:**
```
file_read → decision(threshold 0.7) ─┬─ refund    → [refund]
                                      ├─ support   → [support]
                                      ├─ sales     → [sales]
                                      └─ uncertain → [human review]
```

이 예제는 키워드 규칙(`"provider": "rules"`)으로 확률을 계산하므로 API 키가 필요 없습니다.

### 실행 1 — 확신이 있는 문의

```bash
cat examples/triage_ticket.txt
# The app shows an error every time I log in and the export button is broken.

anp run examples/support_triage.anp.json
```

출력 (INFO 로그 줄은 생략):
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

확신도 1.0 ≥ 임계값 0.7 → `support` 대기열로 갔습니다.

### 실행 2 — 애매한 문의

```bash
echo "I was charged twice and the app shows an error." > examples/triage_ticket.txt
anp run examples/support_triage.anp.json
```

출력 (INFO 로그 줄은 생략):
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

환불과 기술지원이 반반(0.5 < 0.7) → **결정하지 않고** 사람에게 넘겼습니다.

```bash
# 예제 파일 원상 복구
git checkout examples/triage_ticket.txt
```

### 실행 3 — "사람에게 넘기는 길"을 빼먹으면?

```bash
anp verify examples/support_triage.anp.json
```

출력:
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

`Decision Paths` 검사는 `uncertain` 포트가 아무 데도 연결되지 않은 그래프를 **실행 전에** 실패시킵니다.

### 핵심 포인트
- `decision` 노드는 선택지별 확률을 내고, 최고 확률이 `threshold` 이상일 때만 그 선택지의 포트로 보냄
- 그 미만이면 `uncertain` 포트 → 사람 검토. "모르면 모른다고 하는" AI 분기
- `provider`를 `openai`(토큰 확률)나 `anthropic`으로 바꾸면 같은 그래프가 LLM으로 판단함
- 결과의 `_decision`에 선택, 확신도, 확률이 남아 나중에 감사할 수 있음

---

## 데모 9: 오류율 인증 — "틀린 채 통과되는 비율 5% 이하"를 보장 (API 키 불필요)

**이게 뭐냐:** 임계값 0.7은 그냥 감으로 정한 숫자입니다. `anp certify`는 정답이 붙은 실행 기록으로부터 **"사람에게 넘기지 않고 틀리게 처리하는 비율이 목표 이하"임을 통계적으로 보장하는 임계값**을 찾아 줍니다. 12개의 decision 노드로 된 실제 워크플로(CLINC150 의도 분류)와 3,000건의 실행 기록이 `examples/certify/`에 들어 있습니다.

### 1단계 — 실행 기록으로 인증서 발급

```bash
anp certify examples/certify/workflow.anp.json \
    --traces examples/certify/traces.jsonl --out cert.json
```

출력:
```
Certified 12 decision node(s) in 3 module(s) from 3000 runs.
Certificate written to cert.json
```

### 2단계 — 목표 오류율 5%에 맞는 임계값 선택

```bash
anp certify examples/certify/workflow.anp.json --cert cert.json \
    --epsilon 0.05 --apply tuned.anp.json
```

출력:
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

읽는 법: 이 임계값이면 틀린 채 통과되는 비율이 4.84% 이하(신뢰도 90%)이고, 약 37%의 요청이 사람에게 넘어갑니다.

### 3단계 — 그래프가 인증서를 만족하는지 검사

```bash
anp verify tuned.anp.json --risk cert.json --epsilon 0.05
# 마지막 줄: ✓ PASS Risk: certified error rate <= 0.0484 (target 0.0500, probability >= 0.900)

# 임계값을 조정하기 전의 원본 그래프는 실패함
anp verify examples/certify/workflow.anp.json --risk cert.json --epsilon 0.05
# 마지막 줄: ✗ FAIL Risk: certified error rate <= 0.0631 (target 0.0500, probability >= 0.900)
# Error: verification failed
```

### 4단계 — 노드 하나를 고친 뒤: 전체가 아니라 그 노드를 지나는 실행만 다시 라벨링

`workflow_edited.anp.json`은 `intent_banking` 노드의 모델을 바꾼 그래프입니다. 예전 인증서로 검사하면 인증서가 낡았다고 알려 줍니다.

```bash
anp verify examples/certify/workflow_edited.anp.json --risk cert.json --epsilon 0.05
# 마지막 줄: ✗ FAIL Risk: certificate is stale for: intent_banking — recertify the traffic through them
```

그 노드를 지나는 새 실행 300건만 라벨링해서 인증서를 갱신합니다.

```bash
anp certify examples/certify/workflow_edited.anp.json --cert cert.json \
    --fresh examples/certify/fresh_intent_banking.jsonl --edited intent_banking \
    --out cert_edited.json --epsilon 0.05 --apply tuned_edited.anp.json
```

출력:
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
# 마지막 줄: ✓ PASS Risk: certified error rate <= 0.0498 (target 0.0500, probability >= 0.800)

# 실습으로 만든 파일 정리
rm cert.json cert_edited.json tuned.anp.json tuned_edited.anp.json
```

### 핵심 포인트
- 인증서 한 장이 **모든 임계값 조합**에 대해 동시에 성립 → 목표를 5%에서 3%로 바꿔도 2단계만 다시 실행 (재보정 불필요)
- 노드를 고쳐도 그 노드를 지나지 않는 2,744건의 기록은 그대로 재사용 → 라벨링 비용이 고친 부분에만 듦
- 증거를 덧붙일 때마다 신뢰도가 조금씩 쓰임 (0.900 → 0.800)
- `anp verify --risk`를 CI에 넣으면 임계값을 낮추거나 노드를 바꾼 그래프가 재인증 없이 배포되는 것을 막을 수 있음
- 실행 기록 형식: 한 줄에 실행 하나, `{"steps": [{"node": "scope", "confidence": 0.51, "correct": true}, ...]}`
- 결정마다 정답을 매길 수 없고 결과만 판정할 수 있으면(에이전트 등) `correct`를 빼고 실패한 실행에 `"failed": true`를 붙임 → 기본 규칙 `--rule min`이 그대로 동작
- 결정 노드 앞의 처리 노드(transform 등)를 고쳐도 그 결정 노드의 인증서는 만료로 표시됨 (결정이 받는 입력이 바뀌므로)
- 방법의 이론과 실험은 [`paper/`](paper/README.md) 참고

---

## 보너스: CLI 유틸리티 명령어들 (API 키 불필요)

### 그래프 검증 (Validate)

그래프가 올바른지 실행 없이 확인:

```bash
anp validate examples/ai_agent.anp.json
```

출력:
```
Graph 'Autonomous AI Agent' is valid.
```

### 그래프 정보 (Info)

그래프의 노드/엣지 구조 요약:

```bash
anp info examples/data_pipeline.anp.json
```

출력:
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

### 그래프 설명 (Explain)

사람이 읽을 수 있는 자연어 설명:

```bash
anp explain examples/ai_agent.anp.json
```

출력:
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

### 그래프 시각화 — GraphViz DOT 출력

```bash
anp graph examples/ai_agent.anp.json
```

이 출력을 [GraphViz Online](https://dreampuf.github.io/GraphvizOnline/)에 붙여넣으면 그래프 이미지를 볼 수 있습니다.

또는 로컬에 graphviz가 설치되어 있다면:

```bash
anp graph examples/ai_agent.anp.json > agent.dot
dot -Tpng agent.dot -o agent.png
open agent.png  # macOS
# 또는
xdg-open agent.png  # Linux
```

### 새 프로젝트 초기화 (Init)

```bash
anp init my_project
```

출력:
```
Created ANP project 'my_project'

  cd my_project
  anp run main.anp.json
```

`my_project/` 디렉토리에 `main.anp.json`과 `data.txt`가 생성됩니다.

---

## 보너스: AI로 그래프 생성 & 편집 (API 키 필요!)

`OPENAI_API_KEY`와 `ANTHROPIC_API_KEY` 중 설정된 키를 자동으로 사용합니다.

### 프롬프트로 그래프 자동 생성

```bash
# 그래프 생성 후 출력
anp prompt "read data.txt and print it"

# 생성 + 즉시 실행
anp prompt "read data.txt and print it" --run

# 생성 + 설명
anp prompt "AI chatbot with memory" --explain

# 파일로 저장
anp prompt "REST API that stores user data" --output my_api.anp.json
```

### 자연어로 그래프 편집

```bash
# 필터 조건 변경 (dry-run으로 미리보기)
anp edit examples/data_pipeline.anp.json \
  "change the filter to keep scores above 90" --dry-run

# 실제 적용
anp edit examples/data_pipeline.anp.json \
  "change the filter to keep scores above 90"
```

---

## 전체 테스트 실행 (개발자용)

프로젝트의 모든 테스트 확인:

```bash
# 전체 테스트 (1,000개 이상, 모두 통과해야 함)
cargo test --all

# Clippy 정적 분석 (경고 0개)
cargo clippy --all -- -D warnings
```

---

## 데모 순서 추천 (발표/영상용)

1. **Hello World** (10초) — "이게 ANP입니다. 코드 없이 JSON 그래프만으로."
2. **Data Pipeline** (20초) — "데이터 파이프라인도 JSON 하나로. 읽기→변환→필터→출력."
3. **REST API** (30초) — "HTTP 서버 + DB도 코드 없이." curl로 CRUD 시연.
4. **AI Agent** (60초) — **킬러 데모.** "AI가 스스로 도구를 선택합니다." 수학/검색/대화 질문을 던지며 터미널 1의 `LLM chose tool` 로그를 보여 줌.
5. **Decision + Certify** (60초) — "AI가 확신이 없으면 사람에게 넘기고, 그 오류율을 숫자로 보장합니다." 데모 8의 실행 2와 데모 9의 2단계 출력.
6. **GraphViz** (10초) — "그래프 구조를 시각적으로 확인."
7. **Prompt** (20초) — "프롬프트 한 줄로 그래프를 생성."

**총 소요 시간: 약 3~4분**

---

## 문제 해결 (Troubleshooting)

### "command not found: cargo"
→ Rust가 설치되지 않음. `curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh` 실행.

### "command not found: anp"
→ 설치 단계를 건너뜀. 프로젝트 폴더에서 `cargo install --path crates/anp-cli` 실행. 그래도 안 되면 `source $HOME/.cargo/env`로 PATH를 다시 불러오기. 설치 없이 쓰려면 `anp` 대신 `cargo run -p anp-cli --`를 쓰면 됨 (예: `cargo run -p anp-cli -- run examples/hello.anp.json`).

### "OPENAI_API_KEY not set"
→ AI 데모(5~7)의 예제 그래프는 OpenAI를 쓰도록 되어 있음. `export OPENAI_API_KEY=sk-...` 필요.

### "Address already in use (port 3000)"
→ 이전에 실행한 서버가 아직 살아있음. `Ctrl+C`로 종료하거나: `lsof -i :3000` → `kill <PID>`

### "connection refused" (curl 에러)
→ 서버가 아직 안 떴거나 다른 터미널에서 실행해야 함. 서버 로그에 "HTTP server listening"이 나올 때까지 기다린 후 curl.

### 빌드 에러
→ `rustup update`로 Rust를 최신으로 올린 뒤 `cargo clean && cargo build`로 클린 빌드 시도.
