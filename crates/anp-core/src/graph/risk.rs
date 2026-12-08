//! Risk certificates for decision workflows.
//!
//! A `decision` node commits to its top choice when its confidence reaches the
//! node's threshold and escalates the run to a human otherwise. A run is an
//! *error* when it completes without escalation on a route that differs from
//! the ground-truth route. This module turns labelled calibration traces into
//! a certificate: an upper bound on the error rate that holds, with
//! probability at least `1 - delta`, simultaneously for every threshold
//! assignment on a fixed grid. Thresholds can therefore be tuned, and the
//! target risk changed, after the certificate has been issued.
//!
//! The certificate stores only counts, indexed by route. Editing a node
//! changes the behaviour of the runs that pass through it and of no others,
//! so after an edit the counts of the untouched routes are kept and only the
//! traffic through the edited node has to be labelled again.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque};
use std::fmt;

use serde::{Deserialize, Serialize};

use crate::graph::spec::{AnpGraph, NodeKind};

/// Thresholds a certificate ranges over. Steps of 0.05 up to 0.95, then a
/// finer tail where confident models concentrate. One more option, "never
/// commit", is always available and is addressed by the index `GRID.len()`.
pub const GRID: [f64; 25] = [
    0.0, 0.05, 0.10, 0.15, 0.20, 0.25, 0.30, 0.35, 0.40, 0.45, 0.50, 0.55, 0.60, 0.65, 0.70, 0.75,
    0.80, 0.85, 0.90, 0.95, 0.97, 0.98, 0.99, 0.995, 0.999,
];

/// Extra thresholds for models whose confidences saturate at 1, such as the
/// token probabilities of a language model.
pub const FINE_TAIL: [f64; 3] = [0.9999, 0.99999, 0.999999];

const DEFAULT_THRESHOLD: f64 = 0.7;

#[derive(Debug, thiserror::Error)]
pub enum RiskError {
    #[error("no calibration traces")]
    NoTraces,
    #[error("trace {index}: {message}")]
    BadTrace { index: usize, message: String },
    #[error("delta must be between 0 and 1")]
    BadDelta,
    #[error("epsilon must be between 0 and 1")]
    BadEpsilon,
    #[error("the graph has no decision nodes")]
    NoDecisions,
    #[error("unknown node '{0}' is not a decision node of the graph")]
    UnknownNode(String),
    #[error("{0}")]
    Other(String),
}

/// One labelled run through the workflow with every node committing.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RunTrace {
    /// Decisions in the order they were taken.
    pub steps: Vec<Step>,
    /// Outcome label: the run ended in a wrong result. For runs that are judged
    /// by their result only, with no ground truth for the individual decisions.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub failed: bool,
}

impl RunTrace {
    /// Position of the first decision labelled wrong, if any.
    fn first_error(&self) -> Option<usize> {
        self.steps.iter().position(|s| !s.correct)
    }

    /// Whether the run counts as an error when nothing escalates.
    fn is_error(&self) -> bool {
        self.failed || self.first_error().is_some()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Step {
    /// Id of the decision node.
    pub node: String,
    /// Probability of the choice the node took.
    pub confidence: f64,
    /// Whether the choice matches the ground truth. Only the first `false`
    /// of a run matters: after it the run is off its correct route.
    #[serde(default = "yes")]
    pub correct: bool,
}

fn yes() -> bool {
    true
}

/// Which node an erroneous run is charged to. Any rule that ignores the
/// thresholds yields a valid bound; the rules differ in tightness.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Rule {
    /// The least confident node on the route (ties: the first decision labelled wrong
    /// if it is among them, else the earliest). Exact when all thresholds are equal.
    /// Works for runs labelled by their outcome only.
    Min,
    /// The first wrong decision. Ignores that later nodes may still escalate, and
    /// needs a label for every decision.
    FirstError,
}

/// How nodes are grouped into modules that share one threshold. Fewer modules
/// give a tighter bound; more modules give finer control.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Granularity {
    Node,
    Level,
    Global,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RiskCertificate {
    pub version: u32,
    pub rule: Rule,
    pub grid: Vec<f64>,
    /// Groups of decision nodes that share one threshold.
    pub modules: Vec<Vec<String>>,
    /// Fingerprint of every decision node when its evidence was collected.
    pub fingerprints: BTreeMap<String, String>,
    /// Whether errors were judged by the outcome of a run rather than per decision.
    /// They then also depend on the processing that computes the result, which the
    /// fingerprints include. Inferred from the calibration runs: false only when
    /// some decision is labelled wrong and no run is labelled failed. `None` for
    /// certificates written before this was recorded, which were all issued from
    /// runs labelled per decision.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub outcome_labels: Option<bool>,
    pub parts: Vec<Part>,
}

/// Evidence from one calibration sample.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Part {
    /// Number of calibration runs.
    pub n: u64,
    /// Failure probability of this part's own bound.
    pub delta: f64,
    /// Failure probability spent on other estimates taken from this sample: the traffic
    /// shares of later edits. It counts against the confidence of the certificate but
    /// must not loosen the bound of this part.
    #[serde(default)]
    pub spent: f64,
    /// Number of modules the union bound ranges over.
    pub exponent: u32,
    /// Share of the traffic this sample was drawn from (1 for a sample of all traffic).
    pub scale: f64,
    /// Nodes whose traffic the sample was drawn from (empty for all traffic).
    #[serde(default)]
    pub edited: Vec<String>,
    pub routes: Vec<RouteStats>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RouteStats {
    pub route: Vec<String>,
    pub runs: u64,
    /// Set when a later edit touched this route: its counts no longer apply.
    #[serde(default)]
    pub stale: bool,
    /// `errors[m][g]`: erroneous runs charged to module `m` that commit at threshold `g`.
    pub errors: Vec<Vec<u64>>,
    /// `review[m][g]`: visits of module `m` with confidence below threshold `g`.
    pub review: Vec<Vec<u64>>,
}

/// Thresholds chosen for a target risk.
#[derive(Debug, Clone)]
pub struct Selection {
    /// Grid index per module; `grid.len()` means never commit.
    pub choice: Vec<usize>,
    pub bound: f64,
    /// Estimated fraction of runs escalated (sum of per-node rates, an upper estimate).
    pub review: f64,
}

/// Result of checking a graph against a certificate.
#[derive(Debug, Clone)]
pub struct RiskCheck {
    pub epsilon: f64,
    pub bound: f64,
    pub confidence: f64,
    /// Decision nodes that changed since their evidence was collected.
    pub stale_nodes: Vec<String>,
    /// Threshold the bound was evaluated at, per module (`None` = never commit).
    pub thresholds: Vec<Option<f64>>,
    pub pass: bool,
}

// ---------------------------------------------------------------------------
// Statistics
// ---------------------------------------------------------------------------

/// `ln P(Bin(n, p) <= k)`.
fn ln_binom_cdf(k: u64, n: u64, p: f64) -> f64 {
    if k >= n {
        return 0.0;
    }
    let (lp, lq) = (p.ln(), (-p).ln_1p());
    let mut term = n as f64 * lq;
    let mut acc = term;
    for i in 1..=k {
        term += ((n - i + 1) as f64 / i as f64).ln() + lp - lq;
        let (hi, lo) = if acc > term { (acc, term) } else { (term, acc) };
        acc = hi + (lo - hi).exp().ln_1p();
    }
    acc.min(0.0)
}

/// One-sided Clopper-Pearson upper confidence bound: the largest `p` that is
/// consistent, at level `alpha`, with observing at most `k` successes in `n` trials.
pub fn clopper_pearson_upper(k: u64, n: u64, ln_alpha: f64) -> f64 {
    if n == 0 || k >= n {
        return 1.0;
    }
    let (mut lo, mut hi) = (k as f64 / n as f64, 1.0);
    for _ in 0..200 {
        let mid = 0.5 * (lo + hi);
        if ln_binom_cdf(k, n, mid) > ln_alpha {
            lo = mid;
        } else {
            hi = mid;
        }
        if hi - lo < 1e-13 {
            break;
        }
    }
    hi
}

// ---------------------------------------------------------------------------
// Graph structure
// ---------------------------------------------------------------------------

fn is_decision(node_type: &str) -> bool {
    node_type == "decision"
}

fn canonical(value: &serde_json::Value, out: &mut String) {
    match value {
        serde_json::Value::Object(map) => {
            let mut keys: Vec<&String> = map.keys().collect();
            keys.sort();
            out.push('{');
            for key in keys {
                out.push_str(&format!("{:?}:", key));
                canonical(&map[key], out);
                out.push(',');
            }
            out.push('}');
        }
        serde_json::Value::Array(items) => {
            out.push('[');
            for item in items {
                canonical(item, out);
                out.push(',');
            }
            out.push(']');
        }
        other => out.push_str(&other.to_string()),
    }
}

fn fnv1a(text: &str) -> String {
    let mut hash: u64 = 0xcbf29ce484222325;
    for byte in text.bytes() {
        hash ^= byte as u64;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    format!("{:016x}", hash)
}

/// For every decision node and each of its output ports: the decision nodes
/// reached before any other decision.
fn decision_links(graph: &AnpGraph) -> BTreeMap<String, BTreeMap<String, BTreeSet<String>>> {
    let kinds: HashMap<&str, &str> = graph
        .nodes
        .iter()
        .map(|n| (n.id.as_str(), n.node_type.as_str()))
        .collect();
    let mut out_edges: HashMap<&str, Vec<&crate::graph::spec::Edge>> = HashMap::new();
    for edge in &graph.edges {
        out_edges
            .entry(edge.from_node.as_str())
            .or_default()
            .push(edge);
    }

    let mut links = BTreeMap::new();
    for node in graph.nodes.iter().filter(|n| is_decision(&n.node_type)) {
        let mut ports: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        for edge in out_edges.get(node.id.as_str()).into_iter().flatten() {
            let reached = ports.entry(edge.from_port.clone()).or_default();
            let mut queue = VecDeque::from([edge.to_node.as_str()]);
            let mut seen = HashSet::new();
            while let Some(id) = queue.pop_front() {
                if !seen.insert(id) {
                    continue;
                }
                if kinds.get(id).is_some_and(|t| is_decision(t)) {
                    reached.insert(id.to_string());
                    continue;
                }
                for next in out_edges.get(id).into_iter().flatten() {
                    queue.push_back(next.to_node.as_str());
                }
            }
        }
        links.insert(node.id.clone(), ports);
    }
    links
}

/// What a decision node is fed through: the processing nodes between it and the
/// decisions (or sources) before it, with their configuration, and the edges that
/// bring data to it and to them. The state a decision receives is computed there,
/// so a change to any of it changes the runs through the decision.
fn feed(graph: &AnpGraph, decision: &str) -> String {
    let nodes: HashMap<&str, &crate::graph::spec::Node> =
        graph.nodes.iter().map(|n| (n.id.as_str(), n)).collect();
    let mut in_edges: HashMap<&str, Vec<&crate::graph::spec::Edge>> = HashMap::new();
    for edge in &graph.edges {
        in_edges
            .entry(edge.to_node.as_str())
            .or_default()
            .push(edge);
    }

    let mut processors: BTreeMap<&str, String> = BTreeMap::new();
    let mut sources: BTreeMap<&str, String> = BTreeMap::new();
    let mut order: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    let mut wires: BTreeSet<(&str, &str, &str, &str)> = BTreeSet::new();
    let mut queue = VecDeque::from([decision]);
    let mut seen = HashSet::new();
    while let Some(id) = queue.pop_front() {
        if !seen.insert(id) {
            continue;
        }
        // A node with several inputs receives them in the order of its edges.
        let mut upstream: Vec<&str> = Vec::new();
        for edge in in_edges.get(id).into_iter().flatten() {
            if !upstream.contains(&edge.from_node.as_str()) {
                upstream.push(&edge.from_node);
            }
        }
        if upstream.len() > 1 {
            order.insert(id, upstream);
        }
        for edge in in_edges.get(id).into_iter().flatten() {
            wires.insert((
                &edge.from_node,
                &edge.from_port,
                &edge.to_node,
                &edge.to_port,
            ));
            // An earlier decision is fingerprinted on its own. A service delivers the
            // traffic; a source produces part of the input, which its configuration
            // can change.
            let Some(from) = nodes.get(edge.from_node.as_str()) else {
                continue;
            };
            if is_decision(&from.node_type) || from.kind == NodeKind::Service {
                continue;
            }
            if from.kind != NodeKind::Processor {
                let mut config = String::new();
                canonical(&from.config, &mut config);
                sources.insert(&from.id, format!("{}:{}", from.node_type, config));
                continue;
            }
            let mut config = String::new();
            canonical(&from.config, &mut config);
            processors.insert(&from.id, format!("{}:{}", from.node_type, config));
            queue.push_back(&from.id);
        }
    }
    let mut text = format!("{:?}|{:?}", processors, wires);
    if !sources.is_empty() {
        text.push_str(&format!("|sources:{:?}", sources));
    }
    if !order.is_empty() {
        text.push_str(&format!("|order:{:?}", order));
    }
    text
}

/// Node types that can stop a run or send it one way rather than another even
/// when only their default port is wired. A node wired from any other port routes
/// as well (see [`processing_after`]).
const ROUTING_TYPES: [&str; 23] = [
    "conditional",
    "switch",
    "filter",
    "try_catch",
    "tool_router",
    "deduplicate",
    "rate_limit",
    "throttle",
    "debounce",
    "batch",
    "circuit_breaker",
    "semaphore",
    "validate",
    "retry",
    "state_machine",
    "api_key",
    "jwt",
    "accumulator",
    "queue",
    "priority_queue",
    "agent_loop",
    "aggregate",
    "parallel",
];

/// The port on which a decision node escalates.
fn uncertain_port(node: &crate::graph::spec::Node) -> &str {
    node.config
        .get("uncertain_port")
        .and_then(|v| v.as_str())
        .unwrap_or("uncertain")
}

/// The nodes other than decisions reached from `starts` before any decision.
fn before_decisions<'g>(
    starts: Vec<&'g str>,
    nodes: &HashMap<&'g str, &'g crate::graph::spec::Node>,
    out_edges: &HashMap<&'g str, Vec<&'g crate::graph::spec::Edge>>,
) -> HashSet<&'g str> {
    let mut queue = VecDeque::from(starts);
    let mut seen = HashSet::new();
    while let Some(id) = queue.pop_front() {
        if nodes.get(id).is_some_and(|n| is_decision(&n.node_type)) || !seen.insert(id) {
            continue;
        }
        for edge in out_edges.get(id).into_iter().flatten() {
            queue.push_back(edge.to_node.as_str());
        }
    }
    seen
}

