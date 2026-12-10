use dogwood_ops::{
    dogwood_language::{LoweredPolicySet, ProviderField, TemporalField},
    OpError,
};
use magnus::{method, value::Lazy, Error, IntoValue, Module, RArray, RClass, RModule, Ruby, Value};

use crate::{
    error::{self, POLICY_SET_ERROR, TRACE_ERROR},
    replay_report::RReplayReport,
    service_schema::ServiceSources,
    utils::{new_diagnostic, without_gvl},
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
/// with, to replay a trace through and to write as Cedar. It keeps the sources it was built
/// from, since `LiveAuthorizer` and `dogwood_ops::replay` build from sources.
#[magnus::wrap(class = "DogwoodPolicy::LoweredPolicySet")]
pub struct RLoweredPolicySet {
    pub lowered: LoweredPolicySet,
    pub source: String,
    pub service: ServiceSources,
    pub schema: String,
}

impl RLoweredPolicySet {
    /// Replays a `.log` trace through a fresh authorizer, deciding each event as `Authorizer`
    /// would. Only the trace can fail here: the schemas and policies are rebuilt from the
    /// sources this set was already built from.
    fn replay(ruby: &Ruby, rb_self: &Self, log: String) -> Result<RReplayReport, Error> {
        let service = &rb_self.service;
        without_gvl(ruby, || {
            dogwood_ops::inputs(
                service.event_schema.as_deref(),
                service.providers.as_deref(),
                service.macros.as_deref(),
            )
            .and_then(|inputs| dogwood_ops::replay(&rb_self.source, &inputs, &rb_self.schema, &log))
        })?
        .map(RReplayReport::from)
        .map_err(|e| error::raise(ruby, &TRACE_ERROR, &e))
    }

    /// The lowered policies as Cedar policy text.
    fn cedar_policies(ruby: &Ruby, rb_self: &Self) -> Result<String, Error> {
        without_gvl(ruby, || rb_self.lowered.as_cedar().to_string())
    }

    /// The action schema augmented with the fields lowering hoisted, as `.cedarschema` text.
    fn cedar_schema(ruby: &Ruby, rb_self: &Self) -> Result<String, Error> {
        without_gvl(ruby, || rb_self.lowered.cedar_schema_str())?
            .map_err(|e| rb_self.schema_error(ruby, &e))
    }

    /// The augmented schema in Cedar's JSON schema form, as JSON text.
    fn cedar_schema_json(ruby: &Ruby, rb_self: &Self) -> Result<String, Error> {
        without_gvl(ruby, || rb_self.lowered.cedar_schema_json())?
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
