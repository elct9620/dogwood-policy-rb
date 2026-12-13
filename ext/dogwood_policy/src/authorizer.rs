//! `DogwoodPolicy::Authorizer`: the live authorizer of `dogwood-ops` 1.2.1
//! (`dogwood_ops::LiveAuthorizer`, Apache-2.0) over `dogwood_language::Authorizer`, built from a
//! policy set already lowered rather than from its sources, which `LiveAuthorizer::new` parses
//! and lowers again. Its event checks and event builder are private there, so they are copied
//! here as written; the tests hold every decision and message to that original.

use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Mutex,
};

use dogwood_ops::{
    dogwood_language::{self, Decision, Event, EventBuilder, LoweredPolicySet},
    fail_closed::fail_closed,
    live::to_value,
    AuthorizerDecision, EventInput, OpError, Verdict,
};
use magnus::{function, method, Error, Module, Object, RModule, Ruby};

use crate::{
    authorizer_decision::RAuthorizerDecision,
    error::{self, AUTHORIZER_ERROR, EVENT_ERROR},
    event::{self, EventWrapper},
    lowered_policy_set::RLoweredPolicySet,
    utils::{on_core_stack, UtcTime},
};

// ─── event building ──────────────────────────────────────────────────

/// Build a frontend [`Event`] from the host's input, for the action `action`
/// (its namespace and bare id, as the schema declares them).
///
/// The action and every entity reference go through a structured `*_for`
/// builder method, so ids are never re-split and are escaped canonically
/// exactly once at the Cedar boundary.
fn build_event(input: &EventInput, action: &ActionParts) -> Result<Event, String> {
    let namespace: Vec<&str> = action.namespace.iter().map(String::as_str).collect();
    let mut builder: EventBuilder =
        Event::builder_for(&namespace, &action.id, &input.kind).timestamp(input.timestamp);

    if let Some(p) = &input.principal {
        builder = builder.principal_for(&p.ty, &p.id);
    }
    if let Some(r) = &input.resource {
        builder = builder.resource_for(&r.ty, &r.id);
    }

    for (group, fields) in &input.logged {
        for (name, value) in fields {
            // Depth 1: in a `.log` trace the group is itself a record value at
            // depth 0, so its fields sit at 1. Counting the same way keeps the
            // live and replay limits identical.
            builder = builder.field(group, name, to_value(value, 1)?);
        }
    }
    for (group, fields) in &input.context {
        for (name, value) in fields {
            // Depth 1, as for `logged` above.
            builder = builder.request_context(group, name, to_value(value, 1)?);
        }
    }

    for entity in &input.entities {
        // `entity_for` merges on repeat, so attributes and parents for the
        // same (ty, id) compose across the two calls.
        let attrs = entity
            .attrs
            .iter()
            .map(|(name, value)| to_value(value, 0).map(|v| (name.as_str(), v)))
            .collect::<Result<Vec<_>, _>>()?;
        builder = builder.entity_for(&entity.ty, &entity.id, attrs);

        if !entity.parents.is_empty() {
            let parents: Vec<(&str, &str)> = entity
                .parents
                .iter()
                .map(|p| (p.ty.as_str(), p.id.as_str()))
                .collect();
            builder = builder.parents_for(&entity.ty, &entity.id, parents);
        }
    }

    Ok(builder.build())
}

// ─── the event surface an instance accepts ───────────────────────────

/// What identifies an event, as an event envelope does: its action, its kind and when it
/// happened. The checks read only these, however the event was given.
#[derive(Clone, Copy)]
struct EventEnvelope<'a> {
    /// The fully qualified action id.
    action: &'a str,
    kind: &'a str,
    timestamp: i64,
}

/// An action's namespace (the `Action` segment included) and bare id, as the
/// schema declares them.
#[derive(PartialEq, Eq)]
struct ActionParts {
    namespace: Vec<String>,
    id: String,
}

impl ActionParts {
    /// The action's Cedar uid, `Drupe::Action::"Read"` — unambiguous where
    /// the joined qualified id is not.
    fn uid(&self) -> String {
        let id = serde_json::Value::String(self.id.clone());
        format!("`{}::{id}`", self.namespace.join("::"))
    }
}

