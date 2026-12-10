use dogwood_ops::dogwood_language::LoweredPolicySet;
use magnus::{Error, Module, RModule, Ruby};

use crate::service_schema::ServiceSources;

/// A Dogwood policy set lowered to Cedar against its schemas, ready to validate and to
/// authorize with. It keeps the sources it was built from, since `LiveAuthorizer` builds
/// from sources.
#[magnus::wrap(class = "DogwoodPolicy::LoweredPolicySet")]
pub struct RLoweredPolicySet {
    pub lowered: LoweredPolicySet,
    pub source: String,
    pub service: ServiceSources,
    pub schema: String,
}

pub fn init(ruby: &Ruby, module: &RModule) -> Result<(), Error> {
    module.define_class("LoweredPolicySet", ruby.class_object())?;

    Ok(())
}
