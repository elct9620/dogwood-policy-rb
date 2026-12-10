use std::cell::RefCell;

use dogwood_ops::{LiveAuthorizer, OpError};
use magnus::{function, method, Error, Module, Object, RModule, Ruby};

use crate::{
    authorizer_decision::RAuthorizerDecision,
    error::{self, AUTHORIZER_ERROR, EVENT_ERROR},
    event::EventWrapper,
    lowered_policy_set::RLoweredPolicySet,
    utils::on_core_stack,
};

/// One ordered event history: each event it authorizes joins the history later decisions see.
#[magnus::wrap(class = "DogwoodPolicy::Authorizer")]
pub struct RAuthorizer(RefCell<LiveAuthorizer>);

impl RAuthorizer {
    /// Builds from the sources the lowered set keeps, as `LiveAuthorizer` builds only from sources.
    fn new(ruby: &Ruby, policies: &RLoweredPolicySet) -> Result<Self, Error> {
        let service = policies.service.clone();
        on_core_stack(|| {
            LiveAuthorizer::new(
                &policies.source,
                &policies.schema,
                service.event_schema,
                service.providers,
                service.macros,
            )
        })
        .map(|inner| RAuthorizer(RefCell::new(inner)))
        .map_err(|e| error::raise(ruby, &AUTHORIZER_ERROR, &e))
    }

    /// Decides a decision event, or records a history-only one and answers `nil`.
    fn authorize(
        ruby: &Ruby,
        rb_self: &Self,
        event: EventWrapper,
    ) -> Result<Option<RAuthorizerDecision>, Error> {
        on_core_stack(|| -> Result<_, OpError> {
            let event = event.parse()?;
            rb_self.0.borrow_mut().is_authorized(&event)
        })
        .map(|decision| decision.map(RAuthorizerDecision::from))
        .map_err(|e| error::raise(ruby, &EVENT_ERROR, &e))
    }

    /// Forgets the history; the policies stay as they were built.
    fn reset(ruby: &Ruby, rb_self: &Self) -> Result<(), Error> {
        rb_self
            .0
            .borrow_mut()
            .reset()
            .map_err(|e| error::raise(ruby, &AUTHORIZER_ERROR, &e))
    }

    fn decision_count(&self) -> usize {
        self.0.borrow().decision_count()
    }

    fn decision_kinds(&self) -> Vec<String> {
        self.0.borrow().decision_kinds()
    }

    fn event_kinds(&self) -> Vec<String> {
        self.0.borrow().event_kinds()
    }

    fn actions(&self) -> Vec<String> {
        self.0.borrow().actions()
    }

    fn last_timestamp(&self) -> Option<i64> {
        self.0.borrow().last_timestamp()
    }

    /// The size of the policies and the history, as the official bindings show them.
    fn inspect(&self) -> String {
        let inner = self.0.borrow();
        format!(
            "#<DogwoodPolicy::Authorizer actions={} decisions={}>",
            inner.actions().len(),
            inner.decision_count()
        )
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