/// The `(action, kind)` surface a lowered policy set derives — what an inbound
/// event is checked against.
///
/// The engine itself fails an undeclared `(action, kind)` closed, but with a
/// terse cause; capturing the surface at lowering time lets
/// [`RAuthorizer::is_authorized`] reject such an event up front, with the
/// declared actions or kinds listed.
struct EventSurface {
    /// Every action, **fully qualified id -> its parts**
    /// (`"Drupe::Action::Read" -> (["Drupe", "Action"], "Read")`). The parts
    /// are kept so the event is built from them: re-splitting the qualified id
    /// on `::` is wrong for the (legal, if rare) id containing `:` or `::`.
    actions: BTreeMap<String, ActionParts>,
    /// Every declared event kind, decision points and history-only alike.
    kinds: BTreeSet<String>,
    /// The subset of [`kinds`](Self::kinds) that are decision points, in the
    /// schema's own order.
    decision_kinds: Vec<String>,
}

impl EventSurface {
    /// Read the surface off a lowered set. `event_signatures` yields one entry
    /// per derived `(action, kind)`; the qualified id is the signature's
    /// namespace (which already carries the trailing `Action` segment) joined
    /// onto its action id.
    ///
    /// Two distinct actions can join to the same qualified id, because Cedar
    /// permits `::` inside an action id: `"Action::Read"` in `Drupe` and
    /// `"Read"` in `Drupe::Action` are both `Drupe::Action::Action::Read`. Such
    /// a schema is rejected, naming both, rather than one action silently
    /// shadowing the other. (The same action recurring once per kind is not a
    /// collision: its parts are identical.)
    fn of(lowered: &LoweredPolicySet) -> Result<EventSurface, String> {
        let mut actions: BTreeMap<String, ActionParts> = BTreeMap::new();
        let mut kinds = BTreeSet::new();
        for sig in lowered.event_signatures() {
            let mut qualified = String::new();
            for segment in sig.namespace() {
                qualified.push_str(segment);
                qualified.push_str("::");
            }
            qualified.push_str(sig.action());
            let parts = ActionParts {
                namespace: sig.namespace().iter().map(|s| s.to_string()).collect(),
                id: sig.action().to_string(),
            };
            match actions.get(&qualified) {
                Some(prev) if *prev != parts => {
                    return Err(format!(
                        "actions {} and {} both have the qualified id `{qualified}`, so an \
                         event naming it is ambiguous. Rename one of them",
                        prev.uid(),
                        parts.uid(),
                    ));
                }
                Some(_) => {}
                None => {
                    actions.insert(qualified, parts);
                }
            }
            kinds.insert(sig.kind().to_string());
        }
        Ok(EventSurface {
            actions,
            kinds,
            decision_kinds: lowered.decision_kinds().map(str::to_string).collect(),
        })
    }
}

/// Render a list for an error message, capped so a schema with a hundred actions
/// does not produce a hundred-line error.
fn listing<'a>(items: impl IntoIterator<Item = &'a str>) -> String {
    const CAP: usize = 8;
    let all: Vec<&str> = items.into_iter().collect();
    let shown = all
        .iter()
        .take(CAP)
        .map(|s| format!("`{s}`"))
        .collect::<Vec<_>>()
        .join(", ");
    match all.len().checked_sub(CAP) {
        Some(rest) if rest > 0 => format!("{shown} (and {rest} more)"),
        _ => shown,
    }
}

// ─── the authorizer ──────────────────────────────────────────────────

/// A **stateful, live** Dogwood authorizer: one ordered event history, in which each event it
/// authorizes joins the history later decisions see. Calls from several threads are serialized
/// on a lock, as the official Python binding does: the engine is `Send` but not `Sync`. A
/// decision is short, so it keeps the GVL: no thread waits on the lock while another holds the
/// GVL.
#[magnus::wrap(class = "DogwoodPolicy::Authorizer")]
pub struct RAuthorizer {
    /// The lowered set the authorizer was built from. Kept (a clone is cheap:
    /// the artifacts are shared) to check an event's conformance before it is
    /// submitted, and so [`reset`](Self::reset) starts a fresh history without
    /// lowering again.
    lowered: LoweredPolicySet,
    /// The `(action, kind)` surface this instance accepts, captured at lowering
    /// time so inbound events can be checked against it.
    surface: EventSurface,
    history: Mutex<History>,
}

