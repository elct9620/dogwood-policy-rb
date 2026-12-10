use dogwood_ops::OpError;
use magnus::{
    exception::ExceptionClass, kwargs, value::Lazy, Class, Error, Exception, Module, Ruby,
};

use crate::DOGWOOD_POLICY;

pub use diagnostic::Diagnostic;

mod diagnostic;

// Each class is defined in lib/dogwood_policy/error.rb, which loads before the extension.
pub static AUTHORIZER_ERROR: Lazy<ExceptionClass> = Lazy::new(|ruby| {
    ruby.get_inner(&DOGWOOD_POLICY)
        .const_get("AuthorizerError")
        .unwrap()
});

pub static SERVICE_SCHEMA_ERROR: Lazy<ExceptionClass> = Lazy::new(|ruby| {
    ruby.get_inner(&DOGWOOD_POLICY)
        .const_get("ServiceSchemaError")
        .unwrap()
});

pub static POLICY_SCHEMA_ERROR: Lazy<ExceptionClass> = Lazy::new(|ruby| {
    ruby.get_inner(&DOGWOOD_POLICY)
        .const_get("PolicySchemaError")
        .unwrap()
});

pub static POLICY_SET_ERROR: Lazy<ExceptionClass> = Lazy::new(|ruby| {
    ruby.get_inner(&DOGWOOD_POLICY)
        .const_get("PolicySetError")
        .unwrap()
});

pub static TRACE_ERROR: Lazy<ExceptionClass> = Lazy::new(|ruby| {
    ruby.get_inner(&DOGWOOD_POLICY)
        .const_get("TraceError")
        .unwrap()
});

pub static EVENT_ERROR: Lazy<ExceptionClass> = Lazy::new(|ruby| {
    ruby.get_inner(&DOGWOOD_POLICY)
        .const_get("EventError")
        .unwrap()
});

/// Raises `class` with Dogwood's message, keeping its structured diagnostic in `#diagnostic`.
pub fn raise(ruby: &Ruby, class: &Lazy<ExceptionClass>, error: &OpError) -> Error {
    match build(ruby, class, error) {
        Ok(exception) => exception.into(),
        Err(error) => error,
    }
}

fn build(ruby: &Ruby, class: &Lazy<ExceptionClass>, error: &OpError) -> Result<Exception, Error> {
    let diagnostic = Diagnostic::try_from(error)
        .map_err(|e| Error::new(ruby.exception_runtime_error(), e.to_string()))?;
    ruby.get_inner(class)
        .new_instance((error.to_string(), kwargs!("diagnostic" => diagnostic)))
}
