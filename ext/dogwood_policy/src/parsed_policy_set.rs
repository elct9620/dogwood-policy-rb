use dogwood_ops::{dogwood_language::ParsedPolicySet, OpError, PolicySummary};
use magnus::{
    function, method, scan_args::scan_args, Error, Module, Object, RArray, RModule, Ruby, Value,
};

use crate::{
    error::{self, POLICY_SET_ERROR},
    informalization::RInformalization,
    lowered_policy_set::RLoweredPolicySet,
    policy_schema::RPolicySchema,
    service_schema::{RServiceSchema, ServiceSources},
    utils::without_gvl,
};

/// A Dogwood policy set parsed and macro-expanded against a service schema, before any action
/// schema: it reports syntax and macro errors, and leaves the schema-dependent ones to
/// lowering and validation.
#[magnus::wrap(class = "DogwoodPolicy::ParsedPolicySet")]
pub struct RParsedPolicySet {
    parsed: ParsedPolicySet,
    source: String,
    service: ServiceSources,
}

impl RParsedPolicySet {
    fn new(ruby: &Ruby, source: String, service: &RServiceSchema) -> Result<Self, Error> {
        without_gvl(ruby, || {
            ParsedPolicySet::parse(&source, &service.schema)
                .map_err(|e| OpError::from_diagnostic(&e, source.clone()))
        })?
        .map(|parsed| RParsedPolicySet {
            parsed,
            source,
            service: service.sources.clone(),
        })
        .map_err(|e| error::raise(ruby, &POLICY_SET_ERROR, &e))
    }

    fn policy_count(&self) -> usize {
        self.parsed.policy_count()
    }

    /// What each policy uses, as `dogwood-ops` summarizes a parse.
    fn policies(ruby: &Ruby, rb_self: &Self) -> RArray {
        ruby.ary_from_iter(rb_self.parsed.policies().map(|policy| {
            RPolicySummary(PolicySummary {
                temporal_count: policy.temporal_count(),
                uses_temporal: policy.uses_temporal(),
                provider_invocations: policy.provider_invocations().collect(),
                undeclared_providers: policy.undeclared_providers().collect(),
            })
        }))
    }

    /// Derives the event schema against the action schema and lowers the policies to Cedar.
    /// Type errors are left to `Validator#validate`.
    fn lower(
        ruby: &Ruby,
        rb_self: &Self,
        schema: &RPolicySchema,
    ) -> Result<RLoweredPolicySet, Error> {
        without_gvl(ruby, || {
            rb_self
                .parsed
                .lower(&schema.schema)
                .map_err(|e| OpError::from_diagnostic(&e, rb_self.source.clone()))
        })?
        .map(|lowered| RLoweredPolicySet {
            lowered,
            source: rb_self.source.clone(),
            service: rb_self.service.clone(),
            schema: schema.source.clone(),
        })
        .map_err(|e| error::raise(ruby, &POLICY_SET_ERROR, &e))
    }

    /// The policies in semi-English. With an action schema, a single namespace it declares is
    /// dropped from names; one that does not compile is treated as absent, as Dogwood treats
    /// it. Nothing is validated, so a policy that would not validate is still explained.
    fn explain(ruby: &Ruby, rb_self: &Self, args: &[Value]) -> Result<RInformalization, Error> {
        let args = scan_args::<(), (Option<Option<&RPolicySchema>>,), (), (), (), ()>(args)?;
        let schema = args.optional.0.flatten();
        without_gvl(ruby, || {
            rb_self
                .parsed
                .informalize(schema.map(|schema| &schema.schema))
        })
        .map(RInformalization::from)
    }
}

/// What one parsed policy uses: its temporal clauses and the providers it calls.
#[magnus::wrap(class = "DogwoodPolicy::PolicySummary")]
pub struct RPolicySummary(PolicySummary);

impl RPolicySummary {
    fn temporal_count(&self) -> usize {
        self.0.temporal_count
    }

    fn uses_temporal(&self) -> bool {
        self.0.uses_temporal
    }

    fn provider_invocations(&self) -> Vec<String> {
        self.0.provider_invocations.clone()
    }

    /// The providers it calls that the service schema does not declare.
    fn undeclared_providers(&self) -> Vec<String> {
        self.0.undeclared_providers.clone()
    }
}

pub fn init(ruby: &Ruby, module: &RModule) -> Result<(), Error> {
    let class = module.define_class("ParsedPolicySet", ruby.class_object())?;
    class.define_singleton_method("new", function!(RParsedPolicySet::new, 2))?;
    class.define_method("policy_count", method!(RParsedPolicySet::policy_count, 0))?;
    class.define_method("policies", method!(RParsedPolicySet::policies, 0))?;
    class.define_method("lower", method!(RParsedPolicySet::lower, 1))?;
    class.define_method("explain", method!(RParsedPolicySet::explain, -1))?;

    let summary = module.define_class("PolicySummary", ruby.class_object())?;
    summary.define_method("temporal_count", method!(RPolicySummary::temporal_count, 0))?;
    summary.define_method("uses_temporal?", method!(RPolicySummary::uses_temporal, 0))?;
    summary.define_method(
        "provider_invocations",
        method!(RPolicySummary::provider_invocations, 0),
    )?;
    summary.define_method(
        "undeclared_providers",
        method!(RPolicySummary::undeclared_providers, 0),
    )?;

    Ok(())
}
