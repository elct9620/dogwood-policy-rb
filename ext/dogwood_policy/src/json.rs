use magnus::{value::ReprValue, Error, Module, RModule, Ruby, Value};

use crate::{event::MAX_DEPTH, DOGWOOD_POLICY};

/// The deepest nesting the coder writes, as JSON counts it: by the brackets open, where the event
/// object is the first. Dogwood counts depth from the event, at 0, and admits an empty container
/// at `MAX_DEPTH`, so the deepest event it reads opens one bracket more. No field nests deeper
/// than its event, so the coder rejects nothing Dogwood accepts; it stops a structure that refers
/// to itself.
pub const MAX_NESTING: usize = MAX_DEPTH + 1;

/// Writes a Ruby value as JSON text with the coder of `DogwoodPolicy::JSONSerializable`: value
/// objects give their form by `#as_json`, and any other value without a JSON counterpart raises
/// `JSON::GeneratorError`.
pub fn dump(ruby: &Ruby, value: Value) -> Result<String, Error> {
    let serializable: RModule = ruby
        .get_inner(&DOGWOOD_POLICY)
        .const_get("JSONSerializable")?;
    let coder: Value = serializable.const_get("CODER")?;
    coder.funcall("dump", (value,))
}

pub fn init(ruby: &Ruby) -> Result<(), Error> {
    let serializable = ruby
        .get_inner(&DOGWOOD_POLICY)
        .define_module("JSONSerializable")?;
    serializable.const_set("MAX_NESTING", MAX_NESTING)?;

    Ok(())
}
