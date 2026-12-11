use dogwood_ops::{
    dogwood_language::{
        parse_trace, Authorizer, Decision, LoweredPolicySet, ProviderField, TemporalField,
    },
    fail_closed::fail_closed,
    OpError, RejectedEvent, ReplayReport, TimepointVerdict, Verdict,
};
use magnus::{method, value::Lazy, Error, IntoValue, Module, RArray, RClass, RModule, Ruby, Value};

use crate::{
    error::{self, POLICY_SET_ERROR, TRACE_ERROR},
    replay_report::RReplayReport,
    utils::{new_diagnostic, on_core_stack, without_gvl},
    DOGWOOD_POLICY,
};

// Both classes are defined in lib/, which loads before the extension.
static TEMPORAL_FIELD: Lazy<RClass> = Lazy::new(|ruby| {
    ruby.get_inner(&DOGWOOD_POLICY)
        .const_get("TemporalField")
        .unwrap()
});

static PROVIDER_FIELD: Lazy<RClass> = Lazy::new(|ruby| {
    ruby.get_inner(&DOGWOOD_POLICY)
        .const_get("ProviderField")
        .unwrap()
});

/// A Dogwood policy set lowered to Cedar against its schemas, ready to validate, to authorize
/// with, to replay a trace through and to write as Cedar. It keeps the policy source, which its
/// errors quote.
#[magnus::wrap(class = "DogwoodPolicy::LoweredPolicySet")]
pub struct RLoweredPolicySet {
    pub lowered: LoweredPolicySet,
    pub source: String,
}

impl RLoweredPolicySet {
    /// Drives a `.log` trace through a fresh authorizer, returning the verdict of each decision
    /// event, failed closed on any evaluation error, and the history events rejected at
    /// ingestion. Only the trace can fail here. The loop is `ops::replay_trace` of `dogwood-ops`
    /// 1.2.1 (Apache-2.0), copied as written but over this lowered set rather than its sources,
    /// which `dogwood-ops` parses and lowers again, with the fail-closed rule
    /// `dogwood_ops::replay` applies to every verdict; the tests hold every report to it.
    fn replay_trace(&self, log: &str) -> Result<ReplayReport, OpError> {
        let events = parse_trace(log).map_err(|e| OpError::from_diagnostic(&e, log.to_string()))?;

        let mut authorizer = Authorizer::new(self.lowered.clone());
        let mut verdicts = Vec::new();
        let mut rejected = Vec::new();
        let mut index = 0;
        for (position, event) in events.iter().enumerate() {
            let ts = event.timestamp();
            // A history-only event yields `None` (it updates temporal state but
            // produces no verdict); only decision-kind events emit a line. A
            // history event that does not conform is rejected, and reported.
            let response = match authorizer.submit(event) {
                Ok(response) => response,
                Err(rejection) => {
                    rejected.push(RejectedEvent {
                        position,
                        timestamp: ts,
                        reason: rejection.to_string(),
                    });
                    None
                }
            };
            if let Some(response) = response {
                let mut verdict = match response.decision() {
                    Decision::Allow => Verdict::Allow,
                    Decision::Deny => Verdict::Deny,
                };
                let mut determining_rules = response
                    .diagnostics()
                    .reason()
                    .map(|r| r.rule_index)
                    .collect();
                let errors: Vec<String> = response
                    .diagnostics()
                    .errors()
                    .map(str::to_string)
                    .collect();
                fail_closed(&mut verdict, &mut determining_rules, &errors);
                verdicts.push(TimepointVerdict {
                    index,
                    position,
                    timestamp: ts,
                    verdict,
                    determining_rules,
                    errors,
                });
                index += 1;
            }
        }
        Ok(ReplayReport { verdicts, rejected })
    }

    /// Replays a `.log` trace through a fresh authorizer, deciding each event as `Authorizer`
    /// would. Only the trace can fail here.
    fn replay(ruby: &Ruby, rb_self: &Self, log: String) -> Result<RReplayReport, Error> {
        without_gvl(ruby, || rb_self.replay_trace(&log))?
            .map(RReplayReport::from)
            .map_err(|e| error::raise(ruby, &TRACE_ERROR, &e))
    }

    /// The lowered policies as Cedar policy text.
    fn cedar_policies(&self) -> String {
        on_core_stack(|| self.lowered.as_cedar().to_string())
    }

    /// The action schema augmented with the fields lowering hoisted, as `.cedarschema` text.
    fn cedar_schema(ruby: &Ruby, rb_self: &Self) -> Result<String, Error> {
        on_core_stack(|| rb_self.lowered.cedar_schema_str())
            .map_err(|e| rb_self.schema_error(ruby, &e))
    }

