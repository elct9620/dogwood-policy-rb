use dogwood_ops::{AuthorizerDecision, Verdict};
use magnus::{method, Error, Module, RHash, Ruby, Symbol};

use crate::{utils::UtcTime, DOGWOOD_POLICY};

/// The decision for one event: the verdict, and why.
#[magnus::wrap(class = "DogwoodPolicy::AuthorizerDecision")]
pub struct RAuthorizerDecision(AuthorizerDecision);

impl RAuthorizerDecision {
    fn index(&self) -> usize {
        self.0.index
    }

    fn timestamp(&self) -> UtcTime {
        UtcTime(self.0.timestamp)
    }

    fn verdict(ruby: &Ruby, rb_self: &Self) -> Symbol {
        verdict_symbol(ruby, &rb_self.0.verdict)
    }

    fn is_allowed(&self) -> bool {
        self.0.allowed
    }

    fn determining_rules(&self) -> Vec<usize> {
        self.0.determining_rules.clone()
    }

    fn errors(&self) -> Vec<String> {
        self.0.errors.clone()
    }

    /// The decision's fields by name; `allowed?` is left out, as the verdict tells it.
    fn to_h(ruby: &Ruby, rb_self: &Self) -> Result<RHash, Error> {
        let hash = ruby.hash_new();
        hash.aset(ruby.to_symbol("index"), rb_self.index())?;
        hash.aset(ruby.to_symbol("timestamp"), rb_self.timestamp())?;
        hash.aset(ruby.to_symbol("verdict"), Self::verdict(ruby, rb_self))?;
        hash.aset(
            ruby.to_symbol("determining_rules"),
            rb_self.determining_rules(),
        )?;
        hash.aset(ruby.to_symbol("errors"), rb_self.errors())?;
        Ok(hash)
    }
}

/// `:allow` or `:deny`, as Dogwood writes a verdict.
pub fn verdict_symbol(ruby: &Ruby, verdict: &Verdict) -> Symbol {
    match verdict {
        Verdict::Allow => ruby.to_symbol("allow"),
        Verdict::Deny => ruby.to_symbol("deny"),
    }
}

impl From<AuthorizerDecision> for RAuthorizerDecision {
    fn from(decision: AuthorizerDecision) -> Self {
        RAuthorizerDecision(decision)
    }
}

pub fn init(ruby: &Ruby) -> Result<(), Error> {
    let module = ruby.get_inner(&DOGWOOD_POLICY);
    let class = module.define_class("AuthorizerDecision", ruby.class_object())?;
    class.define_method("index", method!(RAuthorizerDecision::index, 0))?;
    class.define_method("timestamp", method!(RAuthorizerDecision::timestamp, 0))?;
    class.define_method("verdict", method!(RAuthorizerDecision::verdict, 0))?;
    class.define_method("allowed?", method!(RAuthorizerDecision::is_allowed, 0))?;
    class.define_method(
        "determining_rules",
        method!(RAuthorizerDecision::determining_rules, 0),
    )?;
    class.define_method("errors", method!(RAuthorizerDecision::errors, 0))?;
    class.define_method("to_h", method!(RAuthorizerDecision::to_h, 0))?;

    Ok(())
}