/// The decisions every run starts with: those without inputs and those fed by
/// nodes that run on every run.
fn root_decisions<'g>(
    origins: &[&'g str],
    always: &HashSet<&'g str>,
    nodes: &HashMap<&'g str, &'g crate::graph::spec::Node>,
    out_edges: &HashMap<&'g str, Vec<&'g crate::graph::spec::Edge>>,
) -> BTreeSet<&'g str> {
    let decision = |id: &str| nodes.get(id).is_some_and(|n| is_decision(&n.node_type));
    let mut roots: BTreeSet<&str> = origins.iter().copied().filter(|id| decision(id)).collect();
    for id in always {
        for edge in out_edges.get(id).into_iter().flatten() {
            if decision(&edge.to_node) {
                roots.insert(&edge.to_node);
            }
        }
    }
    roots
}

/// Where the processing outside the decisions belongs.
///
/// The model behind the certificate folds everything between two decisions into
/// the edge that joins them: the state passed along the edge, and the decision it
/// leads to. Processing that only prepares the input of the next decision belongs
/// to that decision (see [`feed`]). Processing that can decide which decision
/// comes next, or, when runs are judged by their outcome, that computes the
/// result, belongs to the decisions it follows: an edit there changes the runs
/// through them. A node that receives data from outside the decisions runs on
/// every run and belongs to the decisions every run starts with.
///
/// Returns, for every decision, a description of the processing that belongs to
/// it this way.
fn processing_after(graph: &AnpGraph, outcome_labels: bool) -> BTreeMap<String, Vec<String>> {
    let nodes: HashMap<&str, &crate::graph::spec::Node> =
        graph.nodes.iter().map(|n| (n.id.as_str(), n)).collect();
    let mut out_edges: HashMap<&str, Vec<&crate::graph::spec::Edge>> = HashMap::new();
    let mut in_edges: HashMap<&str, Vec<&crate::graph::spec::Edge>> = HashMap::new();
    for edge in &graph.edges {
        out_edges
            .entry(edge.from_node.as_str())
            .or_default()
            .push(edge);
        in_edges
            .entry(edge.to_node.as_str())
            .or_default()
            .push(edge);
    }
    let decision = |id: &str| nodes.get(id).is_some_and(|n| is_decision(&n.node_type));

    // The decisions each other node follows, and whether it also runs on every run.
    let mut follows: HashMap<&str, BTreeSet<&str>> = HashMap::new();
    let origins: Vec<&str> = graph
        .nodes
        .iter()
        .map(|n| n.id.as_str())
        .filter(|id| !in_edges.contains_key(id))
        .collect();
    let always = before_decisions(origins.clone(), &nodes, &out_edges);
    for node in graph.nodes.iter().filter(|n| is_decision(&n.node_type)) {
        let escalate = uncertain_port(node);
        let starts = out_edges
            .get(node.id.as_str())
            .into_iter()
            .flatten()
            .filter(|e| e.from_port != escalate)
            .map(|e| e.to_node.as_str())
            .collect();
        for id in before_decisions(starts, &nodes, &out_edges) {
            follows.entry(id).or_default().insert(node.id.as_str());
        }
    }

    // The decisions every run starts with.
    let roots = root_decisions(&origins, &always, &nodes, &out_edges);

    // Whether a node leads, before any other decision, to a decision or to the end of
    // the run.
    let leads_to = |start: &str| -> (bool, bool) {
        let (mut to_decision, mut to_end) = (false, false);
        let mut queue = VecDeque::from([start]);
        let mut seen = HashSet::new();
        while let Some(id) = queue.pop_front() {
            if !seen.insert(id) {
                continue;
            }
            let outs = out_edges.get(id).map_or(&[][..], |v| v.as_slice());
            let ends = nodes
                .get(id)
                .is_some_and(|n| n.kind != NodeKind::Processor || outs.is_empty());
            to_end |= ends;
            for edge in outs {
                if decision(&edge.to_node) {
                    to_decision = true;
                } else {
                    queue.push_back(edge.to_node.as_str());
                }
            }
        }
        (to_decision, to_end)
    };

    let mut result: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for node in graph.nodes.iter() {
        let id = node.id.as_str();
        if is_decision(&node.node_type) || node.kind != NodeKind::Processor {
            continue;
        }
        let mut owners: BTreeSet<&str> = follows.get(id).cloned().unwrap_or_default();
        if always.contains(id) {
            owners.extend(roots.iter().copied());
        }
        if owners.is_empty() {
            continue;
        }
        let outs = out_edges.get(id).map_or(&[][..], |v| v.as_slice());
        // Edges that leave the same port all carry the run (fan-out); a wired port
        // other than the default one carries only the runs the node sends there.
        let routes = ROUTING_TYPES.contains(&node.node_type.as_str())
            || outs.iter().any(|e| e.from_port != "default");
        let (to_decision, to_end) = leads_to(id);
        if !(to_decision && routes || outcome_labels && to_end) {
            continue;
        }
        let mut config = String::new();
        canonical(&node.config, &mut config);
        let wires: BTreeSet<(&str, &str, &str, &str)> = outs
            .iter()
            .map(|e| {
                (
                    e.from_node.as_str(),
                    e.from_port.as_str(),
                    e.to_node.as_str(),
                    e.to_port.as_str(),
                )
            })
            .collect();
        let text = format!(
            "{}:{}:{}|{:?}|{}",
            id,
            node.node_type,
            config,
            wires,
            feed(graph, id)
        );
        for owner in owners {
            result
                .entry(owner.to_string())
                .or_default()
                .push(text.clone());
        }
    }

    // A change in the set of decisions every run starts with changes the routes of all.
    if roots.len() > 1 {
        let text = format!("roots:{:?}", roots);
        for root in &roots {
            result
                .entry(root.to_string())
                .or_default()
                .push(text.clone());
        }
    }
    result
}