/// What each event changes, held under the lock together.
struct History {
    authorizer: dogwood_language::Authorizer,
    /// Decision counter — the `index` of the next decision. History-only
    /// events do not advance it.
    decisions: usize,
    /// The timestamp of the most recent event observed, or `None` before the
    /// first. Kept to enforce the non-decreasing-timestamp contract, which the
    /// temporal operators depend on and the engine does not check.
    last_timestamp: Option<i64>,
}

impl History {
    /// An empty history over `lowered`: a fresh engine, the decision index at 0, and any
    /// timestamp accepted next.
    fn new(lowered: &LoweredPolicySet) -> History {
        History {
            authorizer: dogwood_language::Authorizer::new(lowered.clone()),
            decisions: 0,
            last_timestamp: None,
        }
    }
}

impl RAuthorizer {
    /// Builds a fresh authorizer with empty temporal history from a set already lowered, so
    /// nothing is parsed or lowered again. Fails only when two actions share a qualified id.
    fn from_lowered(lowered: &LoweredPolicySet) -> Result<RAuthorizer, OpError> {
        let surface = EventSurface::of(lowered).map_err(OpError::message)?;
        Ok(RAuthorizer {
            lowered: lowered.clone(),
            surface,
            history: Mutex::new(History::new(lowered)),
        })
    }

    /// Check an inbound event against what this instance can actually decide:
    /// its action and kind must be ones the schema derives, and its timestamp
    /// must not go backwards.
    ///
    /// All three are checked **before** the event is observed, so a rejected
    /// event leaves the temporal history untouched — a failed call is a no-op,
    /// not a partial one. Returns the action's declared parts, from which the
    /// event is built.
    ///
    /// The engine would fail an undeclared action or kind closed by itself;
    /// these checks are for a better error (the declared ids listed, a
    /// qualified id suggested). The timestamp check has no engine counterpart:
    /// the authorizer preserves timestamps as supplied.
    fn check(&self, history: &History, event: EventEnvelope) -> Result<&ActionParts, String> {
        let action = match self.surface.actions.get(event.action) {
            Some(parts) => parts,
            None => {
                // An id whose last segment matches exactly one known action is
                // almost always a missing namespace — the bare-`"Read"` mistake.
                let tail = event.action.rsplit("::").next().unwrap_or(event.action);
                let mut same_tail = self
                    .surface
                    .actions
                    .keys()
                    .filter(|known| known.rsplit("::").next() == Some(tail));
                let hint = match (same_tail.next(), same_tail.next()) {
                    (Some(only), None) => format!(" — did you mean `{only}`?"),
                    _ => String::new(),
                };
                return Err(format!(
                    "unknown action `{}`: not declared by the action schema, which declares {}. \
                     Action ids are fully qualified, `Ns::Action::Id`{}",
                    event.action,
                    listing(self.surface.actions.keys().map(String::as_str)),
                    hint,
                ));
            }
        };

        if !self.surface.kinds.contains(event.kind) {
            return Err(format!(
                "unknown event kind `{}`. The event schema declares {} — of which {} \
                 {} a decision point",
                event.kind,
                listing(self.surface.kinds.iter().map(String::as_str)),
                listing(self.surface.decision_kinds.iter().map(String::as_str)),
                if self.surface.decision_kinds.len() == 1 {
                    "is"
                } else {
                    "are"
                },
            ));
        }

        if history
            .last_timestamp
            .is_some_and(|last| event.timestamp < last)
        {
            let last = history.last_timestamp.unwrap_or_default();
            return Err(format!(
                "event timestamp {} is before the previous event's {}. Timestamps order \
                 events for the temporal operators, so they must be non-decreasing across \
                 calls on one authorizer — one instance is one ordered history. Feed events \
                 in order, or use a separate instance (or `reset()`) per history.",
                event.timestamp, last,
            ));
        }

        Ok(action)
    }

