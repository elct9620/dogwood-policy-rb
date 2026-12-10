use dogwood_ops::OpError;
use magnus::{
    exception::ExceptionClass, kwargs, value::Lazy, Class, Error, Exception, Module, Ruby,
};

use crate::DOGWOOD_POLICY;

pub use diagnostic::Diagnostic;

mod diagnostic;

/// The base of every error Dogwood raises, so one `rescue DogwoodPolicy::Error` catches them all.
pub static ERROR: Lazy<ExceptionClass> = Lazy::new(|ruby| {
    ruby.get_inner(&DOGWOOD_POLICY)
        .define_error("Error", ruby.exception_standard_error())
        .unwrap()
});

/// An `Authorizer` that cannot be built from its policies and schemas.
pub static AUTHORIZER_ERROR: Lazy<ExceptionClass> = Lazy::new(|ruby| {
    ruby.get_inner(&DOGWOOD_POLICY)
        .define_error("AuthorizerError", ruby.get_inner(&ERROR))
        .unwrap()
});

/// A `ServiceSchema` that cannot be built from its event schema, provider declarations and macros.
pub static SERVICE_SCHEMA_ERROR: Lazy<ExceptionClass> = Lazy::new(|ruby| {
    ruby.get_inner(&DOGWOOD_POLICY)
        .define_error("ServiceSchemaError", ruby.get_inner(&ERROR))
        .unwrap()
});

/// A `PolicySchema` that cannot be built from its Cedar action schema.
pub static POLICY_SCHEMA_ERROR: Lazy<ExceptionClass> = Lazy::new(|ruby| {
    ruby.get_inner(&DOGWOOD_POLICY)
        .define_error("PolicySchemaError", ruby.get_inner(&ERROR))
        .unwrap()
});

/// A policy set that cannot be parsed from its source, or lowered against its schemas.
pub static POLICY_SET_ERROR: Lazy<ExceptionClass> = Lazy::new(|ruby| {
    ruby.get_inner(&DOGWOOD_POLICY)
        .define_error("PolicySetError", ruby.get_inner(&ERROR))
        .unwrap()
});

/// An event that is neither decided nor recorded in the history.
pub static EVENT_ERROR: Lazy<ExceptionClass> = Lazy::new(|ruby| {
    ruby.get_inner(&DOGWOOD_POLICY)
        .define_error("EventError", ruby.get_inner(&ERROR))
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

pub fn init(ruby: &Ruby) -> Result<(), Error> {
    diagnostic::init(ruby)?;
    Lazy::force(&ERROR, ruby);
    Lazy::force(&SERVICE_SCHEMA_ERROR, ruby);
    Lazy::force(&POLICY_SCHEMA_ERROR, ruby);
    Lazy::force(&POLICY_SET_ERROR, ruby);
    Lazy::force(&AUTHORIZER_ERROR, ruby);
    Lazy::force(&EVENT_ERROR, ruby);

    Ok(())
}