    /// The augmented schema in Cedar's JSON schema form, as JSON text.
    fn cedar_schema_json(ruby: &Ruby, rb_self: &Self) -> Result<String, Error> {
        on_core_stack(|| rb_self.lowered.cedar_schema_json())
            .map_err(|e| rb_self.schema_error(ruby, &e))
    }

    fn is_self_contained(&self) -> bool {
        self.lowered.is_self_contained_cedar()
    }

    fn temporal_fields(ruby: &Ruby, rb_self: &Self) -> RArray {
        ruby.ary_from_iter(rb_self.lowered.temporal_fields().map(TemporalFieldWrapper))
    }

    fn provider_fields(ruby: &Ruby, rb_self: &Self) -> RArray {
        ruby.ary_from_iter(rb_self.lowered.provider_fields().map(ProviderFieldWrapper))
    }

    fn decision_kinds(&self) -> Vec<String> {
        self.lowered.decision_kinds().map(str::to_string).collect()
    }

    /// A failure to write the augmented schema, as the `PolicySetError` to raise.
    fn schema_error(&self, ruby: &Ruby, error: &dogwood_ops::dogwood_language::Error) -> Error {
        error::raise(
            ruby,
            &POLICY_SET_ERROR,
            &OpError::from_diagnostic(error, self.source.clone()),
        )
    }
}

struct TemporalFieldWrapper<'a>(&'a TemporalField);

impl IntoValue for TemporalFieldWrapper<'_> {
    fn into_value_with(self, handle: &Ruby) -> Value {
        new_diagnostic(
            handle,
            handle.get_inner(&TEMPORAL_FIELD),
            &[("@id", self.0.id.as_str().into_value_with(handle))],
        )
    }
}

struct ProviderFieldWrapper<'a>(&'a ProviderField);

impl IntoValue for ProviderFieldWrapper<'_> {
    fn into_value_with(self, handle: &Ruby) -> Value {
        new_diagnostic(
            handle,
            handle.get_inner(&PROVIDER_FIELD),
            &[("@id", self.0.id.as_str().into_value_with(handle))],
        )
    }
}

pub fn init(ruby: &Ruby, module: &RModule) -> Result<(), Error> {
    let class = module.define_class("LoweredPolicySet", ruby.class_object())?;
    class.define_method("replay", method!(RLoweredPolicySet::replay, 1))?;
    class.define_method(
        "cedar_policies",
        method!(RLoweredPolicySet::cedar_policies, 0),
    )?;
    class.define_method("cedar_schema", method!(RLoweredPolicySet::cedar_schema, 0))?;
    class.define_method(
        "cedar_schema_json",
        method!(RLoweredPolicySet::cedar_schema_json, 0),
    )?;
    class.define_method(
        "self_contained?",
        method!(RLoweredPolicySet::is_self_contained, 0),
    )?;
    class.define_method(
        "temporal_fields",
        method!(RLoweredPolicySet::temporal_fields, 0),
    )?;
    class.define_method(
        "provider_fields",
        method!(RLoweredPolicySet::provider_fields, 0),
    )?;
    class.define_method(
        "decision_kinds",
        method!(RLoweredPolicySet::decision_kinds, 0),
    )?;

    Ok(())
}

#[cfg(test)]
mod tests {
    use std::{fs, path::Path};

    use dogwood_ops::{inputs, ops::lower_for_authorizer, SchemaInputs};
    use serde_json::{json, Value as Json};

    /// A result as JSON, with each verdict's determining rules sorted: Cedar reports them as a
    /// set, so `dogwood_ops` lists them in an order that varies from one authorizer to the next.
    fn as_json<T: serde::Serialize, E: serde::Serialize>(result: Result<T, E>) -> Json {
        let mut json = match result {
            Ok(value) => json!({ "ok": value }),
            Err(error) => json!({ "err": error }),
        };
        if let Some(verdicts) = json["ok"]["verdicts"].as_array_mut() {
            for verdict in verdicts {
                if let Some(rules) = verdict["determining_rules"].as_array_mut() {
                    rules.sort_by_key(|rule| rule.as_u64());
                }
            }
        }
        json
    }

    /// The report of `dogwood_ops::replay` and of `replay_trace`, for the same sources and trace.
    fn both(policy: &str, schema: &SchemaInputs, action_schema: &str, log: &str) -> (Json, Json) {
        let policies = super::RLoweredPolicySet {
            lowered: lower_for_authorizer(policy, schema, action_schema).unwrap(),
            source: policy.to_string(),
        };
        (
            as_json(dogwood_ops::replay(policy, schema, action_schema, log)),
            as_json(policies.replay_trace(log)),
        )
    }