/// Fingerprint of every decision node: its configuration without the tunable
/// thresholds, the decision nodes each of its output ports leads to, the processing
/// it is fed through, and the processing that belongs to it ([`processing_after`]);
/// with `outcome_labels`, the latter includes the processing that computes the
/// result. A node keeps its fingerprint when the runs through it are unaffected,
/// provided that processing wired only from its default port, of a type that does
/// not route, passes every run on.
pub fn decision_fingerprints(graph: &AnpGraph, outcome_labels: bool) -> BTreeMap<String, String> {
    let links = decision_links(graph);
    let after = processing_after(graph, outcome_labels);
    let mut result = BTreeMap::new();
    for node in graph.nodes.iter().filter(|n| is_decision(&n.node_type)) {
        let mut config = node.config.clone();
        if let Some(map) = config.as_object_mut() {
            for tunable in ["threshold", "never_commit", "uncertain_port"] {
                map.remove(tunable);
            }
        }
        let mut text = String::new();
        canonical(&config, &mut text);
        text.push_str(&format!("|{:?}", links[&node.id]));
        text.push_str(&format!("|{}", feed(graph, &node.id)));
        if let Some(owned) = after.get(&node.id) {
            let mut owned = owned.clone();
            owned.sort();
            text.push_str(&format!("|after:{:?}", owned));
        }
        result.insert(node.id.clone(), fnv1a(&text));
    }
    result
}

/// Decision nodes that can occur on a run through one of `edited`: the edited
/// nodes, everything downstream of them, everything upstream, the decisions that
/// run alongside them (fed from the same port as a decision on their route) with
/// everything downstream of those, and the decisions every run starts with.
fn nodes_sharing_a_route(graph: &AnpGraph, edited: &HashSet<&str>) -> HashSet<String> {
    let links = decision_links(graph);
    let nodes: HashMap<&str, &crate::graph::spec::Node> =
        graph.nodes.iter().map(|n| (n.id.as_str(), n)).collect();
    let mut out_edges: HashMap<&str, Vec<&crate::graph::spec::Edge>> = HashMap::new();
    let mut has_input: HashSet<&str> = HashSet::new();
    for edge in &graph.edges {
        out_edges
            .entry(edge.from_node.as_str())
            .or_default()
            .push(edge);
        has_input.insert(edge.to_node.as_str());
    }
    let origins: Vec<&str> = graph
        .nodes
        .iter()
        .map(|n| n.id.as_str())
        .filter(|id| !has_input.contains(id))
        .collect();
    let always = before_decisions(origins.clone(), &nodes, &out_edges);
    let roots = root_decisions(&origins, &always, &nodes, &out_edges);

    let next = |id: &str| -> Vec<String> {
        links
            .get(id)
            .into_iter()
            .flat_map(|ports| ports.values().flatten().cloned())
            .collect()
    };
    // Nodes whose descendants share a run with an edited node, and the closure.
    let mut down: Vec<String> = edited.iter().map(|s| s.to_string()).collect();
    if roots.len() > 1 {
        down.extend(roots.iter().map(|s| s.to_string()));
    }
    let mut reach: HashSet<String> = HashSet::new();
    loop {
        let before = reach.len();
        while let Some(id) = down.pop() {
            if reach.insert(id.clone()) {
                down.extend(next(&id));
            }
        }
        // Upstream: a decision with a port leading into the set, and the decisions
        // that port also leads to, which run alongside.
        for (id, ports) in &links {
            for targets in ports.values() {
                if targets.iter().any(|t| reach.contains(t)) {
                    reach.insert(id.clone());
                    for t in targets {
                        if !reach.contains(t) {
                            down.push(t.clone());
                        }
                    }
                }
            }
        }
        if reach.len() == before && down.is_empty() {
            return reach;
        }
    }
}

// ---------------------------------------------------------------------------
// Building certificates
// ---------------------------------------------------------------------------

fn validate_traces(
    traces: &[RunTrace],
    decisions: &BTreeSet<&str>,
    rule: Rule,
) -> Result<(), RiskError> {
    if traces.is_empty() {
        return Err(RiskError::NoTraces);
    }
    for (index, trace) in traces.iter().enumerate() {
        if trace.steps.is_empty() {
            return Err(RiskError::BadTrace {
                index,
                message: "run has no steps".into(),
            });
        }
        if rule == Rule::FirstError && trace.failed && trace.first_error().is_none() {
            return Err(RiskError::BadTrace {
                index,
                message: "run is labelled by its outcome only; the first_error rule needs \
                          a label for every decision (use the min rule)"
                    .into(),
            });
        }
        for step in &trace.steps {
            if !decisions.contains(step.node.as_str()) {
                return Err(RiskError::BadTrace {
                    index,
                    message: format!("'{}' is not a decision node of the graph", step.node),
                });
            }
            if !(0.0..=1.0).contains(&step.confidence) {
                return Err(RiskError::BadTrace {
                    index,
                    message: format!("confidence {} is outside [0, 1]", step.confidence),
                });
            }
        }
    }
    Ok(())
}

fn build_modules(
    traces: &[RunTrace],
    decisions: &BTreeSet<&str>,
    granularity: Granularity,
) -> Vec<Vec<String>> {
    let all: Vec<String> = decisions.iter().map(|s| s.to_string()).collect();
    match granularity {
        Granularity::Node => all.into_iter().map(|n| vec![n]).collect(),
        Granularity::Global => vec![all],
        Granularity::Level => {
            let mut depth: BTreeMap<&str, usize> = BTreeMap::new();
            for trace in traces {
                for (pos, step) in trace.steps.iter().enumerate() {
                    let entry = depth.entry(step.node.as_str()).or_insert(pos);
                    *entry = (*entry).min(pos);
                }
            }
            let levels = depth.values().copied().max().map_or(0, |d| d + 1);
            let mut modules: Vec<Vec<String>> = vec![Vec::new(); levels];
            let mut unseen = Vec::new();
            for node in all {
                match depth.get(node.as_str()) {
                    Some(&d) => modules[d].push(node),
                    None => unseen.push(node),
                }
            }
            if !unseen.is_empty() {
                modules.push(unseen);
            }
            modules.retain(|m| !m.is_empty());
            modules
        }
    }
}

/// Number of grid options (finite thresholds plus "never commit").
fn options(grid: &[f64]) -> usize {
    grid.len() + 1
}

fn route_stats(
    traces: &[RunTrace],
    modules: &[Vec<String>],
    grid: &[f64],
    rule: Rule,
) -> Vec<RouteStats> {
    let module_of: HashMap<&str, usize> = modules
        .iter()
        .enumerate()
        .flat_map(|(m, nodes)| nodes.iter().map(move |n| (n.as_str(), m)))
        .collect();
    let g_count = options(grid);
    let mut table: BTreeMap<Vec<String>, RouteStats> = BTreeMap::new();

    for trace in traces {
        let route: Vec<String> = trace.steps.iter().map(|s| s.node.clone()).collect();
        let stats = table.entry(route.clone()).or_insert_with(|| RouteStats {
            route,
            runs: 0,
            stale: false,
            errors: vec![vec![0; g_count]; modules.len()],
            review: vec![vec![0; g_count]; modules.len()],
        });
        stats.runs += 1;

        for step in &trace.steps {
            let m = module_of[step.node.as_str()];
            // Escalated at threshold g when the confidence is below it; always for "never".
            let first = grid.partition_point(|&t| t <= step.confidence);
            for cell in &mut stats.review[m][first..] {
                *cell += 1;
            }
        }

        if trace.is_error() {
            let first_error = trace.first_error();
            let charged = match (rule, first_error) {
                (Rule::FirstError, Some(first)) => &trace.steps[first],
                _ => {
                    // Ties go to the first wrong decision if one is labelled and it is
                    // among the least confident, else to the earliest node; they are
                    // common when confidences saturate at 1.
                    let lowest = trace
                        .steps
                        .iter()
                        .map(|s| s.confidence)
                        .fold(f64::INFINITY, f64::min);
                    match first_error {
                        Some(first) if trace.steps[first].confidence == lowest => {
                            &trace.steps[first]
                        }
                        _ => trace
                            .steps
                            .iter()
                            .find(|s| s.confidence == lowest)
                            .expect("validated: runs are not empty"),
                    }
                }
            };
            let m = module_of[charged.node.as_str()];
            // Committed at threshold g when the confidence is at least it; never for "never".
            let commits = grid.partition_point(|&t| t <= charged.confidence);
            for cell in &mut stats.errors[m][..commits] {
                *cell += 1;
            }
        }
    }
    table.into_values().collect()
}

/// Issue a certificate from labelled traces of all traffic, on the default grid.
pub fn certify(
    graph: &AnpGraph,
    traces: &[RunTrace],
    rule: Rule,
    granularity: Granularity,
    delta: f64,
) -> Result<RiskCertificate, RiskError> {
    certify_on_grid(graph, traces, rule, granularity, delta, &GRID)
}

