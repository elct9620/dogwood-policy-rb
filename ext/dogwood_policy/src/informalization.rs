use dogwood_ops::dogwood_language::{Informalization, Phrase};
use magnus::{method, value::Lazy, Error, IntoValue, Module, RArray, RClass, RModule, Ruby, Value};

use crate::{utils::new_diagnostic, DOGWOOD_POLICY};

// Defined in lib/, which loads before the extension.
static PHRASE: Lazy<RClass> =
    Lazy::new(|ruby| ruby.get_inner(&DOGWOOD_POLICY).const_get("Phrase").unwrap());

/// A policy set in semi-English: the event schema's pins, when a temporal clause needs them,
/// then one phrase tree per rule.
#[magnus::wrap(class = "DogwoodPolicy::Informalization")]
pub struct RInformalization(Informalization);

impl RInformalization {
    fn preamble(&self) -> Option<PhraseWrapper<'_>> {
        self.0.preamble.as_ref().map(PhraseWrapper)
    }

    fn rules(ruby: &Ruby, rb_self: &Self) -> RArray {
        ruby.ary_from_iter(rb_self.0.rules.iter().map(PhraseWrapper))
    }

    fn to_s(&self) -> String {
        self.0.to_string()
    }
}

impl From<Informalization> for RInformalization {
    fn from(informalization: Informalization) -> Self {
        RInformalization(informalization)
    }
}

struct PhraseWrapper<'a>(&'a Phrase);

impl IntoValue for PhraseWrapper<'_> {
    fn into_value_with(self, handle: &Ruby) -> Value {
        let span = self
            .0
            .span
            .map(|(start, end)| handle.range_new(start, end, true).unwrap());
        new_diagnostic(
            handle,
            handle.get_inner(&PHRASE),
            &[
                (
                    "@template",
                    self.0.template.as_str().into_value_with(handle),
                ),
                (
                    "@children",
                    handle
                        .ary_from_iter(self.0.children.iter().map(PhraseWrapper))
                        .into_value_with(handle),
                ),
                ("@span", span.into_value_with(handle)),
                (
                    "@layout",
                    layout_symbol(handle, self.0).into_value_with(handle),
                ),
                ("@text", self.0.to_string().into_value_with(handle)),
            ],
        )
    }
}

/// The layout under the name Dogwood serializes it with, so a layout Dogwood adds needs no
/// change here.
fn layout_symbol(ruby: &Ruby, phrase: &Phrase) -> Option<magnus::Symbol> {
    match serde_json::to_value(phrase.layout) {
        Ok(serde_json::Value::String(name)) => Some(ruby.to_symbol(name)),
        _ => None,
    }
}

pub fn init(ruby: &Ruby, module: &RModule) -> Result<(), Error> {
    let class = module.define_class("Informalization", ruby.class_object())?;
    class.define_method("preamble", method!(RInformalization::preamble, 0))?;
    class.define_method("rules", method!(RInformalization::rules, 0))?;
    class.define_method("to_s", method!(RInformalization::to_s, 0))?;

    Ok(())
}