    /// Authorize one event.
    ///
    /// Returns the [`AuthorizerDecision`] for a decision-kind event (by
    /// default, `kind: "request"`), or `None`/`undefined` for a history-only event —
    /// which still updates temporal history, and is how a host records the
    /// `response` half of a call so later policies can correlate against it.
    ///
    /// Fails with an [`OpError`] if the event is malformed (a bad `__entity`
    /// tag, a value nested deeper than 128 levels), **rejected** by
    /// the event checks — an action or kind the schema does not declare, or
    /// a timestamp before the previous event's — or, for a history event,
    /// rejected by the authorizer at ingestion (it does not conform to the
    /// event schema). Either way the instance is left
    /// **usable** and the temporal history untouched: the event is validated
    /// before it is observed, so a failed call is a no-op and the next call
    /// decides normally.
    ///
    /// A *policy* problem is never thrown: an evaluation failure comes back as a
    /// fail-closed `deny` with the cause in
    /// [`errors`](AuthorizerDecision::errors).
    ///
    /// The binding is responsible for bounding the raw host event (see
    /// [`bounds`](dogwood_ops::bounds)) and deserializing it into an [`EventInput`]
    /// before calling this.
    fn is_authorized(
        &self,
        history: &mut History,
        event: &EventInput,
    ) -> Result<Option<AuthorizerDecision>, OpError> {
        let envelope = EventEnvelope {
            action: &event.action,
            kind: &event.kind,
            timestamp: event.timestamp,
        };
        let action = self.check(history, envelope).map_err(OpError::message)?;
        let built = build_event(event, action).map_err(OpError::message)?;
        self.decide(history, &built)
    }

    /// Authorize one event built by an `EventBuilder`, checked as an event given as a Hash is.
    /// The builder splits an action id given as text at its last `::`, so an id that holds `::`
    /// itself names the action the schema declares only when built from its entity reference.
    fn is_authorized_event(
        &self,
        history: &mut History,
        event: &Event,
    ) -> Result<Option<AuthorizerDecision>, OpError> {
        let qualified = event
            .namespace()
            .iter()
            .map(String::as_str)
            .chain([event.action()])
            .collect::<Vec<_>>()
            .join("::");
        let envelope = EventEnvelope {
            action: &qualified,
            kind: event.kind(),
            timestamp: event.timestamp(),
        };
        let action = self.check(history, envelope).map_err(OpError::message)?;
        if action.namespace != event.namespace() || action.id != event.action() {
            return Err(OpError::message(format!(
                "the event names the action `{qualified}` split at its last `::`, but the \
                 action schema declares it as {}. Build the event from the action's entity \
                 reference",
                action.uid(),
            )));
        }
        self.decide(history, event)
    }

    /// Decides an event that passed the checks, or records it when it is history only.
    fn decide(
        &self,
        history: &mut History,
        built: &Event,
    ) -> Result<Option<AuthorizerDecision>, OpError> {
        // A decision event that does not conform is not ingested, yet `submit`
        // still answers it `Ok` (a fail-closed deny), so `Ok` alone does not
        // say the event entered the history. Ask the same check `submit` runs.
        let conforms = self
            .lowered
            .check_event_conformance(built, history.authorizer.mirror_rule())
            .is_ok();

        // `submit`, not `is_authorized`: the latter folds a *rejected* history
        // event (one that does not conform to the event schema, so is not
        // ingested) into the same `None` as an ingested one. Here that would be
        // silent data loss — a host logging a malformed `response` would see
        // success while later temporal checks never see the event — so the
        // rejection is reported instead, like every other check above.
        let response = match history.authorizer.submit(built) {
            Ok(response) => response,
            Err(rejection) => {
                return Err(OpError::message(format!(
                    "event rejected, not recorded in the history: {rejection}"
                )));
            }
        };

        // Record the timestamp for the ordering check on the next call only if
        // the event entered the history. A rejected history event never gets
        // here; a nonconforming decision event does, denied, and must leave
        // the ordering untouched too — otherwise one bad event (say, a
        // timestamp in milliseconds) would block every later one.
        if conforms {
            history.last_timestamp = Some(built.timestamp());
        }

        // `None` is a history-only event: temporal state advanced, no verdict.
        let Some(response) = response else {
            return Ok(None);
        };

        // Fail closed on any evaluation error, exactly as `replay` does (see
        // `fail_closed`). `Response::allowed()` reads only Cedar's decision, so
        // it cannot be used.
        let errors: Vec<String> = response
            .diagnostics()
            .errors()
            .map(str::to_string)
            .collect();
        let mut verdict = match response.decision() {
            Decision::Allow => Verdict::Allow,
            Decision::Deny => Verdict::Deny,
        };
        let mut determining_rules: Vec<usize> = response
            .diagnostics()
            .reason()
            .map(|r| r.rule_index)
            .collect();
        fail_closed(&mut verdict, &mut determining_rules, &errors);
        let decision = AuthorizerDecision {
            index: history.decisions,
            timestamp: built.timestamp(),
            verdict,
            allowed: verdict == Verdict::Allow,
            determining_rules,
            errors,
        };
        history.decisions += 1;
        Ok(Some(decision))
    }