/// Issue a certificate on a given grid of finite thresholds (ascending, within
/// [0, 1]). The grid must be chosen before looking at the traces.
pub fn certify_on_grid(
    graph: &AnpGraph,
    traces: &[RunTrace],
    rule: Rule,
    granularity: Granularity,
    delta: f64,
    grid: &[f64],
) -> Result<RiskCertificate, RiskError> {
    let ascending = grid.windows(2).all(|w| w[0] < w[1]);
    if grid.is_empty() || !ascending || grid[0] < 0.0 || grid[grid.len() - 1] > 1.0 {
        return Err(RiskError::Other(
            "the threshold grid must be ascending and within [0, 1]".into(),
        ));
    }
    if !(delta > 0.0 && delta < 1.0) {
        return Err(RiskError::BadDelta);
    }
    // Without a decision labelled wrong, the runs may as well have been judged by
    // their outcome; the stricter fingerprints are then the safe choice.
    let outcome_labels = traces.iter().any(|t| t.failed)
        || !traces.iter().any(|t| t.steps.iter().any(|s| !s.correct));
    let fingerprints = decision_fingerprints(graph, outcome_labels);
    if fingerprints.is_empty() {
        return Err(RiskError::NoDecisions);
    }
    let decisions: BTreeSet<&str> = fingerprints.keys().map(String::as_str).collect();
    validate_traces(traces, &decisions, rule)?;
    let modules = build_modules(traces, &decisions, granularity);
    let routes = route_stats(traces, &modules, grid, rule);
    Ok(RiskCertificate {
        version: 1,
        rule,
        grid: grid.to_vec(),
        parts: vec![Part {
            n: traces.len() as u64,
            delta,
            spent: 0.0,
            exponent: modules.len() as u32,
            scale: 1.0,
            edited: Vec::new(),
            routes,
        }],
        modules,
        fingerprints,
        outcome_labels: Some(outcome_labels),
    })
}

impl Part {
    fn ln_alpha(&self, g_count: usize) -> f64 {
        self.delta.ln() - self.exponent as f64 * (g_count as f64).ln()
    }

    fn live(&self) -> impl Iterator<Item = &RouteStats> {
        self.routes.iter().filter(|r| !r.stale)
    }

    /// Charged errors of module `m` at grid option `g`, over the routes still valid.
    fn errors(&self, m: usize, g: usize) -> u64 {
        self.live().map(|r| r.errors[m][g]).sum()
    }

    fn upper(&self, count: u64, g_count: usize) -> f64 {
        self.scale * clopper_pearson_upper(count, self.n, self.ln_alpha(g_count))
    }
}

impl RiskCertificate {
    fn g_count(&self) -> usize {
        options(&self.grid)
    }

    /// Probability that every bound of this certificate holds.
    pub fn confidence(&self) -> f64 {
        1.0 - self.parts.iter().map(|p| p.delta + p.spent).sum::<f64>()
    }

    /// Certified upper bound on the error rate for one grid option per module.
    pub fn bound(&self, choice: &[usize]) -> f64 {
        let g_count = self.g_count();
        // A workflow that never commits cannot complete a wrong run: no estimate needed.
        if choice.iter().all(|&g| g + 1 == g_count) {
            return 0.0;
        }
        self.parts
            .iter()
            .map(|part| {
                let count = choice
                    .iter()
                    .enumerate()
                    .map(|(m, &g)| part.errors(m, g))
                    .sum();
                part.upper(count, g_count)
            })
            .sum()
    }

    /// Estimated escalation rate of module `m` at grid option `g`.
    fn review_rate(&self, m: usize, g: usize) -> f64 {
        self.parts
            .iter()
            .map(|part| {
                let visits: u64 = part.live().map(|r| r.review[m][g]).sum();
                part.scale * visits as f64 / part.n as f64
            })
            .sum()
    }

    pub fn threshold(&self, g: usize) -> Option<f64> {
        self.grid.get(g).copied()
    }

    /// Choose thresholds that minimise the estimated review rate subject to
    /// the certified bound staying within `epsilon`. Always succeeds: never
    /// committing anywhere has bound zero.
    pub fn optimize(&self, epsilon: f64) -> Result<Selection, RiskError> {
        if !(epsilon > 0.0 && epsilon < 1.0) {
            return Err(RiskError::BadEpsilon);
        }
        let choice = if self.parts.len() == 1 {
            self.optimize_exact(epsilon)
        } else {
            self.optimize_greedy(epsilon)
        };
        Ok(Selection {
            bound: self.bound(&choice),
            review: choice
                .iter()
                .enumerate()
                .map(|(m, &g)| self.review_rate(m, g))
                .sum(),
            choice,
        })
    }

    /// One part: multiple-choice knapsack over integer error counts.
    fn optimize_exact(&self, epsilon: f64) -> Vec<usize> {
        let part = &self.parts[0];
        let (m_count, g_count) = (self.modules.len(), self.g_count());
        let never = g_count - 1;
        let counts: Vec<Vec<u64>> = (0..m_count)
            .map(|m| (0..g_count).map(|g| part.errors(m, g)).collect())
            .collect();
        let most: u64 = counts.iter().map(|c| c[0]).sum();
        // Largest total count whose bound still fits the budget (the bound grows with it).
        let (mut lo, mut hi) = (0u64, most);
        if part.upper(0, g_count) > epsilon {
            return vec![never; m_count];
        }
        while lo < hi {
            let mid = (lo + hi).div_ceil(2);
            if part.upper(mid, g_count) <= epsilon {
                lo = mid;
            } else {
                hi = mid - 1;
            }
        }
        let cap = lo as usize;

        let mut best = vec![0.0f64; cap + 1];
        let mut back = vec![vec![never; cap + 1]; m_count];
        for (m, module_counts) in counts.iter().enumerate() {
            let mut next = vec![f64::INFINITY; cap + 1];
            for (g, &count) in module_counts.iter().enumerate() {
                let cost = count as usize;
                if cost > cap {
                    continue;
                }
                let value = self.review_rate(m, g);
                for budget in cost..=cap {
                    let candidate = best[budget - cost] + value;
                    if candidate < next[budget] {
                        next[budget] = candidate;
                        back[m][budget] = g;
                    }
                }
            }
            best = next;
        }
        let mut choice = vec![never; m_count];
        let mut budget = cap;
        for m in (0..m_count).rev() {
            let g = back[m][budget];
            choice[m] = g;
            budget -= counts[m][g] as usize;
        }
        choice
    }

    /// Several parts: start from "never commit" and keep lowering the threshold
    /// that buys the largest review reduction per unit of bound.
    fn optimize_greedy(&self, epsilon: f64) -> Vec<usize> {
        let (m_count, g_count) = (self.modules.len(), self.g_count());
        let mut choice = vec![g_count - 1; m_count];
        let mut current = self.bound(&choice);
        loop {
            let mut best: Option<(f64, usize, usize, f64)> = None;
            for m in 0..m_count {
                let now = self.review_rate(m, choice[m]);
                for g in 0..choice[m] {
                    let gain = now - self.review_rate(m, g);
                    if gain <= 0.0 {
                        continue;
                    }
                    let mut trial = choice.clone();
                    trial[m] = g;
                    let bound = self.bound(&trial);
                    if bound > epsilon {
                        continue;
                    }
                    let score = gain / (bound - current).max(1e-12);
                    if best.is_none_or(|(s, ..)| score > s) {
                        best = Some((score, m, g, bound));
                    }
                }
            }
            match best {
                Some((_, m, g, bound)) => {
                    choice[m] = g;
                    current = bound;
                }
                None => return choice,
            }
        }
    }

    /// Decision nodes whose fingerprint differs from the one recorded with their evidence.
    pub fn stale_nodes(&self, graph: &AnpGraph) -> Vec<String> {
        // A certificate without the flag predates outcome labels, so its runs were
        // labelled per decision.
        let current = decision_fingerprints(graph, self.outcome_labels == Some(true));
        let mut stale: Vec<String> = current
            .iter()
            .filter(|(id, fp)| self.fingerprints.get(*id) != Some(*fp))
            .map(|(id, _)| id.clone())
            .collect();
        stale.extend(
            self.fingerprints
                .keys()
                .filter(|id| !current.contains_key(*id))
                .cloned(),
        );
        stale.sort();
        stale
    }

    /// Check the thresholds configured in `graph` against a target risk.
    ///
    /// A threshold between two grid points is evaluated at the lower one, and
    /// a module whose nodes differ is evaluated at its lowest threshold; both
    /// can only overstate the risk.
    pub fn check(&self, graph: &AnpGraph, epsilon: f64) -> RiskCheck {
        let configs: HashMap<&str, &serde_json::Value> = graph
            .nodes
            .iter()
            .map(|n| (n.id.as_str(), &n.config))
            .collect();
        let never = self.grid.len();
        let choice: Vec<usize> = self
            .modules
            .iter()
            .map(|nodes| {
                nodes
                    .iter()
                    .filter_map(|id| configs.get(id.as_str()))
                    .map(|config| {
                        if config.get("never_commit").and_then(|v| v.as_bool()) == Some(true) {
                            return never;
                        }
                        let threshold = config
                            .get("threshold")
                            .and_then(|v| v.as_f64())
                            .unwrap_or(DEFAULT_THRESHOLD);
                        self.grid
                            .partition_point(|&t| t <= threshold + 1e-12)
                            .saturating_sub(1)
                    })
                    .min()
                    .unwrap_or(never)
            })
            .collect();
        let bound = self.bound(&choice);
        let stale_nodes = self.stale_nodes(graph);
        RiskCheck {
            epsilon,
            bound,
            confidence: self.confidence(),
            pass: stale_nodes.is_empty() && bound <= epsilon,
            stale_nodes,
            thresholds: choice.iter().map(|&g| self.threshold(g)).collect(),
        }
    }

