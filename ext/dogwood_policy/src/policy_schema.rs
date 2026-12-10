use dogwood_ops::{dogwood_language::PolicySchema, OpError};
use magnus::{function, Error, Module, Object, RModule, Ruby};

use crate::{
    error::{self, POLICY_SCHEMA_ERROR},
    utils::without_gvl,
};

/// The action-schema half of a Dogwood schema: a Cedar schema, which a policy set lowers against.
#[magnus::wrap(class = "DogwoodPolicy::PolicySchema")]
pub struct RPolicySchema {
    pub schema: PolicySchema,
    pub source: String,
}

impl RPolicySchema {
    /// Reads the schema as Dogwood does, which checks most of it only when a policy set lowers
    /// against it.
    fn new(ruby: &Ruby, source: String) -> Result<Self, Error> {
        without_gvl(ruby, || {
            PolicySchema::from_cedarschema_str(&source)
                .map_err(|e| OpError::from_diagnostic(&e, source.clone()))
        })?
        .map(|schema| RPolicySchema { schema, source })
        .map_err(|e| error::raise(ruby, &POLICY_SCHEMA_ERROR, &e))
    }
}

pub fn init(ruby: &Ruby, module: &RModule) -> Result<(), Error> {
    let class = module.define_class("PolicySchema", ruby.class_object())?;
    class.define_singleton_method("new", function!(RPolicySchema::new, 1))?;

    Ok(())
}
