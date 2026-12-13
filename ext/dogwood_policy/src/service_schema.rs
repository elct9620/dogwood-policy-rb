use dogwood_ops::{dogwood_language::ServiceSchema, providers::parse_declarations, OpError};
use magnus::{
    function, method,
    scan_args::{get_kwargs, scan_args},
    value::ReprValue,
    Error, Module, Object, RArray, RHash, RModule, RString, Ruby, TryConvert, Value,
};

use crate::{
    error::{self, SERVICE_SCHEMA_ERROR},
    json,
    utils::on_core_stack,
};

/// Provider declarations as the JSON text Dogwood reads: given as text, as the data the text
/// would hold, such as a Hash, or as an object that gives that data by `#as_json`.
struct ProvidersWrapper(String);

impl TryConvert for ProvidersWrapper {
    fn try_convert(value: Value) -> Result<Self, Error> {
        let ruby = Ruby::get_with(value);
        if let Some(text) = RString::from_value(value) {
            return text.to_string().map(Self);
        }
        // Rails gives every object #as_json, and its Hash#as_json writes the values in its own
        // forms first; data is left to the coder, which writes them as Dogwood reads them.
        let is_data = RHash::from_value(value).is_some() || RArray::from_value(value).is_some();
        let data = if !is_data && value.respond_to("as_json", false)? {
            value.funcall_public("as_json", ())?
        } else {
            value
        };
        json::dump(&ruby, data).map(Self)
    }
}

/// The sources a service fixes once for every policy set: the event schema, the provider
/// declarations and the macro library. Omitted, each is Dogwood's default.
struct ServiceSources {
    event_schema: Option<String>,
    providers: Option<String>,
    macros: Option<String>,
}

impl ServiceSources {
    /// Builds the schema as `dogwood-ops` builds it for every operation, with the provider
    /// declarations read as the bindings read them: a `scriptFile` they cannot resolve is an
    /// error here rather than a deny on every later decision. Also returns the warnings the
    /// declarations raise, which the builder would drop.
    fn build(&self) -> Result<(ServiceSchema, Vec<String>), OpError> {
        if self.event_schema.is_none() && self.providers.is_none() && self.macros.is_none() {
            return Ok((ServiceSchema::defaults(), Vec::new()));
        }

        let mut builder = ServiceSchema::builder();
        let mut warnings = Vec::new();
        if let Some(source) = &self.event_schema {
            builder = builder.event_schema_str(source);
        }
        if let Some(json) = &self.providers {
            let declarations = parse_declarations(json)?;
            warnings = declarations.warnings();
            builder = builder.providers(declarations);
        }
        if let Some(source) = &self.macros {
            builder = builder.macros_str(source);
        }
        builder
            .build()
            .map(|schema| (schema, warnings))
            .map_err(|e| OpError::from_diagnostic(&e, None))
    }
}

/// The service-provided half of a Dogwood schema, which every policy set parses against.
#[magnus::wrap(class = "DogwoodPolicy::ServiceSchema")]
pub struct RServiceSchema {
    pub schema: ServiceSchema,
    warnings: Vec<String>,
}

impl RServiceSchema {
    fn new(ruby: &Ruby, args: &[Value]) -> Result<Self, Error> {
        let args = scan_args::<(), (), (), (), RHash, ()>(args)?;
        type Optional = (
            Option<Option<String>>,
            Option<Option<ProvidersWrapper>>,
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
            providers: providers.flatten().map(|providers| providers.0),
            macros: macros.flatten(),
        };

        on_core_stack(|| sources.build())
            .map(|(schema, warnings)| RServiceSchema { schema, warnings })
            .map_err(|e| error::raise(ruby, &SERVICE_SCHEMA_ERROR, &e))
    }

    /// What the provider declarations accept but likely do not mean, such as a `paramType`
    /// Dogwood does not know and reads as `String`.
    fn warnings(&self) -> Vec<String> {
        self.warnings.clone()
    }
}

pub fn init(ruby: &Ruby, module: &RModule) -> Result<(), Error> {
    let class = module.define_class("ServiceSchema", ruby.class_object())?;
    class.define_singleton_method("new", function!(RServiceSchema::new, -1))?;
    class.define_method("warnings", method!(RServiceSchema::warnings, 0))?;

    Ok(())
}