    /// Write the chosen thresholds into the decision nodes of `graph`.
    pub fn apply(&self, graph: &mut AnpGraph, selection: &Selection) {
        let chosen: HashMap<&str, Option<f64>> = self
            .modules
            .iter()
            .zip(&selection.choice)
            .flat_map(|(nodes, &g)| nodes.iter().map(move |n| (n.as_str(), self.threshold(g))))
            .collect();
        for node in &mut graph.nodes {
            // Only decisions have thresholds; a node that took the id of a removed
            // decision is left alone.
            if !is_decision(&node.node_type) {
                continue;
            }
            let Some(threshold) = chosen.get(node.id.as_str()) else {
                continue;
            };
            if !node.config.is_object() {
                node.config = serde_json::json!({});
            }
            let config = node.config.as_object_mut().expect("just ensured");
            match threshold {
                Some(t) => {
                    config.insert("threshold".into(), serde_json::json!(t));
                    config.remove("never_commit");
                }
                None => {
                    config.insert("never_commit".into(), serde_json::json!(true));
                }
            }
        }
    }

    /// Recertify after `edited` nodes changed, reusing the evidence the edit left intact.
    ///
    /// A run that avoids every edited node behaves exactly as before, and
    /// whether a run reaches an edited node is decided by unedited nodes. The
    /// old counts of the untouched routes are therefore kept, and `fresh` —
    /// labelled runs of the edited workflow, drawn from the traffic that
    /// reaches an edited node — covers the rest. `delta` is the additional
    /// failure probability spent on the new evidence.
    pub fn recertify(
        &self,
        graph: &AnpGraph,
        fresh: &[RunTrace],
        edited: &[String],
        delta: f64,
    ) -> Result<RiskCertificate, RiskError> {
        if !(delta > 0.0 && delta < 1.0) {
            return Err(RiskError::BadDelta);
        }
        // Old and fresh runs must count the same events as errors.
        if self.outcome_labels != Some(true) {
            if let Some(index) = fresh.iter().position(|t| t.failed) {
                return Err(RiskError::BadTrace {
                    index,
                    message: "run is labelled by its outcome, but the certificate counts wrong \
                              decisions as errors; label the fresh runs per decision, or issue a \
                              new certificate from runs labelled by their outcome"
                        .into(),
                });
            }
        }
        let fingerprints = decision_fingerprints(graph, self.outcome_labels == Some(true));
        let decisions: BTreeSet<&str> = fingerprints.keys().map(String::as_str).collect();
        // Decisions the edit removed count as edited: the runs through them changed.
        let removed: BTreeSet<&str> = self
            .fingerprints
            .keys()
            .map(String::as_str)
            .filter(|id| !decisions.contains(id))
            .collect();
        for node in edited {
            if !decisions.contains(node.as_str()) && !removed.contains(node.as_str()) {
                return Err(RiskError::UnknownNode(node.clone()));
            }
        }
        let listed: HashSet<&str> = edited.iter().map(String::as_str).collect();
        let unlisted: Vec<&str> = fingerprints
            .iter()
            .filter(|(id, fp)| {
                self.fingerprints.get(*id) != Some(*fp) && !listed.contains(id.as_str())
            })
            .map(|(id, _)| id.as_str())
            .collect();
        if !unlisted.is_empty() {
            return Err(RiskError::Other(format!(
                "these decision nodes changed or are new but are not listed as edited: {}",
                unlisted.join(", ")
            )));
        }
        validate_traces(fresh, &decisions, self.rule)?;
        let edited_set: HashSet<&str> = listed.iter().chain(removed.iter()).copied().collect();
        for (index, trace) in fresh.iter().enumerate() {
            if !trace
                .steps
                .iter()
                .any(|s| edited_set.contains(s.node.as_str()))
            {
                return Err(RiskError::BadTrace {
                    index,
                    message: "run does not pass through an edited node".into(),
                });
            }
        }
        let base = self
            .parts
            .iter()
            .find(|p| p.edited.is_empty())
            .ok_or_else(|| RiskError::Other("certificate has no sample of all traffic".into()))?;

        // Nodes added by the edit get a module of their own.
        // Decisions the edit removed leave their modules; a module may become empty.
        let mut modules: Vec<Vec<String>> = self
            .modules
            .iter()
            .map(|m| {
                m.iter()
                    .filter(|n| !removed.contains(n.as_str()))
                    .cloned()
                    .collect()
            })
            .collect();
        let known: HashSet<String> = modules.iter().flatten().cloned().collect();
        for node in fingerprints.keys().filter(|n| !known.contains(*n)) {
            modules.push(vec![node.clone()]);
        }
        let grow = modules.len() - self.modules.len();

        // Share of the traffic that can reach an edited node: runs whose recorded route
        // meets one, or meets a route an earlier edit already invalidated.
        let reaching: u64 = base
            .routes
            .iter()
            .filter(|r| r.stale || r.route.iter().any(|n| edited_set.contains(n.as_str())))
            .map(|r| r.runs)
            .sum();
        let share = clopper_pearson_upper(reaching, base.n, (delta / 2.0).ln());

        let mut parts: Vec<Part> = self.parts.clone();
        for part in &mut parts {
            for route in &mut part.routes {
                if route.route.iter().any(|n| edited_set.contains(n.as_str())) {
                    route.stale = true;
                }
                for _ in 0..grow {
                    route.errors.push(vec![0; options(&self.grid)]);
                    route.review.push(vec![0; options(&self.grid)]);
                }
            }
        }
        // The fresh evidence depends on the thresholds of the modules that can occur on a
        // route through the edit; this is a property of the graph, not of the sample.
        let reach = nodes_sharing_a_route(graph, &edited_set);
        let touched = modules
            .iter()
            .filter(|m| m.iter().any(|n| reach.contains(n)))
            .count();
        parts.push(Part {
            n: fresh.len() as u64,
            delta: delta / 2.0,
            spent: 0.0,
            exponent: touched.max(1) as u32,
            scale: share,
            edited: edited.to_vec(),
            routes: route_stats(fresh, &modules, &self.grid, self.rule),
        });
        // The share estimate spends the other half of delta. It is recorded on the base
        // part, whose own bound keeps the level it was certified at.
        if let Some(base) = parts.iter_mut().find(|p| p.edited.is_empty()) {
            base.spent += delta / 2.0;
        }

        // Every decision that changed is listed, so the graph's fingerprints are now
        // the certificate's.
        Ok(RiskCertificate {
            version: self.version,
            rule: self.rule,
            grid: self.grid.clone(),
            modules,
            fingerprints,
            outcome_labels: Some(self.outcome_labels == Some(true)),
            parts,
        })
    }
}

fn show_threshold(t: Option<f64>) -> String {
    t.map_or("never commit".to_string(), |t| format!("{:.3}", t))
}

impl RiskCertificate {
    /// Human-readable report of a selection.
    pub fn describe(&self, selection: &Selection) -> String {
        let mut out = String::new();
        out.push_str("  module                                   threshold     errors charged\n");
        for (m, nodes) in self.modules.iter().enumerate() {
            let g = selection.choice[m];
            let charged: u64 = self.parts.iter().map(|p| p.errors(m, g)).sum();
            let name = if nodes.len() == 1 {
                nodes[0].clone()
            } else {
                format!("{} (+{} more)", nodes[0], nodes.len() - 1)
            };
            out.push_str(&format!(
                "  {:<40} {:<13} {}\n",
                name,
                show_threshold(self.threshold(g)),
                charged
            ));
        }
        out.push_str(&format!(
            "  certified error rate <= {:.4} with probability >= {:.3}\n",
            selection.bound,
            self.confidence()
        ));
        out.push_str(&format!(
            "  estimated human review rate: {:.1}%",
            selection.review.min(1.0) * 100.0
        ));
        out
    }
}

impl fmt::Display for RiskCheck {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if !self.stale_nodes.is_empty() {
            return write!(
                f,
                "certificate is stale for: {} — recertify the traffic through them",
                self.stale_nodes.join(", ")
            );
        }
        write!(
            f,
            "certified error rate <= {:.4} (target {:.4}, probability >= {:.3})",
            self.bound, self.epsilon, self.confidence
        )
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::graph::spec::*;

    fn node(id: &str, node_type: &str, config: serde_json::Value) -> Node {
        Node {
            id: id.into(),
            node_type: node_type.into(),
            kind: NodeKind::Processor,
            config,
            inputs: vec![],
            outputs: vec![],
        }
    }

    fn edge(from: &str, port: &str, to: &str) -> Edge {
        Edge {
            id: format!("{}.{}->{}", from, port, to),
            from_node: from.into(),
            from_port: port.into(),
            to_node: to.into(),
            to_port: "default".into(),
        }
    }

    /// root routes to leaf_a or leaf_b; each leaf picks between two sinks.
    fn graph() -> AnpGraph {
        let decision = |q: &str| serde_json::json!({"question": q, "choices": ["a", "b"]});
        AnpGraph {
            version: GraphVersion::V0_1,
            metadata: GraphMetadata {
                name: "t".into(),
                description: String::new(),
            },
            nodes: vec![
                node("root", "decision", decision("which branch?")),
                node("fmt", "transform", serde_json::json!({})),
                node("leaf_a", "decision", decision("a?")),
                node("leaf_b", "decision", decision("b?")),
                node("sink", "console", serde_json::json!({})),
            ],
            edges: vec![
                edge("root", "a", "fmt"),
                edge("fmt", "default", "leaf_a"),
                edge("root", "b", "leaf_b"),
                edge("leaf_a", "a", "sink"),
                edge("leaf_b", "a", "sink"),
            ],
        }
    }

    fn run(steps: &[(&str, f64, bool)]) -> RunTrace {
        RunTrace {
            steps: steps
                .iter()
                .map(|&(node, confidence, correct)| Step {
                    node: node.into(),
                    confidence,
                    correct,
                })
                .collect(),
            failed: false,
        }
    }

    /// 1000 runs: 2% confident errors at the root that leaf_a would have caught,
    /// 3% low-confidence errors at leaf_b, the rest correct.
    fn traces() -> Vec<RunTrace> {
        let mut out = Vec::new();
        for i in 0..1000 {
            out.push(match i % 100 {
                0 | 1 => run(&[("root", 0.99, false), ("leaf_a", 0.30, false)]),
                2..=4 => run(&[("root", 0.92, true), ("leaf_b", 0.55, false)]),
                5..=49 => run(&[("root", 0.95, true), ("leaf_a", 0.90, true)]),
                _ => run(&[("root", 0.97, true), ("leaf_b", 0.85, true)]),
            });
        }
        out
    }

