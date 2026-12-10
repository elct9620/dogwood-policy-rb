use dogwood_ops::OpError;
use magnus::{value::Lazy, Attr, Error, IntoValue, Module, RClass, Ruby, Value};
use serde::Deserialize;

use crate::{utils::new_diagnostic, DOGWOOD_POLICY};

/// A finding of Dogwood: what went wrong, how severe it is, and where in the source.
static DIAGNOSTIC: Lazy<RClass> = Lazy::new(|ruby| {
    ruby.get_inner(&DOGWOOD_POLICY)
        .define_class("Diagnostic", ruby.class_object())
        .unwrap()
});

/// A span of the source a diagnostic points at, in bytes.
static LABEL: Lazy<RClass> = Lazy::new(|ruby| {
    ruby.get_inner(&DIAGNOSTIC)
        .define_class("Label", ruby.class_object())
        .unwrap()
});

/// `dogwood_ops::Diagnostic` as it serializes, alone or as the finding of an error.
#[derive(Deserialize)]
pub struct Diagnostic {
    severity: String,
    code: Option<String>,
    message: String,
    #[serde(default)]
    labels: Vec<Label>,
    help: Option<String>,
    spanned: bool,
    #[serde(default)]
    related: Vec<Diagnostic>,
}

/// `dogwood_ops::Label`.
#[derive(Deserialize)]
pub struct Label {
    start: usize,
    len: usize,
    message: Option<String>,
}

impl TryFrom<&dogwood_ops::Diagnostic> for Diagnostic {
    type Error = serde_json::Error;

    /// A finding Dogwood reports rather than raises, such as one of a validation.
    fn try_from(diagnostic: &dogwood_ops::Diagnostic) -> Result<Self, Self::Error> {
        serde_json::to_value(diagnostic).and_then(Diagnostic::deserialize)
    }
}

impl TryFrom<&OpError> for Diagnostic {
    type Error = serde_json::Error;

    /// An error's primary finding, with the findings that follow it in `related`.
    fn try_from(error: &OpError) -> Result<Self, Self::Error> {
        serde_json::to_value(error).and_then(Diagnostic::deserialize)
    }
}

impl IntoValue for Diagnostic {
    fn into_value_with(self, handle: &Ruby) -> Value {
        new_diagnostic(
            handle,
            handle.get_inner(&DIAGNOSTIC),
            &[
                (
                    "@severity",
                    handle.to_symbol(&self.severity).into_value_with(handle),
                ),
                ("@code", self.code.into_value_with(handle)),
                ("@message", self.message.into_value_with(handle)),
                (
                    "@labels",
                    handle.ary_from_iter(self.labels).into_value_with(handle),
                ),
                ("@help", self.help.into_value_with(handle)),
                ("@spanned", self.spanned.into_value_with(handle)),
                (
                    "@related",
                    handle.ary_from_iter(self.related).into_value_with(handle),
                ),
            ],
        )
    }
}

impl IntoValue for Label {
    fn into_value_with(self, handle: &Ruby) -> Value {
        new_diagnostic(
            handle,
            handle.get_inner(&LABEL),
            &[
                ("@start", self.start.into_value_with(handle)),
                ("@len", self.len.into_value_with(handle)),
                ("@message", self.message.into_value_with(handle)),
            ],
        )
    }
}

pub fn init(ruby: &Ruby) -> Result<(), Error> {
    let diagnostic = ruby.get_inner(&DIAGNOSTIC);
    for name in [
        "severity", "code", "message", "labels", "help", "spanned", "related",
    ] {
        diagnostic.define_attr(name, Attr::Read)?;
    }

    let label = ruby.get_inner(&LABEL);
    for name in ["start", "len", "message"] {
        label.define_attr(name, Attr::Read)?;
    }

    Ok(())
}
