use dogwood_ops::{dogwood_language::Validator, error::project, ValidateReport};
use magnus::{function, method, Error, Module, Object, RModule, Ruby};

use crate::{
    lowered_policy_set::RLoweredPolicySet, utils::without_gvl, validation_result::RValidationResult,
};

/// Type-checks a lowered policy set. It takes no schema: the schema it checks against, the
/// action schema augmented with what the policies hoist, travels with the lowered set.
#[magnus::wrap(class = "DogwoodPolicy::Validator")]
pub struct RValidator(Validator);

impl RValidator {
    fn new() -> Self {
        RValidator(Validator::new())
    }

    /// Reports every finding, as `dogwood-ops` reports a validation.
    fn validate(
        ruby: &Ruby,
        rb_self: &Self,
        policies: &RLoweredPolicySet,
    ) -> Result<RValidationResult, Error> {
        let result = without_gvl(ruby, || rb_self.0.validate(&policies.lowered))?;
        Ok(RValidationResult::from(ValidateReport {
            passed: result.validation_passed(),
            passed_without_warnings: result.validation_passed_without_warnings(),
            errors: result.validation_errors().map(|e| project(e)).collect(),
            warnings: result.validation_warnings().map(|w| project(w)).collect(),
        }))
    }
}

pub fn init(ruby: &Ruby, module: &RModule) -> Result<(), Error> {
    let class = module.define_class("Validator", ruby.class_object())?;
    class.define_singleton_method("new", function!(RValidator::new, 0))?;
    class.define_method("validate", method!(RValidator::validate, 1))?;

    Ok(())
}
