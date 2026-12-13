use magnus::{value::Lazy, Error, RModule, Ruby};

mod authorizer;
mod authorizer_decision;
mod error;
mod event;
mod event_builder;
mod informalization;
mod json;
mod lowered_policy_set;
mod parsed_policy_set;
mod policy_schema;
mod replay_report;
mod service_schema;
mod utils;
mod validation_result;
mod validator;

static DOGWOOD_POLICY: Lazy<RModule> =
    Lazy::new(|ruby| ruby.define_module("DogwoodPolicy").unwrap());

#[magnus::init]
fn init(ruby: &Ruby) -> Result<(), Error> {
    let module = ruby.get_inner(&DOGWOOD_POLICY);

    authorizer_decision::init(ruby)?;
    service_schema::init(ruby, &module)?;
    policy_schema::init(ruby, &module)?;
    parsed_policy_set::init(ruby, &module)?;
    lowered_policy_set::init(ruby, &module)?;
    replay_report::init(ruby, &module)?;
    informalization::init(ruby, &module)?;
    validation_result::init(ruby, &module)?;
    validator::init(ruby, &module)?;
    event::init(ruby, &module)?;
    event_builder::init(ruby, &module)?;
    authorizer::init(ruby, &module)?;

    Ok(())
}
