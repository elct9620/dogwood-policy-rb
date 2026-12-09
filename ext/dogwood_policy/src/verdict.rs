use std::fmt;

use dogwood_ops::Verdict;
use magnus::{
    method,
    typed_data::IsEql,
    value::{Lazy, ReprValue},
    Class, Error, IntoValue, Module, RClass, Ruby, TryConvert, Value,
};

use crate::DOGWOOD_POLICY;

static VERDICT: Lazy<RClass> = Lazy::new(|ruby| {
    ruby.get_inner(&DOGWOOD_POLICY)
        .define_class("Verdict", ruby.class_object())
        .unwrap()
});

pub static VERDICT_ALLOW: Lazy<Value> =
    Lazy::new(|ruby| RVerdict(Verdict::Allow).into_value_with(ruby));

pub static VERDICT_DENY: Lazy<Value> =
    Lazy::new(|ruby| RVerdict(Verdict::Deny).into_value_with(ruby));

/// Whether a decision allowed or denied, as constants that stand in for Dogwood's enum.
#[magnus::wrap(class = "DogwoodPolicy::Verdict")]
pub struct RVerdict(Verdict);

impl IsEql for RVerdict {
    fn is_eql(&self, other: Value) -> bool {
        match <&RVerdict>::try_convert(other) {
            Ok(other) => self.0 == other.0,
            Err(_) => (self.0 == Verdict::Allow) == other.to_bool(),
        }
    }
}

impl fmt::Display for RVerdict {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.0 {
            Verdict::Allow => f.write_str("Allow"),
            Verdict::Deny => f.write_str("Deny"),
        }
    }
}

impl From<Verdict> for RVerdict {
    fn from(verdict: Verdict) -> Self {
        RVerdict(verdict)
    }
}

pub fn init(ruby: &Ruby) -> Result<(), Error> {
    let class = ruby.get_inner(&VERDICT);
    let allow = ruby.get_inner(&VERDICT_ALLOW);
    let deny = ruby.get_inner(&VERDICT_DENY);

    class.undef_default_alloc_func();

    class.const_set("ALLOW", allow)?;
    class.const_set("DENY", deny)?;

    class.define_method("==", method!(<RVerdict as IsEql>::is_eql, 1))?;
    class.define_method("eql?", method!(<RVerdict as IsEql>::is_eql, 1))?;
    class.define_method("to_s", method!(RVerdict::to_string, 0))?;
    class.define_method("inspect", method!(RVerdict::to_string, 0))?;
    Ok(())
}
