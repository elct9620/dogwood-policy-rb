use std::sync::Mutex;

use dogwood_ops::{LiveAuthorizer, OpError};
use magnus::{function, method, Error, Module, Object, RModule, Ruby};

use crate::{
    authorizer_decision::RAuthorizerDecision,
    error::{self, AUTHORIZER_ERROR, EVENT_ERROR},
    event::EventWrapper,
    lowered_policy_set::RLoweredPolicySet,
    utils::{on_core_stack, without_gvl},
};

/// One ordered event history: each event it authorizes joins the history later decisions see.
/// Calls from several threads are serialized on a lock, as the official Python binding does:
/// the engine is `Send` but not `Sync`. A decision is short, so it keeps the GVL: no thread
/// waits on the lock while another holds the GVL.
#[magnus::wrap(class = "DogwoodPolicy::Authorizer")]
pub struct RAuthorizer(Mutex<LiveAuthorizer>);

impl RAuthorizer {
    /// Builds from the sources the lowered set keeps, as `LiveAuthorizer` builds only from sources.
    fn new(ruby: &Ruby, policies: &RLoweredPolicySet) -> Result<Self, Error> {
        let service = policies.service.clone();
        without_gvl(ruby, || {
            LiveAuthorizer::new(
                &policies.source,
                &policies.schema,
                service.event_schema,
                service.providers,
                service.macros,
            )
        })?
        .map(|inner| RAuthorizer(Mutex::new(inner)))
        .map_err(|e| error::raise(ruby, &AUTHORIZER_ERROR, &e))
    }

    /// Runs `f` on the engine under the lock. A lock poisoned by an earlier panic fails closed:
    /// the history may be half updated, so every later call raises instead of deciding from it.
    fn with<T>(&self, ruby: &Ruby, f: impl FnOnce(&mut LiveAuthorizer) -> T) -> Result<T, Error> {
        self.0
            .lock()
            .map(|mut inner| on_core_stack(|| f(&mut inner)))
            .map_err(|_| {
                error::raise(
                    ruby,
                    &AUTHORIZER_ERROR,
                    &OpError::message(
                        "this authorizer is unusable: an earlier call panicked mid-decision",
                    ),
                )
            })
    }

    /// Decides a decision event, or records a history-only one and answers `nil`.
    fn authorize(
        ruby: &Ruby,
        rb_self: &Self,
        event: EventWrapper,
    ) -> Result<Option<RAuthorizerDecision>, Error> {
        rb_self
            .with(ruby, |inner| -> Result<_, OpError> {
                inner.is_authorized(&event.parse()?)
            })?
            .map(|decision| decision.map(RAuthorizerDecision::from))
            .map_err(|e| error::raise(ruby, &EVENT_ERROR, &e))
    }

    /// Forgets the history; the policies stay as they were built.
    fn reset(ruby: &Ruby, rb_self: &Self) -> Result<(), Error> {
        rb_self
            .with(ruby, |inner| inner.reset())?
            .map_err(|e| error::raise(ruby, &AUTHORIZER_ERROR, &e))
    }

    fn decision_count(ruby: &Ruby, rb_self: &Self) -> Result<usize, Error> {
        rb_self.with(ruby, |inner| inner.decision_count())
    }

    fn decision_kinds(ruby: &Ruby, rb_self: &Self) -> Result<Vec<String>, Error> {
        rb_self.with(ruby, |inner| inner.decision_kinds())
    }

    fn event_kinds(ruby: &Ruby, rb_self: &Self) -> Result<Vec<String>, Error> {
        rb_self.with(ruby, |inner| inner.event_kinds())
    }

    fn actions(ruby: &Ruby, rb_self: &Self) -> Result<Vec<String>, Error> {
        rb_self.with(ruby, |inner| inner.actions())
    }

    fn last_timestamp(ruby: &Ruby, rb_self: &Self) -> Result<Option<i64>, Error> {
        rb_self.with(ruby, |inner| inner.last_timestamp())
    }

    /// The size of the policies and the history, as the official bindings show them.
    fn inspect(ruby: &Ruby, rb_self: &Self) -> Result<String, Error> {
        rb_self.with(ruby, |inner| {
            format!(
                "#<DogwoodPolicy::Authorizer actions={} decisions={}>",
                inner.actions().len(),
                inner.decision_count()
            )
        })
    }
}

pub fn init(ruby: &Ruby, module: &RModule) -> Result<(), Error> {
    let class = module.define_class("Authorizer", ruby.class_object())?;
    class.define_singleton_method("new", function!(RAuthorizer::new, 1))?;
    class.define_method("authorize", method!(RAuthorizer::authorize, 1))?;
    class.define_method("reset", method!(RAuthorizer::reset, 0))?;
    class.define_method("decision_count", method!(RAuthorizer::decision_count, 0))?;
    class.define_method("decision_kinds", method!(RAuthorizer::decision_kinds, 0))?;
    class.define_method("event_kinds", method!(RAuthorizer::event_kinds, 0))?;
    class.define_method("actions", method!(RAuthorizer::actions, 0))?;
    class.define_method("last_timestamp", method!(RAuthorizer::last_timestamp, 0))?;
    class.define_method("inspect", method!(RAuthorizer::inspect, 0))?;

    Ok(())
}