    #[test]
    fn clopper_pearson_matches_reference_values() {
        // Reference values computed with scipy.stats.beta.isf(alpha, k + 1, n - k).
        let cases = [
            (0u64, 4000u64, 1e-17f64, 0.00973825968990836),
            (5, 4000, 1e-17, 0.013525215079909383),
            (50, 4000, 1e-3, 0.0189238531659666),
            (0, 100, 0.05, 0.029513049607039932),
        ];
        for (k, n, alpha, expected) in cases {
            let got = clopper_pearson_upper(k, n, alpha.ln());
            assert!(
                (got - expected).abs() < 1e-9,
                "{k}/{n}: {got} vs {expected}"
            );
        }
        assert_eq!(clopper_pearson_upper(10, 10, (0.05f64).ln()), 1.0);
    }

    #[test]
    fn min_rule_sees_downstream_rescue() {
        let g = graph();
        let fd = certify(&g, &traces(), Rule::FirstError, Granularity::Node, 0.1).unwrap();
        let min = certify(&g, &traces(), Rule::Min, Granularity::Node, 0.1).unwrap();
        // Modules are sorted by node id: leaf_a, leaf_b, root. Threshold 0.5 everywhere.
        let half = GRID.iter().position(|&t| t == 0.5).unwrap();
        let count =
            |c: &RiskCertificate| -> u64 { (0..3).map(|m| c.parts[0].errors(m, half)).sum() };
        // First-error charging: the 20 root errors commit (0.99) plus the 30 leaf_b errors.
        assert_eq!(count(&fd), 50);
        // Least-confident charging: the root errors are charged to leaf_a (0.30), which escalates.
        assert_eq!(count(&min), 30);
        assert!(min.bound(&[half; 3]) < fd.bound(&[half; 3]));
    }

    #[test]
    fn min_rule_breaks_ties_towards_the_first_error() {
        let g = graph();
        // Both nodes are fully confident; leaf_b is the one that is wrong.
        let tied = vec![run(&[("root", 1.0, true), ("leaf_b", 1.0, false)]); 10];
        let cert = certify(&g, &tied, Rule::Min, Granularity::Node, 0.1).unwrap();
        let top = GRID.len() - 1;
        let leaf_b = cert.modules.iter().position(|m| m[0] == "leaf_b").unwrap();
        let root = cert.modules.iter().position(|m| m[0] == "root").unwrap();
        assert_eq!(cert.parts[0].errors(leaf_b, top), 10);
        assert_eq!(cert.parts[0].errors(root, top), 0);
    }