    /// Builds from the lowered set itself: a short call, so it keeps the GVL.
    fn new(ruby: &Ruby, policies: &RLoweredPolicySet) -> Result<Self, Error> {
        on_core_stack(|| RAuthorizer::from_lowered(&policies.lowered))
            .map_err(|e| error::raise(ruby, &AUTHORIZER_ERROR, &e))
    }

    /// Runs `f` on the history under the lock. A lock poisoned by an earlier panic fails
    /// closed: the history may be half updated, so every later call raises instead of deciding
    /// from it.
    fn with<T>(&self, ruby: &Ruby, f: impl FnOnce(&mut History) -> T) -> Result<T, Error> {
        self.history
            .lock()
            .map(|mut history| on_core_stack(|| f(&mut history)))
            .map_err(|_| {
                error::raise(
                    ruby,
                    &AUTHORIZER_ERROR,
                    &OpError::message(
                        "this authorizer is unusable: an earlier call panicked mid-decision",
                    ),
                )
            })
    }

    /// Decides a decision event, or records a history-only one and answers `nil`.
    fn authorize(
        ruby: &Ruby,
        rb_self: &Self,
        event: EventWrapper,
    ) -> Result<Option<RAuthorizerDecision>, Error> {
        rb_self
            .with(ruby, |history| match event {
                EventWrapper::Built(event) => rb_self.is_authorized_event(history, &event.0),
                EventWrapper::Input(text) => rb_self.is_authorized(history, &event::parse(&text)?),
            })?
            .map(|decision| decision.map(RAuthorizerDecision::from))
            .map_err(|e| error::raise(ruby, &EVENT_ERROR, &e))
    }

    /// Drop all accumulated temporal history and start over with the same
    /// lowered policy set (no re-lowering). The decision index restarts at 0.
    fn reset(ruby: &Ruby, rb_self: &Self) -> Result<(), Error> {
        rb_self.with(ruby, |history| *history = History::new(&rb_self.lowered))
    }

    /// How many decisions this instance has returned — the `index` the next
    /// decision will carry.
    fn decision_count(ruby: &Ruby, rb_self: &Self) -> Result<usize, Error> {
        rb_self.with(ruby, |history| history.decisions)
    }

    /// The event kinds that are decision points under this instance's event
    /// schema (`["request"]` by default) — the kinds for which
    /// [`isAuthorized`](Self::is_authorized) returns a decision rather than
    /// `None`/`undefined`.
    ///
    /// A kind in [`eventKinds`](Self::event_kinds) but not here is history-only:
    /// it is accepted, it updates temporal state, and it yields no verdict.
    fn decision_kinds(&self) -> Vec<String> {
        self.surface.decision_kinds.clone()
    }

    /// Every event kind this instance's event schema declares, decision points
    /// and history-only alike (`["error", "request", "response"]` by default).
    /// Any other kind is rejected — see [`isAuthorized`](Self::is_authorized).
    fn event_kinds(&self) -> Vec<String> {
        self.surface.kinds.iter().cloned().collect()
    }

