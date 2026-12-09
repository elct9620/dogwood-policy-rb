use magnus::{value::Lazy, Error, RModule, Ruby};

mod authorizer;
mod authorizer_decision;
mod error;
mod event;
mod json;
mod utils;
mod verdict;

static DOGWOOD_POLICY: Lazy<RModule> =
    Lazy::new(|ruby| ruby.define_module("DogwoodPolicy").unwrap());

#[magnus::init]
fn init(ruby: &Ruby) -> Result<(), Error> {
    let module = ruby.get_inner(&DOGWOOD_POLICY);

    error::init(ruby)?;
    json::init(ruby)?;
    verdict::init(ruby)?;
    authorizer_decision::init(ruby)?;
    authorizer::init(ruby, &module)?;

    Ok(())
}