    fn read(path: &Path) -> String {
        fs::read_to_string(path).unwrap()
    }

    /// Every trace of the temporal corpus, lowered as upstream's harness lowers it: each case's
    /// policies joined in file order, against its own schemas or the group's.
    #[test]
    fn replays_every_temporal_corpus_trace_as_dogwood_ops_does() {
        let tests = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../spec/fixtures/dogwood/dogwood-language/tests");
        let group = tests.join("passing/temporal_only");
        let shared_schema = read(&group.join("shared_schema.cedarschema"));
        let shared_events = read(&tests.join("fixtures/request_response.dwschema"));

        let mut cases: Vec<_> = fs::read_dir(group.join("corpus"))
            .unwrap()
            .map(|e| e.unwrap().path())
            .collect();
        cases.sort();
        let mut traces = 0;
        for case in cases {
            let mut files: Vec<_> = fs::read_dir(&case)
                .unwrap()
                .map(|e| e.unwrap().path())
                .collect();
            files.sort();
            let named = |prefix: &str, ext: &str| {
                files
                    .iter()
                    .filter(|f| {
                        let name = f.file_name().unwrap().to_str().unwrap();
                        name.starts_with(prefix) && name.ends_with(ext)
                    })
                    .cloned()
                    .collect::<Vec<_>>()
            };
            let policy = named("policy_", ".dw")
                .iter()
                .map(|f| read(f))
                .collect::<Vec<_>>()
                .join("\n");
            let own = |name: &str| fs::read_to_string(case.join(name)).ok();
            let schema = own("schema.cedarschema").unwrap_or_else(|| shared_schema.clone());
            let events = own("event.dwschema").unwrap_or_else(|| shared_events.clone());
            let inputs = inputs(Some(&events), None, None).unwrap();

            for trace in named("trace_", ".log") {
                let (expected, actual) = both(&policy, &inputs, &schema, &read(&trace));
                assert_eq!(actual, expected, "{}", trace.display());
                traces += 1;
            }
        }
        assert!(traces > 1000, "the corpus is checked out: {traces} traces");
    }

    const SCHEMA: &str = r#"entity User;
action "Login" appliesTo { principal: [User], resource: [User], context: { input: { user: String } } };
action "Read" appliesTo { principal: [User], resource: [User], context: { input: { user: String } } };"#;

    const POLICY: &str = r#"permit (principal, action == Action::"Read", resource)
when temporal { formerly within 1h Action::"Login"::response{ input.user: context.input.user } };
forbid (principal, action, resource) when { context.input.user == "carol" && principal.id == "x" };"#;

    #[test]
    fn reports_rejected_events_and_failed_closed_verdicts_as_dogwood_ops_does() {
        let scope = r#"scope(principal: User::"a", resource: User::"a")"#;
        let pins = r#"callerPrincipal: User::"a", callerResource: User::"a""#;
        let log = [
            format!(r#"@1 {scope} Action::"Login"::response(input: {{ user: "alice" }}, {pins})"#),
            format!(r#"@2 {scope} Action::"Login"::response(input: {{ user: 5 }}, {pins})"#),
            format!(r#"@3 {scope} request_context(input: {{ user: "alice" }}) Action::"Read"::request(input: {{ user: "alice" }}, {pins})"#),
            format!(r#"@4 {scope} Action::"Login"::response(input: {{ user: "carol" }}, {pins})"#),
            format!(r#"@5 {scope} request_context(input: {{ user: "carol" }}) Action::"Read"::request(input: {{ user: "carol" }}, {pins})"#),
        ]
        .join("\n");
        let (expected, actual) = both(POLICY, &inputs(None, None, None).unwrap(), SCHEMA, &log);

        assert_eq!(actual, expected);
        assert_ne!(expected["ok"]["rejected"], Json::Null, "{expected}");
        assert_eq!(
            expected["ok"]["verdicts"][0]["verdict"], "allow",
            "{expected}"
        );
        assert_eq!(
            expected["ok"]["verdicts"][1]["verdict"], "deny",
            "{expected}"
        );
        assert_ne!(
            expected["ok"]["verdicts"][1]["errors"],
            json!([]),
            "{expected}"
        );
    }

    #[test]
    fn rejects_a_malformed_trace_as_dogwood_ops_does() {
        let (expected, actual) = both(
            POLICY,
            &inputs(None, None, None).unwrap(),
            SCHEMA,
            "@1 not a trace",
        );

        assert!(expected.get("err").is_some(), "{expected}");
        assert_eq!(actual, expected);
    }
}