    /// Every **fully qualified** action id this instance can decide
    /// (`["Drupe::Action::Read", …]`) — the actions the action schema declares.
    /// An event naming anything else is rejected, so a host that maps its own
    /// operation names onto Cedar actions can check the mapping against this
    /// once at startup rather than discovering a gap one denied request at a
    /// time.
    fn actions(&self) -> Vec<String> {
        self.surface.actions.keys().cloned().collect()
    }

    /// The timestamp of the most recent event observed, or `None`/`undefined` before
    /// the first (and after a [`reset`](Self::reset)). The next event's
    /// timestamp must be at least this.
    fn last_timestamp(ruby: &Ruby, rb_self: &Self) -> Result<Option<UtcTime>, Error> {
        rb_self.with(ruby, |history| history.last_timestamp.map(UtcTime))
    }

    /// The size of the policies and the history, as the official bindings show them.
    fn inspect(ruby: &Ruby, rb_self: &Self) -> Result<String, Error> {
        rb_self.with(ruby, |history| {
            format!(
                "#<DogwoodPolicy::Authorizer actions={} decisions={}>",
                rb_self.surface.actions.len(),
                history.decisions
            )
        })
    }
}

pub fn init(ruby: &Ruby, module: &RModule) -> Result<(), Error> {
    let class = module.define_class("Authorizer", ruby.class_object())?;
    class.define_singleton_method("new", function!(RAuthorizer::new, 1))?;
    class.define_method("authorize", method!(RAuthorizer::authorize, 1))?;
    class.define_method("reset", method!(RAuthorizer::reset, 0))?;
    class.define_method("decision_count", method!(RAuthorizer::decision_count, 0))?;
    class.define_method("decision_kinds", method!(RAuthorizer::decision_kinds, 0))?;
    class.define_method("event_kinds", method!(RAuthorizer::event_kinds, 0))?;
    class.define_method("actions", method!(RAuthorizer::actions, 0))?;
    class.define_method("last_timestamp", method!(RAuthorizer::last_timestamp, 0))?;
    class.define_method("inspect", method!(RAuthorizer::inspect, 0))?;

    Ok(())
}

#[cfg(test)]
mod tests {
    use dogwood_ops::{
        dogwood_language::Event, inputs, live::to_value, ops::lower_for_authorizer, EventInput,
    };
    use serde_json::{json, Value as Json};

    const SCHEMA: &str = r#"namespace Drupe {
  type LoginInput = { user: String };
  type ReadInput = { user: String };
  entity Gateway;
  entity OAuthUser = { id: String };
  action "Login" appliesTo { principal: [OAuthUser], resource: [Gateway], context: { input: LoginInput } };
  action "Read" appliesTo { principal: [OAuthUser], resource: [Gateway], context: { input: ReadInput } };
}"#;

    const POLICY: &str = r#"@id("read_after_login")
