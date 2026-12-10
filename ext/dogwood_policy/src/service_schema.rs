use dogwood_ops::{dogwood_language::ServiceSchema, providers::parse_declarations, OpError};
use magnus::{
    function,
    scan_args::{get_kwargs, scan_args},
    Error, Module, Object, RHash, RModule, Ruby, Value,
};

use crate::{
    error::{self, SERVICE_SCHEMA_ERROR},
    utils::without_gvl,
};

/// The sources a service fixes once for every policy set: the event schema, the provider
/// declarations and the macro library. Omitted, each is Dogwood's default.
#[derive(Clone, Default)]
pub struct ServiceSources {
    pub event_schema: Option<String>,
    pub providers: Option<String>,
    pub macros: Option<String>,
}

impl ServiceSources {
    /// Builds the schema as `dogwood-ops` builds it for every operation, with the provider
    /// declarations read as the bindings read them: a `scriptFile` they cannot resolve is an
    /// error here rather than a deny on every later decision.
    fn build(&self) -> Result<ServiceSchema, OpError> {
        if self.event_schema.is_none() && self.providers.is_none() && self.macros.is_none() {
            return Ok(ServiceSchema::defaults());
        }

        let mut builder = ServiceSchema::builder();
        if let Some(source) = &self.event_schema {
            builder = builder.event_schema_str(source);
        }
        if let Some(json) = &self.providers {
            builder = builder.providers(parse_declarations(json)?);
        }
        if let Some(source) = &self.macros {
            builder = builder.macros_str(source);
        }
        builder
            .build()
            .map_err(|e| OpError::from_diagnostic(&e, None))
    }
}

/// The service-provided half of a Dogwood schema, which every policy set parses against.
#[magnus::wrap(class = "DogwoodPolicy::ServiceSchema")]
pub struct RServiceSchema {
    pub schema: ServiceSchema,
    pub sources: ServiceSources,
}

impl RServiceSchema {
    fn new(ruby: &Ruby, args: &[Value]) -> Result<Self, Error> {
        let args = scan_args::<(), (), (), (), RHash, ()>(args)?;
        type Optional = (
            Option<Option<String>>,
            Option<Option<String>>,
            Option<Option<String>>,
        );
        let kwargs = get_kwargs::<_, (), Optional, ()>(
            args.keywords,
            &[],
            &["event_schema", "providers", "macros"],
        )?;
        let (event_schema, providers, macros) = kwargs.optional;
        let sources = ServiceSources {
            event_schema: event_schema.flatten(),
            providers: providers.flatten(),
            macros: macros.flatten(),
        };

        without_gvl(ruby, || sources.build())?
            .map(|schema| RServiceSchema { schema, sources })
            .map_err(|e| error::raise(ruby, &SERVICE_SCHEMA_ERROR, &e))
    }
}

pub fn init(ruby: &Ruby, module: &RModule) -> Result<(), Error> {
    let class = module.define_class("ServiceSchema", ruby.class_object())?;
    class.define_singleton_method("new", function!(RServiceSchema::new, -1))?;

    Ok(())
}
