use dogwood_ops::ValidateReport;
use magnus::{method, Error, Module, RArray, RModule, Ruby};

use crate::error::Diagnostic;

/// The findings of a validation. Warnings do not fail it.
#[magnus::wrap(class = "DogwoodPolicy::ValidationResult")]
pub struct RValidationResult(ValidateReport);

impl RValidationResult {
    fn is_passed(&self) -> bool {
        self.0.passed
    }

    fn is_passed_without_warnings(&self) -> bool {
        self.0.passed_without_warnings
    }

    fn errors(ruby: &Ruby, rb_self: &Self) -> Result<RArray, Error> {
        diagnostics(ruby, &rb_self.0.errors)
    }

    fn warnings(ruby: &Ruby, rb_self: &Self) -> Result<RArray, Error> {
        diagnostics(ruby, &rb_self.0.warnings)
    }
}

fn diagnostics(ruby: &Ruby, findings: &[dogwood_ops::Diagnostic]) -> Result<RArray, Error> {
    let findings = findings
        .iter()
        .map(Diagnostic::try_from)
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| Error::new(ruby.exception_runtime_error(), e.to_string()))?;
    Ok(ruby.ary_from_iter(findings))
}

impl From<ValidateReport> for RValidationResult {
    fn from(report: ValidateReport) -> Self {
        RValidationResult(report)
    }
}

pub fn init(ruby: &Ruby, module: &RModule) -> Result<(), Error> {
    let class = module.define_class("ValidationResult", ruby.class_object())?;
    class.define_method("passed?", method!(RValidationResult::is_passed, 0))?;
    class.define_method(
        "passed_without_warnings?",
        method!(RValidationResult::is_passed_without_warnings, 0),
    )?;
    class.define_method("errors", method!(RValidationResult::errors, 0))?;
    class.define_method("warnings", method!(RValidationResult::warnings, 0))?;

    Ok(())
}