permit (principal, action == Drupe::Action::"Read", resource)
when temporal {
  formerly within 1h Drupe::Action::"Login"::response{ input.user: context.input.user }
};
@id("no_bots")
forbid (principal, action, resource) when { context.input.user like "bot*" };
@id("no_carol_without_record")
forbid (principal, action, resource) when { context.input.user == "carol" && principal.id == "x" };"#;

    fn event(action: &str, kind: &str, timestamp: i64, user: Json) -> Json {
        json!({
            "action": format!("Drupe::Action::{action}"), "kind": kind, "timestamp": timestamp,
            "principal": { "type": "Drupe::OAuthUser", "id": "alice" },
            "resource": { "type": "Drupe::Gateway", "id": "gw" },
            "logged": { "input": { "user": user } }, "context": { "input": { "user": user } }
        })
    }

    /// A result as JSON, with a decision's determining rules sorted: Cedar reports them as a
    /// set, so `dogwood_ops` lists them in an order that varies from one authorizer to the next.
    fn as_json<T: serde::Serialize, E: serde::Serialize>(result: Result<T, E>) -> Json {
        let mut json = match result {
            Ok(value) => json!({ "ok": value }),
            Err(error) => json!({ "err": error }),
        };
        if let Some(rules) = json["ok"]["determining_rules"].as_array_mut() {
            rules.sort_by_key(|rule| rule.as_u64());
        }
        json
    }

    /// What a test reads off a live authorizer, so `dogwood_ops::LiveAuthorizer` and this one
    /// answer alike: each outcome as JSON, so a decision and an error compare the same way.
    trait Live {
        fn authorize(&mut self, event: &Json) -> Json;
        fn state(&self) -> Json;
        fn start_over(&mut self);

        /// Every outcome of `events`, in order, then what the instance reports after them.
        fn outcomes(&mut self, events: &[Json]) -> Vec<Json> {
            let mut seen: Vec<Json> = events.iter().map(|e| self.authorize(e)).collect();
            seen.push(self.state());
            seen
        }
    }

    macro_rules! live {
        ($ty:ty) => {
            impl Live for $ty {
                fn authorize(&mut self, event: &Json) -> Json {
                    let event: EventInput = serde_json::from_value(event.clone()).unwrap();
                    as_json(self.is_authorized(&event))
                }
                fn state(&self) -> Json {
                    json!([
                        self.decision_count(),
                        self.decision_kinds(),
                        self.event_kinds(),
                        self.actions(),
                        self.last_timestamp()
                    ])
                }
                fn start_over(&mut self) {
                    self.reset().unwrap();
                }
            }
        };
    }
    live!(dogwood_ops::LiveAuthorizer);

    impl Live for super::RAuthorizer {
        fn authorize(&mut self, event: &Json) -> Json {
            let event: EventInput = serde_json::from_value(event.clone()).unwrap();
            let mut history = self.history.lock().unwrap();
            as_json(self.is_authorized(&mut history, &event))
        }
        fn state(&self) -> Json {
            let history = self.history.lock().unwrap();
            json!([
                history.decisions,
                self.decision_kinds(),
                self.event_kinds(),
                self.actions(),
                history.last_timestamp
            ])
        }
        fn start_over(&mut self) {
            *self.history.lock().unwrap() = super::History::new(&self.lowered);
        }
    }

    /// This authorizer given each event as an `EventBuilder` builds it from the same parts, its
    /// action named as text.
    struct Built(super::RAuthorizer);

    impl Built {
        fn event(input: &EventInput) -> Event {
            let mut builder = Event::builder(&input.action, &input.kind).timestamp(input.timestamp);
            if let Some(p) = &input.principal {
                builder = builder.principal_for(&p.ty, &p.id);
            }
            if let Some(r) = &input.resource {
                builder = builder.resource_for(&r.ty, &r.id);
            }
            for (group, fields) in &input.logged {
                for (name, value) in fields {
                    builder = builder.field(group, name, to_value(value, 1).unwrap());
                }
            }
            for (group, fields) in &input.context {
                for (name, value) in fields {
                    builder = builder.request_context(group, name, to_value(value, 1).unwrap());
                }
            }
            builder.build()
        }
    }

    impl Live for Built {
        fn authorize(&mut self, event: &Json) -> Json {
            let event = Self::event(&serde_json::from_value(event.clone()).unwrap());
            let mut history = self.0.history.lock().unwrap();
            as_json(self.0.is_authorized_event(&mut history, &event))
        }
        fn state(&self) -> Json {
            self.0.state()
        }
        fn start_over(&mut self) {
            self.0.start_over();
        }
    }

    /// `dogwood_ops::LiveAuthorizer` and this one, built from the same sources.
    fn both(policy: &str, schema: &str) -> (dogwood_ops::LiveAuthorizer, super::RAuthorizer) {
        let lowered =
            lower_for_authorizer(policy, &inputs(None, None, None).unwrap(), schema).unwrap();
        (
            dogwood_ops::LiveAuthorizer::new(policy, schema, None, None, None).unwrap(),
            super::RAuthorizer::from_lowered(&lowered).unwrap(),
        )
    }

    #[test]
    fn decides_every_event_as_dogwood_ops_does() {
        let events = [
            event("Read", "request", 0, json!("alice")),
            event("Login", "response", 1, json!("alice")),
            event("Read", "request", 2, json!("alice")),
            event("Read", "request", 3, json!("bot-1")),
            event("Login", "response", 4, json!(5)),
            event("Read", "request", 5, json!(5)),
            event("Read", "request", 4, json!("alice")),
            json!({ "action": "Read", "timestamp": 6 }),
            json!({ "action": "Drupe::Action::Write", "timestamp": 6 }),
            json!({ "action": "Drupe::Action::Read", "kind": "audit", "timestamp": 6 }),
            json!({ "action": "Drupe::Action::Read", "timestamp": 6,
                    "principal": { "type": "Drupe::OAuthUser", "id": "a" },
                    "resource": { "type": "Drupe::Gateway", "id": "gw" },
                    "context": { "input": { "user": { "__entity": 1 } } } }),
            event("Read", "error", 7, json!("alice")),
            event("Read", "request", 8, json!("alice")),
            event("Read", "request", 1, json!("alice")),
            event("Login", "response", 9, json!("carol")),
            event("Read", "request", 10, json!("carol")),
        ];
        let (mut upstream, mut ours) = both(POLICY, SCHEMA);

        let expected = upstream.outcomes(&events);
        assert_eq!(ours.outcomes(&events), expected);
        assert!(
            expected.iter().any(|o| o.get("err").is_some()),
            "the events reach the checks"
        );
        let failed_closed = &expected[events.len() - 1]["ok"];
        assert_eq!(failed_closed["verdict"], "deny", "{failed_closed}");
        assert_ne!(failed_closed["errors"], json!([]), "{failed_closed}");
    }

    #[test]
    fn decides_a_built_event_as_the_same_event_given_as_input() {
        let events = [
            event("Read", "request", 0, json!("alice")),
            event("Login", "response", 1, json!("alice")),
            event("Read", "request", 2, json!("alice")),
            event("Read", "request", 3, json!("bot-1")),
            event("Login", "response", 4, json!(5)),
            event("Read", "request", 4, json!("alice")),
            event("Read", "request", 3, json!("alice")),
            json!({ "action": "Read", "timestamp": 6 }),
            json!({ "action": "Drupe::Action::Write", "timestamp": 6 }),
            json!({ "action": "Drupe::Action::Read", "kind": "audit", "timestamp": 6 }),
            event("Read", "error", 7, json!("alice")),
            event("Login", "response", 9, json!("carol")),
            event("Read", "request", 10, json!("carol")),
        ];
        let (_, mut input) = both(POLICY, SCHEMA);
        let (_, built) = both(POLICY, SCHEMA);

        let expected = input.outcomes(&events);
        assert_eq!(Built(built).outcomes(&events), expected);
        assert!(
            expected.iter().filter(|o| o.get("err").is_some()).count() >= 5,
            "the events reach every check"
        );
    }

    #[test]
    fn rejects_actions_sharing_a_qualified_id_as_dogwood_ops_does() {
        let schema = r#"entity User;
namespace Drupe { action "Action::Read" appliesTo { principal: [User], resource: [User] }; }
namespace Drupe::Action { action "Read" appliesTo { principal: [User], resource: [User] }; }"#;
        let policy = "permit (principal, action, resource);";
        let lowered =
            lower_for_authorizer(policy, &inputs(None, None, None).unwrap(), schema).unwrap();

        let expected =
            as_json(dogwood_ops::LiveAuthorizer::new(policy, schema, None, None, None).map(|_| ()));
        assert!(expected.get("err").is_some(), "{expected}");
        assert_eq!(
            as_json(super::RAuthorizer::from_lowered(&lowered).map(|_| ())),
            expected
        );
    }

    #[test]
    fn starts_a_fresh_history_on_reset_as_dogwood_ops_does() {
        let events = [
            event("Login", "response", 10, json!("alice")),
            event("Read", "request", 11, json!("alice")),
        ];
        let (mut upstream, mut ours) = both(POLICY, SCHEMA);
        upstream.outcomes(&events);
        ours.outcomes(&events);
        upstream.start_over();
        ours.start_over();

        let expected = upstream.outcomes(&events[1..]);
        assert_eq!(ours.outcomes(&events[1..]), expected);
        assert_eq!(
            expected[0]["ok"]["verdict"], "deny",
            "the history before the reset is gone"
        );
    }
}
