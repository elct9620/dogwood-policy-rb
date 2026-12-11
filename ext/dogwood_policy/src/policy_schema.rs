use dogwood_ops::{
    dogwood_language::{cedar, PolicySchema},
    OpError,
};
use magnus::{function, method, Error, Module, Object, RModule, Ruby};

use crate::{
    error::{self, POLICY_SCHEMA_ERROR},
    utils::{on_core_stack, without_gvl},
};

/// The action-schema half of a Dogwood schema: a Cedar schema, which a policy set lowers against.
/// It keeps its source, which Cedar reads again when the schema is checked on its own.
#[magnus::wrap(class = "DogwoodPolicy::PolicySchema")]
pub struct RPolicySchema {
    pub schema: PolicySchema,
    source: String,
}

impl RPolicySchema {
    /// Reads the schema as Dogwood does, which checks most of it only when a policy set lowers
    /// against it: whether it fits depends on the policies, whose lowering adds to it.
    fn new(ruby: &Ruby, source: String) -> Result<Self, Error> {
        on_core_stack(|| PolicySchema::from_cedarschema_str(&source))
            .map_err(|e| OpError::from_diagnostic(&e, source.clone()))
            .map(|schema| RPolicySchema { schema, source })
            .map_err(|e| error::raise(ruby, &POLICY_SCHEMA_ERROR, &e))
    }

    /// Cedar's reading of the schema, as `dogwood-ops` checks an action schema on its own
    /// (`ops::check_action_schema`), without a byte-order mark: the warnings of what Cedar
    /// accepts but likely is not meant, or the finding in the schema's source. The nesting bound
    /// `dogwood-ops` applies first was already applied when the schema was built.
    fn check_action_schema(&self) -> Result<Vec<String>, OpError> {
        let source = self.source.strip_prefix('\u{FEFF}').unwrap_or(&self.source);
        cedar::Schema::from_cedarschema_str(source)
            .map(|(_, warnings)| warnings.map(|warning| warning.to_string()).collect())
            .map_err(|e| OpError::from_diagnostic(&e, source.to_string()))
    }

    /// Checks the schema on its own, so a broken schema is told from a broken policy before
    /// lowering: returns the warnings, or raises with the finding in the schema's source.
    /// Cedar's reading takes milliseconds as the schema grows, so it releases the GVL.
    fn check(ruby: &Ruby, rb_self: &Self) -> Result<Vec<String>, Error> {
        without_gvl(ruby, || rb_self.check_action_schema())?
            .map_err(|e| error::raise(ruby, &POLICY_SCHEMA_ERROR, &e))
    }
}

pub fn init(ruby: &Ruby, module: &RModule) -> Result<(), Error> {
    let class = module.define_class("PolicySchema", ruby.class_object())?;
    class.define_singleton_method("new", function!(RPolicySchema::new, 1))?;
    class.define_method("check", method!(RPolicySchema::check, 0))?;

    Ok(())
}
