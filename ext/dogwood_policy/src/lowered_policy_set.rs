use dogwood_ops::dogwood_language::LoweredPolicySet;
use magnus::{method, Error, Module, RModule, Ruby};

use crate::{
    error::{self, TRACE_ERROR},
    replay_report::RReplayReport,
    service_schema::ServiceSources,
    utils::without_gvl,
};

/// A Dogwood policy set lowered to Cedar against its schemas, ready to validate, to authorize
/// with and to replay a trace through. It keeps the sources it was built from, since
/// `LiveAuthorizer` and `dogwood_ops::replay` build from sources.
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
}

pub fn init(ruby: &Ruby, module: &RModule) -> Result<(), Error> {
    let class = module.define_class("LoweredPolicySet", ruby.class_object())?;
    class.define_method("replay", method!(RLoweredPolicySet::replay, 1))?;

    Ok(())
}