    #[test]
    fn outcome_labels_charge_the_least_confident_decision() {
        let g = graph();
        // Nothing says which decision was wrong, only that the run failed.
        let judged: RunTrace = serde_json::from_str(
            r#"{"steps": [{"node": "root", "confidence": 0.9},
                {"node": "leaf_b", "confidence": 0.6}], "failed": true}"#,
        )
        .unwrap();
        let cert = certify(
            &g,
            &vec![judged.clone(); 10],
            Rule::Min,
            Granularity::Node,
            0.1,
        )
        .unwrap();
        let leaf_b = cert.modules.iter().position(|m| m[0] == "leaf_b").unwrap();
        let root = cert.modules.iter().position(|m| m[0] == "root").unwrap();
        assert_eq!(cert.parts[0].errors(leaf_b, 0), 10);
        assert_eq!(cert.parts[0].errors(root, 0), 0);

        // Ties go to the earliest decision, and the label survives a round trip.
        let mut tied = judged.clone();
        tied.steps[0].confidence = 0.6;
        let tied: RunTrace = serde_json::from_str(&serde_json::to_string(&tied).unwrap()).unwrap();
        let cert = certify(&g, &vec![tied; 10], Rule::Min, Granularity::Node, 0.1).unwrap();
        assert_eq!(cert.parts[0].errors(root, 0), 10);
        assert_eq!(cert.parts[0].errors(leaf_b, 0), 0);

        // The first-error rule has no decision to blame.
        let refused = certify(&g, &[judged], Rule::FirstError, Granularity::Node, 0.1);
        assert!(matches!(refused, Err(RiskError::BadTrace { index: 0, .. })));
    }

    #[test]
    fn fine_tail_separates_saturated_confidences() {
        let g = graph();
        // A language-model-like node: every answer is near 1, the wrong ones slightly less so.
        let mut runs = Vec::new();
        for i in 0..2000 {
            runs.push(if i % 20 == 0 {
                run(&[("root", 0.9995, false), ("leaf_a", 0.99995, true)])
            } else {
                run(&[("root", 0.9999995, true), ("leaf_a", 0.9999995, true)])
            });
        }
        let coarse = certify(&g, &runs, Rule::Min, Granularity::Global, 0.1).unwrap();
        let grid: Vec<f64> = GRID.iter().chain(&FINE_TAIL).copied().collect();
        let fine = certify_on_grid(&g, &runs, Rule::Min, Granularity::Global, 0.1, &grid).unwrap();
        // 5% of the runs are wrong at 0.9995: the default grid cannot exclude them, the tail can.
        let coarse_pick = coarse.optimize(0.02).unwrap();
        assert_eq!(coarse_pick.choice, vec![GRID.len()]);
        let fine_pick = fine.optimize(0.02).unwrap();
        assert_eq!(fine.threshold(fine_pick.choice[0]), Some(0.9999));
        assert!(fine_pick.review < 0.06);
        assert!(
            certify_on_grid(&g, &runs, Rule::Min, Granularity::Global, 0.1, &[0.5, 0.2]).is_err()
        );
    }

    #[test]
    fn optimize_respects_the_budget_and_is_feasible() {
        let cert = certify(&graph(), &traces(), Rule::Min, Granularity::Node, 0.1).unwrap();
        for eps in [0.001, 0.02, 0.05, 0.2] {
            let sel = cert.optimize(eps).unwrap();
            assert!(sel.bound <= eps, "eps {eps}: bound {}", sel.bound);
        }
        // A tiny budget forces every module to never commit.
        let strict = cert.optimize(0.001).unwrap();
        assert!(strict.choice.iter().all(|&g| g == GRID.len()));
        assert_eq!(strict.bound, 0.0);
        // A generous budget lets every node commit freely.
        let loose = cert.optimize(0.2).unwrap();
        assert!(loose.review < 0.05);
        // More budget never costs more review.
        let mid = cert.optimize(0.05).unwrap();
        assert!(mid.review <= cert.optimize(0.02).unwrap().review + 1e-12);
    }

    #[test]
    fn exact_optimum_beats_every_shared_threshold() {
        let cert = certify(&graph(), &traces(), Rule::Min, Granularity::Node, 0.1).unwrap();
        let sel = cert.optimize(0.05).unwrap();
        for g in 0..=GRID.len() {
            let shared = [g; 3];
            if cert.bound(&shared) <= 0.05 {
                let review: f64 = (0..3).map(|m| cert.review_rate(m, g)).sum();
                assert!(sel.review <= review + 1e-12);
            }
        }
    }

    #[test]
    fn granularity_groups_nodes() {
        let g = graph();
        let level = certify(&g, &traces(), Rule::Min, Granularity::Level, 0.1).unwrap();
        assert_eq!(level.modules, vec![vec!["root"], vec!["leaf_a", "leaf_b"]]);
        let global = certify(&g, &traces(), Rule::Min, Granularity::Global, 0.1).unwrap();
        assert_eq!(global.modules.len(), 1);
        // Fewer modules: smaller union bound, so the same thresholds certify a lower risk.
        let node = certify(&g, &traces(), Rule::Min, Granularity::Node, 0.1).unwrap();
        let half = GRID.iter().position(|&t| t == 0.5).unwrap();
        assert!(global.bound(&[half]) < level.bound(&[half; 2]));
        assert!(level.bound(&[half; 2]) < node.bound(&[half; 3]));
    }

    #[test]
    fn check_reads_thresholds_from_the_graph() {
        let mut g = graph();
        let cert = certify(&g, &traces(), Rule::Min, Granularity::Level, 0.1).unwrap();
        let sel = cert.optimize(0.05).unwrap();
        cert.apply(&mut g, &sel);
        let check = cert.check(&g, 0.05);
        assert!(check.pass, "{check}");
        assert!((check.bound - sel.bound).abs() < 1e-12);
        // Thresholds are tunable: changing them never makes the certificate stale.
        assert!(check.stale_nodes.is_empty());

        // Lowering a threshold below what was certified fails the check.
        for n in &mut g.nodes {
            if n.node_type == "decision" {
                n.config["threshold"] = serde_json::json!(0.0);
                n.config.as_object_mut().unwrap().remove("never_commit");
            }
        }
        assert!(!cert.check(&g, 0.05).pass);
    }

    #[test]
    fn edits_make_only_the_touched_nodes_stale() {
        let g = graph();
        let cert = certify(&g, &traces(), Rule::Min, Granularity::Node, 0.1).unwrap();

        let mut model_swap = g.clone();
        model_swap.nodes[3].config["model"] = serde_json::json!("other");
        assert_eq!(cert.stale_nodes(&model_swap), vec!["leaf_b"]);

        // Inserting a decision below a port changes the routing of the node above it.
        let mut inserted = g.clone();
        inserted.nodes.push(node(
            "extra",
            "decision",
            serde_json::json!({"question": "x", "choices": ["a", "b"]}),
        ));
        inserted.edges.push(edge("leaf_b", "b", "extra"));
        assert_eq!(cert.stale_nodes(&inserted), vec!["extra", "leaf_b"]);

        // Editing a node no decision is fed through leaves the certificate valid.
        let mut cosmetic = g.clone();
        cosmetic.nodes[4].config["prefix"] = serde_json::json!("> ");
        assert!(cert.stale_nodes(&cosmetic).is_empty());
    }

    #[test]
    fn edits_to_what_a_decision_is_fed_through_make_it_stale() {
        let g = graph();
        let cert = certify(&g, &traces(), Rule::Min, Granularity::Node, 0.1).unwrap();

        // fmt prepares the input of leaf_a: changing it changes what leaf_a decides on.
        let mut reworded = g.clone();
        reworded.nodes[1].config["mappings"] = serde_json::json!({"text": "summary"});
        assert_eq!(cert.stale_nodes(&reworded), vec!["leaf_a"]);

        // The same holds for a step put in front of a decision ...
        let mut inserted = g.clone();
        inserted
            .nodes
            .push(node("clean", "sanitize", serde_json::json!({})));
        inserted.edges.retain(|e| e.to_node != "leaf_b");
        inserted.edges.push(edge("root", "b", "clean"));
        inserted.edges.push(edge("clean", "default", "leaf_b"));
        assert_eq!(cert.stale_nodes(&inserted), vec!["leaf_b"]);

        // ... and for a second input wired into it. One that comes from outside the
        // decisions also makes leaf_b run on every run, which changes the routes
        // through root as well.
        let mut context = g.clone();
        context
            .nodes
            .push(node("notes", "memory", serde_json::json!({})));
        context.edges.push(edge("notes", "default", "leaf_b"));
        assert_eq!(cert.stale_nodes(&context), vec!["leaf_b", "root"]);

        // Where the input comes from is the deployment's business, not the graph's.
        let mut served = g.clone();
        served.nodes.push(Node {
            kind: NodeKind::Service,
            ..node("api", "http_server", serde_json::json!({"port": 8080}))
        });
        served.edges.push(edge("api", "default", "root"));
        let cert = certify(&served, &traces(), Rule::Min, Granularity::Node, 0.1).unwrap();
        served.nodes[5].config["port"] = serde_json::json!(9090);
        assert!(cert.stale_nodes(&served).is_empty());
    }

    #[test]
    fn outcome_labels_make_the_processing_after_a_decision_part_of_it() {
        let mut g = graph();
        g.nodes[4].kind = NodeKind::Sink;
        g.nodes.push(node(
            "answer",
            "template",
            serde_json::json!({"template": "{{a}}"}),
        ));
        g.edges.retain(|e| e.from_node != "leaf_a");
        g.edges.push(edge("leaf_a", "a", "answer"));
        g.edges.push(edge("answer", "default", "sink"));
        let mut reworded = g.clone();
        reworded.nodes[5].config["template"] = serde_json::json!("Answer: {{a}}");
        let mut cosmetic = g.clone();
        cosmetic.nodes[4].config["prefix"] = serde_json::json!("> ");

        // With a label per decision, what happens after the last decision cannot
        // change which runs are errors.
        let by_route = certify(&g, &traces(), Rule::Min, Granularity::Node, 0.1).unwrap();
        assert_eq!(by_route.outcome_labels, Some(false));
        assert!(by_route.stale_nodes(&reworded).is_empty());

        // Judged by its result, a run through leaf_a can now fail where it passed.
        let mut judged = traces();
        for t in judged
            .iter_mut()
            .filter(|t| t.steps.iter().any(|s| !s.correct))
        {
            t.failed = true;
            for step in &mut t.steps {
                step.correct = true;
            }
        }
        let by_outcome = certify(&g, &judged, Rule::Min, Granularity::Node, 0.1).unwrap();
        assert_eq!(by_outcome.outcome_labels, Some(true));
        assert_eq!(by_outcome.stale_nodes(&reworded), vec!["leaf_a"]);
        // The sink only delivers the result.
        assert!(by_outcome.stale_nodes(&cosmetic).is_empty());
        let stored: RiskCertificate =
            serde_json::from_str(&serde_json::to_string(&by_outcome).unwrap()).unwrap();
        assert_eq!(stored.stale_nodes(&reworded), vec!["leaf_a"]);

        // Old and fresh runs must be labelled alike.
        let fresh = vec![RunTrace {
            failed: true,
            ..run(&[("root", 0.95, true), ("leaf_a", 0.9, true)])
        }];
        let mixed = by_route.recertify(&reworded, &fresh, &["leaf_a".to_string()], 0.05);
        assert!(matches!(mixed, Err(RiskError::BadTrace { index: 0, .. })));
        let next = by_outcome
            .recertify(&reworded, &fresh, &["leaf_a".to_string()], 0.05)
            .unwrap();
        assert_eq!(next.outcome_labels, Some(true));
        assert!(next.stale_nodes(&reworded).is_empty());
    }

    #[test]
    fn processing_that_routes_belongs_to_the_decision_before_it() {
        // root.a goes through a conditional that sends some runs to leaf_a and ends
        // the others; changing it changes which runs reach leaf_a, so root is edited.
        let mut g = graph();
        g.nodes[1] = node("fmt", "conditional", serde_json::json!({"field": "deep"}));
        g.edges.push(edge("fmt", "done", "sink"));
        let cert = certify(&g, &traces(), Rule::Min, Granularity::Node, 0.1).unwrap();
        assert_eq!(cert.outcome_labels, Some(false));
        let mut rerouted = g.clone();
        rerouted.nodes[1].config["field"] = serde_json::json!("shallow");
        assert_eq!(cert.stale_nodes(&rerouted), vec!["leaf_a", "root"]);

        // Recertifying for leaf_a alone would miss the runs the conditional now sends
        // there, and is refused.
        let fresh = vec![run(&[("root", 0.95, true), ("leaf_a", 0.9, true)]); 50];
        let partial = cert.recertify(&rerouted, &fresh, &["leaf_a".to_string()], 0.05);
        assert!(matches!(partial, Err(RiskError::Other(ref m)) if m.contains("root")));
        let all = ["leaf_a".to_string(), "root".to_string()];
        let next = cert.recertify(&rerouted, &fresh, &all, 0.05).unwrap();
        assert!(next.stale_nodes(&rerouted).is_empty());
    }

    #[test]
    fn outcome_labels_cover_what_feeds_the_result_and_not_the_escalation() {
        // The answer is written from leaf_a's choice and from a draft computed from the
        // request; escalated runs from leaf_a go to a review template.
        let mut g = graph();
        g.nodes[4].kind = NodeKind::Sink;
        g.nodes.push(Node {
            kind: NodeKind::Source,
            ..node("request", "env", serde_json::json!({}))
        });
        g.nodes.push(node(
            "draft",
            "llm_call",
            serde_json::json!({"prompt": "p"}),
        ));
        g.nodes.push(node(
            "answer",
            "template",
            serde_json::json!({"template": "t"}),
        ));
        g.nodes.push(node(
            "review",
            "template",
            serde_json::json!({"template": "r"}),
        ));
        g.edges.retain(|e| e.from_node != "leaf_a");
        g.edges.push(edge("request", "default", "root"));
        g.edges.push(edge("request", "default", "draft"));
        g.edges.push(edge("draft", "default", "answer"));
        g.edges.push(edge("leaf_a", "a", "answer"));
        g.edges.push(edge("answer", "default", "sink"));
        g.edges.push(edge("leaf_a", "uncertain", "review"));
        g.edges.push(edge("review", "default", "sink"));
        let succeeded: RunTrace = serde_json::from_str(
            r#"{"steps": [{"node": "root", "confidence": 0.9},
                {"node": "leaf_a", "confidence": 0.8}]}"#,
        )
        .unwrap();
        // No run failed and no decision is labelled: judged by outcome, to be safe.
        let cert = certify(&g, &vec![succeeded; 20], Rule::Min, Granularity::Node, 0.1).unwrap();
        assert_eq!(cert.outcome_labels, Some(true));

        let mut reworded = g.clone();
        reworded.nodes[7].config["template"] = serde_json::json!("t2");
        let mut redrafted = g.clone();
        redrafted.nodes[6].config["prompt"] = serde_json::json!("p2");
        let mut unwired = g.clone();
        unwired.edges.retain(|e| e.from_node != "draft");
        let mut ticket = g.clone();
        ticket.nodes[8].config["template"] = serde_json::json!("r2");
        // The answer runs on every run, since the draft always reaches it.
        assert_eq!(cert.stale_nodes(&reworded), vec!["leaf_a", "root"]);
        assert_eq!(cert.stale_nodes(&redrafted), vec!["leaf_a", "root"]);
        assert_eq!(cert.stale_nodes(&unwired), vec!["leaf_a", "root"]);
        // Escalated runs are not errors, whatever the ticket says.
        assert!(cert.stale_nodes(&ticket).is_empty());
    }

    #[test]
    fn recertify_counts_removed_decisions_as_edited() {
        let g = graph();
        let cert = certify(&g, &traces(), Rule::Min, Granularity::Node, 0.05).unwrap();
        let mut renamed = g.clone();
        renamed.nodes[0].id = "root2".into();
        for e in renamed.edges.iter_mut().filter(|e| e.from_node == "root") {
            e.from_node = "root2".into();
        }
        let stale = cert.stale_nodes(&renamed);
        assert_eq!(stale, vec!["leaf_a", "leaf_b", "root", "root2"]);

        let fresh: Vec<RunTrace> = (0..400)
            .map(|i| match i % 2 {
                0 => run(&[("root2", 0.95, true), ("leaf_a", 0.9, true)]),
                _ => run(&[("root2", 0.95, true), ("leaf_b", 0.9, true)]),
            })
            .collect();
        // The new root must be listed ...
        let leaves = ["leaf_a".to_string(), "leaf_b".to_string()];
        assert!(cert.recertify(&renamed, &fresh, &leaves, 0.05).is_err());
        // ... and the list verify prints, removed node included, is accepted. Every old
        // route went through the removed root, so none of the old evidence is kept.
        let next = cert.recertify(&renamed, &fresh, &stale, 0.05).unwrap();
        assert!(next.stale_nodes(&renamed).is_empty());
        assert!(next.parts[0].routes.iter().all(|r| r.stale));
    }

    #[test]
    fn a_wired_port_other_than_the_default_routes_and_fan_out_does_not() {
        let mut g = graph();
        g.nodes
            .push(node("check", "transform", serde_json::json!({})));
        g.edges.retain(|e| e.to_node != "leaf_b");
        g.edges.push(edge("root", "b", "check"));
        g.edges.push(edge("check", "valid", "leaf_b"));
        let cert = certify(&g, &traces(), Rule::Min, Granularity::Node, 0.1).unwrap();
        // Runs the node does not send to its wired port stop there: root owns it.
        let mut edited = g.clone();
        edited.nodes.last_mut().unwrap().config["mappings"] = serde_json::json!({"x": "y"});
        assert_eq!(cert.stale_nodes(&edited), vec!["leaf_b", "root"]);

        // A tap on the default port passes every run on: only the next decision's
        // input changed.
        let mut g = graph();
        g.nodes
            .push(node("tap", "transform", serde_json::json!({})));
        g.nodes.push(Node {
            kind: NodeKind::Sink,
            ..node("audit", "log", serde_json::json!({}))
        });
        g.edges.retain(|e| e.to_node != "leaf_b");
        g.edges.push(edge("root", "b", "tap"));
        g.edges.push(edge("tap", "default", "leaf_b"));
        g.edges.push(edge("tap", "default", "audit"));
        let cert = certify(&g, &traces(), Rule::Min, Granularity::Node, 0.1).unwrap();
        let mut edited = g.clone();
        edited.nodes[g.nodes.len() - 2].config["mappings"] = serde_json::json!({"x": "y"});
        assert_eq!(cert.stale_nodes(&edited), vec!["leaf_b"]);
    }

    #[test]
    fn certificates_without_the_labelling_flag_still_load() {
        let cert = certify(&graph(), &traces(), Rule::Min, Granularity::Node, 0.1).unwrap();
        let mut json: serde_json::Value = serde_json::to_value(&cert).unwrap();
        json.as_object_mut().unwrap().remove("outcome_labels");
        let old: RiskCertificate = serde_json::from_value(json).unwrap();
        assert_eq!(old.outcome_labels, None);
        // Certificates before the flag were issued from runs labelled per decision.
        assert!(old.stale_nodes(&graph()).is_empty());
        let fresh = vec![RunTrace {
            failed: true,
            ..run(&[("root", 0.95, true), ("leaf_b", 0.9, true)])
        }];
        let mut edited = graph();
        edited.nodes[3].config["model"] = serde_json::json!("other");
        assert!(old
            .recertify(&edited, &fresh, &["leaf_b".to_string()], 0.05)
            .is_err());
        let fresh = vec![run(&[("root", 0.95, true), ("leaf_b", 0.9, true)])];
        let next = old
            .recertify(&edited, &fresh, &["leaf_b".to_string()], 0.05)
            .unwrap();
        assert_eq!(next.outcome_labels, Some(false));
    }

    #[test]
    fn recertify_reuses_untouched_routes() {
        let g = graph();
        let cert = certify(&g, &traces(), Rule::Min, Granularity::Node, 0.05).unwrap();

        let mut edited = g.clone();
        edited.nodes[3].config["model"] = serde_json::json!("better");
        assert!(!cert.check(&edited, 0.1).pass);

        // The new leaf_b is always right; label 200 runs of the traffic through it.
        let fresh: Vec<RunTrace> = (0..200)
            .map(|_| run(&[("root", 0.95, true), ("leaf_b", 0.9, true)]))
            .collect();
        let next = cert
            .recertify(&edited, &fresh, &["leaf_b".to_string()], 0.05)
            .unwrap();
        assert!(next.stale_nodes(&edited).is_empty());
        assert_eq!(next.parts.len(), 2);
        assert!((next.confidence() - 0.9).abs() < 1e-12);
        // The failure probability of the share estimate must not loosen the old bound.
        assert_eq!(next.parts[0].delta, cert.parts[0].delta);
        assert_eq!(
            next.parts[0].upper(3, options(&GRID)),
            cert.parts[0].upper(3, options(&GRID))
        );
        // A second edit spends its own failure probability on top.
        let again = next
            .recertify(&edited, &fresh, &["leaf_b".to_string()], 0.02)
            .unwrap();
        assert!((again.confidence() - 0.88).abs() < 1e-12);
        assert_eq!(again.parts[0].delta, cert.parts[0].delta);

        // Routes through leaf_b are dropped from the old evidence, the others are kept.
        let old = &next.parts[0];
        assert!(old
            .routes
            .iter()
            .all(|r| r.stale == r.route.contains(&"leaf_b".to_string())));
        // Routes through leaf_b can meet root and leaf_b but never leaf_a.
        assert_eq!(next.parts[1].exponent, 2);
        // The fresh part is weighted by the traffic share of leaf_b (about 53%).
        let share = next.parts[1].scale;
        assert!(share > 0.53 && share < 0.60, "share {share}");

        let half = GRID.iter().position(|&t| t == 0.5).unwrap();
        // leaf_b's 30 errors are gone; only the rescued root errors remain, and leaf_a escalates them.
        let total: u64 = (0..3).map(|m| next.parts[0].errors(m, half)).sum();
        assert_eq!(total, 0);
        assert!(next.optimize(0.05).unwrap().bound <= 0.05);

        // Fresh runs must come from the edited traffic.
        let wrong = vec![run(&[("root", 0.9, true), ("leaf_a", 0.9, true)])];
        assert!(cert
            .recertify(&edited, &wrong, &["leaf_b".to_string()], 0.05)
            .is_err());
    }

    /// The example under examples/certify holds real model outputs (CLINC150) and
    /// reference numbers computed by the independent Python implementation.
    #[test]
    fn matches_the_reference_implementation_on_real_traces() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/certify");
        let read = |name: &str| std::fs::read_to_string(dir.join(name)).unwrap();
        let graph = crate::graph::loader::load_from_str(&read("workflow.anp.json")).unwrap();
        let traces: Vec<RunTrace> = read("traces.jsonl")
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect();
        let reference: serde_json::Value = serde_json::from_str(&read("reference.json")).unwrap();
        assert_eq!(traces.len() as u64, reference["n"].as_u64().unwrap());
        assert_eq!(
            GRID.len() as u64 + 1,
            reference["grid_options"].as_u64().unwrap()
        );
        let at_07 = GRID.iter().position(|&t| t == 0.7).unwrap();

        for (label, granularity) in [
            ("level", Granularity::Level),
            ("node", Granularity::Node),
            ("global", Granularity::Global),
        ] {
            let cert = certify(&graph, &traces, Rule::Min, granularity, 0.1).unwrap();
            let expect = &reference[label];
            let shared = vec![at_07; cert.modules.len()];
            let errors: u64 = (0..cert.modules.len())
                .map(|m| cert.parts[0].errors(m, at_07))
                .sum();
            assert_eq!(errors, expect["errors_at_0.7"].as_u64().unwrap(), "{label}");
            let bound = expect["bound_at_0.7"].as_f64().unwrap();
            assert!((cert.bound(&shared) - bound).abs() < 1e-9, "{label}");

            let best = cert.optimize(0.05).unwrap();
            let review = expect["optimal_review_at_0.05"].as_f64().unwrap();
            assert!(
                (best.review - review).abs() < 1e-9,
                "{label}: {}",
                best.review
            );
            assert!(best.bound <= 0.05);
        }

        let fd = certify(&graph, &traces, Rule::FirstError, Granularity::Level, 0.1).unwrap();
        let errors: u64 = (0..fd.modules.len())
            .map(|m| fd.parts[0].errors(m, at_07))
            .sum();
        assert_eq!(
            errors,
            reference["first_error_level_errors_at_0.7"]
                .as_u64()
                .unwrap()
        );

        // Edit one leaf model: only that node goes stale, and 300 fresh runs restore the check.
        let edited =
            crate::graph::loader::load_from_str(&read("workflow_edited.anp.json")).unwrap();
        let cert = certify(&graph, &traces, Rule::Min, Granularity::Level, 0.1).unwrap();
        assert_eq!(cert.stale_nodes(&edited), vec!["intent_banking"]);
        let fresh: Vec<RunTrace> = read("fresh_intent_banking.jsonl")
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect();
        let next = cert
            .recertify(&edited, &fresh, &["intent_banking".to_string()], 0.05)
            .unwrap();
        let mut tuned = edited.clone();
        let selection = next.optimize(0.05).unwrap();
        next.apply(&mut tuned, &selection);
        assert!(next.check(&tuned, 0.05).pass);
        assert!(selection.review < 0.6);
    }

    #[test]
    fn rejects_bad_input() {
        let g = graph();
        assert!(matches!(
            certify(&g, &[], Rule::Min, Granularity::Node, 0.1),
            Err(RiskError::NoTraces)
        ));
        let unknown = vec![run(&[("nope", 0.5, true)])];
        assert!(certify(&g, &unknown, Rule::Min, Granularity::Node, 0.1).is_err());
        let range = vec![run(&[("root", 1.5, true)])];
        assert!(certify(&g, &range, Rule::Min, Granularity::Node, 0.1).is_err());
        assert!(certify(&g, &traces(), Rule::Min, Granularity::Node, 0.0).is_err());
        let cert = certify(&g, &traces(), Rule::Min, Granularity::Node, 0.1).unwrap();
        assert!(cert.optimize(0.0).is_err());
    }

    #[test]
    fn certificate_round_trips_through_json() {
        let cert = certify(&graph(), &traces(), Rule::Min, Granularity::Level, 0.1).unwrap();
        let json = serde_json::to_string(&cert).unwrap();
        let back: RiskCertificate = serde_json::from_str(&json).unwrap();
        let sel = cert.optimize(0.05).unwrap();
        assert_eq!(back.optimize(0.05).unwrap().choice, sel.choice);
        assert!((back.bound(&sel.choice) - sel.bound).abs() < 1e-15);
    }
}
