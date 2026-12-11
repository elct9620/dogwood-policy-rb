use dogwood_ops::{RejectedEvent, ReplayReport, TimepointVerdict};
use magnus::{method, value::Lazy, Error, IntoValue, Module, RArray, RClass, RModule, Ruby, Value};

use crate::{
    authorizer_decision::verdict_symbol,
    utils::{new_diagnostic, UtcTime},
    DOGWOOD_POLICY,
};

// Both classes are defined in lib/, which loads before the extension.
static TIMEPOINT_VERDICT: Lazy<RClass> = Lazy::new(|ruby| {
    ruby.get_inner(&DOGWOOD_POLICY)
        .const_get("TimepointVerdict")
        .unwrap()
});

static REJECTED_EVENT: Lazy<RClass> = Lazy::new(|ruby| {
    ruby.get_inner(&DOGWOOD_POLICY)
        .const_get("RejectedEvent")
        .unwrap()
});

/// The verdicts of a trace replayed through a fresh authorizer, and the history events it
/// rejected.
#[magnus::wrap(class = "DogwoodPolicy::ReplayReport")]
pub struct RReplayReport(ReplayReport);

impl RReplayReport {
    fn verdicts(ruby: &Ruby, rb_self: &Self) -> RArray {
        ruby.ary_from_iter(rb_self.0.verdicts.iter().map(TimepointVerdictWrapper))
    }

    fn rejected(ruby: &Ruby, rb_self: &Self) -> RArray {
        ruby.ary_from_iter(rb_self.0.rejected.iter().map(RejectedEventWrapper))
    }
}

impl From<ReplayReport> for RReplayReport {
    fn from(report: ReplayReport) -> Self {
        RReplayReport(report)
    }
}

struct TimepointVerdictWrapper<'a>(&'a TimepointVerdict);

impl IntoValue for TimepointVerdictWrapper<'_> {
    fn into_value_with(self, handle: &Ruby) -> Value {
        new_diagnostic(
            handle,
            handle.get_inner(&TIMEPOINT_VERDICT),
            &[
                ("@index", self.0.index.into_value_with(handle)),
                ("@position", self.0.position.into_value_with(handle)),
                (
                    "@timestamp",
                    UtcTime(self.0.timestamp).into_value_with(handle),
                ),
                (
                    "@verdict",
                    verdict_symbol(handle, &self.0.verdict).into_value_with(handle),
                ),
                (
                    "@determining_rules",
                    handle
                        .ary_from_iter(self.0.determining_rules.iter().copied())
                        .into_value_with(handle),
                ),
                (
                    "@errors",
                    handle
                        .ary_from_iter(self.0.errors.iter().map(String::as_str))
                        .into_value_with(handle),
                ),
            ],
        )
    }
}

struct RejectedEventWrapper<'a>(&'a RejectedEvent);

impl IntoValue for RejectedEventWrapper<'_> {
    fn into_value_with(self, handle: &Ruby) -> Value {
        new_diagnostic(
            handle,
            handle.get_inner(&REJECTED_EVENT),
            &[
                ("@position", self.0.position.into_value_with(handle)),
                (
                    "@timestamp",
                    UtcTime(self.0.timestamp).into_value_with(handle),
                ),
                ("@reason", self.0.reason.as_str().into_value_with(handle)),
            ],
        )
    }
}

pub fn init(ruby: &Ruby, module: &RModule) -> Result<(), Error> {
    let report = module.define_class("ReplayReport", ruby.class_object())?;
    report.define_method("verdicts", method!(RReplayReport::verdicts, 0))?;
    report.define_method("rejected", method!(RReplayReport::rejected, 0))?;

    Ok(())
}
