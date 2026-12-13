use std::cell::RefCell;

use dogwood_ops::{
    dogwood_language::{Event, EventBuilder, Value as DogwoodValue},
    live::to_value,
    EntityRef, OpError,
};
use magnus::{
    function, method, typed_data::Obj, value::ReprValue, Error, Module, Object, RModule, RString,
    Ruby, Symbol, TryConvert, Value,
};
use serde::Deserialize;
use serde_json::Value as Json;

use crate::{
    error::{self, EVENT_ERROR},
    event::{from_str, Bounds, EntityUidJson, REvent},
    json,
};

/// Where each part of an event sits, counted from the event as the bounds walk of a Hash event
/// counts it, so an event built here is held to the bounds a Hash event is held to.
/// `{ action, kind, principal, resource }`
const EVENT_MEMBER_DEPTH: usize = 1;
/// `{ logged: { <name>: value } }`, a field in no group
const GROUP_DEPTH: usize = 2;
/// `{ logged: { <group>: { <name>: value } } }`
const FIELD_DEPTH: usize = 3;
/// `{ entities: [{ uid, attrs, parents }] }`
const ENTITY_MEMBER_DEPTH: usize = 3;

/// An event being built. Each method changes it in place and returns it, and `build` gives the
/// event it holds so far, so it can be built again.
#[magnus::wrap(class = "DogwoodPolicy::EventBuilder", free_immediately, size)]
pub struct REventBuilder(RefCell<Building>);

struct Building {
    /// Always present between calls; taken only while a method applies its change.
    builder: Option<EventBuilder>,
    bounds: Bounds,
}

impl REventBuilder {
    /// Starts an event for `action`, its fully qualified id, such as `Drupe::Action::Read`, or
    /// its entity reference, of the given `kind`.
    fn new(ruby: &Ruby, action: ActionWrapper, kind: NameWrapper) -> Result<Self, Error> {
        let NameWrapper(kind) = kind;
        let mut bounds = Bounds {
            values: 1,
            string_length: 0,
        };
        let builder = match action {
            ActionWrapper::QualifiedId(id) => bounds
                .member("action", &Json::String(id.clone()), EVENT_MEMBER_DEPTH)
                .map(|()| Event::builder(&id, &kind)),
            ActionWrapper::Reference(json, EntityRef { ty, id }) => {
                let namespace: Vec<&str> = ty.split("::").collect();
                bounds
                    .member("action", &json, EVENT_MEMBER_DEPTH)
                    .map(|()| Event::builder_for(&namespace, &id, &kind))
            }
        };
        let builder = builder
            .and_then(|builder| {
                bounds
                    .member("kind", &Json::String(kind), EVENT_MEMBER_DEPTH)
                    .map(|()| builder)
            })
            .map_err(|e| event_error(ruby, e))?;
        Ok(Self(RefCell::new(Building {
            builder: Some(builder),
            bounds,
        })))
    }

    /// Admits a change against the bounds, then applies it. Neither touches Ruby, and nothing is
    /// changed when the bounds refuse it.
    fn update(
        ruby: &Ruby,
        rb_self: Obj<Self>,
        admit: impl FnOnce(&mut Bounds) -> Result<(), String>,
        apply: impl FnOnce(EventBuilder) -> EventBuilder,
    ) -> Result<Obj<Self>, Error> {
        {
            let mut building = rb_self.0.borrow_mut();
            let mut bounds = building.bounds;
            admit(&mut bounds).map_err(|e| event_error(ruby, e))?;
            let builder = building.builder.take().expect("a builder between calls");
            building.builder = Some(apply(builder));
            building.bounds = bounds;
        }
        Ok(rb_self)
    }

    fn timestamp(ruby: &Ruby, rb_self: Obj<Self>, timestamp: Value) -> Result<Obj<Self>, Error> {
        let seconds = seconds(ruby, timestamp)?;
        Self::update(ruby, rb_self, |_| Ok(()), |b| b.timestamp(seconds))
    }

    fn principal(ruby: &Ruby, rb_self: Obj<Self>, uid: Value) -> Result<Obj<Self>, Error> {
        let json = to_json(ruby, uid)?;
        let EntityRef { ty, id } = entity_ref(ruby, &json)?;
        Self::update(
            ruby,
            rb_self,
            |bounds| bounds.member("principal", &json, EVENT_MEMBER_DEPTH),
            |b| b.principal_for(&ty, &id),
        )
    }

    fn resource(ruby: &Ruby, rb_self: Obj<Self>, uid: Value) -> Result<Obj<Self>, Error> {
        let json = to_json(ruby, uid)?;
        let EntityRef { ty, id } = entity_ref(ruby, &json)?;
        Self::update(
            ruby,
            rb_self,
            |bounds| bounds.member("resource", &json, EVENT_MEMBER_DEPTH),
            |b| b.resource_for(&ty, &id),
        )
    }

    /// A field of the logged record, which later events' temporal conditions correlate on.
    fn field(
        ruby: &Ruby,
        rb_self: Obj<Self>,
        group: NameWrapper,
        name: NameWrapper,
        value: Value,
    ) -> Result<Obj<Self>, Error> {
        let (json, value) = field_value(ruby, value, 1)?;
        Self::update(
            ruby,
            rb_self,
            |bounds| {
                bounds.string(&group.0)?;
                bounds.member(&name.0, &json, FIELD_DEPTH)
            },
            |b| b.field(&group.0, &name.0, value),
        )
    }

    /// A top-level field of the logged record, such as `requestId`, which is in no group.
    fn logged_field(
        ruby: &Ruby,
        rb_self: Obj<Self>,
        name: NameWrapper,
        value: Value,
    ) -> Result<Obj<Self>, Error> {
        let (json, value) = field_value(ruby, value, 0)?;
        Self::update(
            ruby,
            rb_self,
            |bounds| bounds.member(&name.0, &json, GROUP_DEPTH),
            |b| b.logged_field(&name.0, value),
        )
    }

    /// A field of the request context, which the policies read as `context.<group>.<name>`.
    fn request_context(
        ruby: &Ruby,
        rb_self: Obj<Self>,
        group: NameWrapper,
        name: NameWrapper,
        value: Value,
    ) -> Result<Obj<Self>, Error> {
        let (json, value) = field_value(ruby, value, 1)?;
        Self::update(
            ruby,
            rb_self,
            |bounds| {
                bounds.string(&group.0)?;
                bounds.member(&name.0, &json, FIELD_DEPTH)
            },
            |b| b.request_context(&group.0, &name.0, value),
        )
    }

    /// A top-level field of the request context, which is in no group.
    fn request_context_field(
        ruby: &Ruby,
        rb_self: Obj<Self>,
        name: NameWrapper,
        value: Value,
    ) -> Result<Obj<Self>, Error> {
        let (json, value) = field_value(ruby, value, 0)?;
        Self::update(
            ruby,
            rb_self,
            |bounds| bounds.member(&name.0, &json, GROUP_DEPTH),
            |b| b.request_context_field(&name.0, value),
        )
    }

    /// The attributes of an entity the decision reads, by its reference; repeated calls merge.
    fn entity(
        ruby: &Ruby,
        rb_self: Obj<Self>,
        uid: Value,
        attrs: Value,
    ) -> Result<Obj<Self>, Error> {
        let uid = to_json(ruby, uid)?;
        let EntityRef { ty, id } = entity_ref(ruby, &uid)?;
        let attrs = to_json(ruby, attrs)?;
        let Json::Object(members) = &attrs else {
            return Err(event_error(
                ruby,
                "invalid entity attributes: a Hash of attribute names to values".to_string(),
            ));
        };
        let values = members
            .iter()
            .map(|(name, value)| to_value(value, 0).map(|v| (name.as_str(), v)))
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| event_error(ruby, e))?;
        Self::update(
            ruby,
            rb_self,
            |bounds| {
                bounds.member("uid", &uid, ENTITY_MEMBER_DEPTH)?;
                bounds.member("attrs", &attrs, ENTITY_MEMBER_DEPTH)
            },
            |b| b.entity_for(&ty, &id, values),
        )
    }

    /// The direct parents of an entity, by their references; repeated calls append.
    fn entity_parents(
        ruby: &Ruby,
        rb_self: Obj<Self>,
        uid: Value,
        parents: Value,
    ) -> Result<Obj<Self>, Error> {
        let uid = to_json(ruby, uid)?;
        let EntityRef { ty, id } = entity_ref(ruby, &uid)?;
        let parents_json = to_json(ruby, parents)?;
        let parents = Vec::<EntityUidJson>::deserialize(&parents_json)
            .map(|parents| parents.into_iter().map(EntityRef::from).collect::<Vec<_>>())
            .map_err(|e| event_error(ruby, format!("invalid entity parents: {e}")))?;
        Self::update(
            ruby,
            rb_self,
            |bounds| {
                bounds.member("uid", &uid, ENTITY_MEMBER_DEPTH)?;
                bounds.member("parents", &parents_json, ENTITY_MEMBER_DEPTH)
            },
            |b| {
                let parents = parents.iter().map(|p| (p.ty.as_str(), p.id.as_str()));
                b.parents_for(&ty, &id, parents)
            },
        )
    }

    /// The event built so far; the builder stays as it is, so it can be built again.
    fn build(&self) -> REvent {
        let building = self.0.borrow();
        let builder = building.builder.clone().expect("a builder between calls");
        REvent(builder.build())
    }
}

/// An action, by its fully qualified id, as a `String` or a `Symbol`, or by its entity reference.
enum ActionWrapper {
    QualifiedId(String),
    Reference(Json, EntityRef),
}

impl TryConvert for ActionWrapper {
    fn try_convert(value: Value) -> Result<Self, Error> {
        let ruby = Ruby::get_with(value);
        if RString::from_value(value).is_some() || Symbol::from_value(value).is_some() {
            return NameWrapper::try_convert(value).map(|NameWrapper(id)| Self::QualifiedId(id));
        }
        let json = to_json(&ruby, value)?;
        let reference = entity_ref(&ruby, &json)?;
        Ok(Self::Reference(json, reference))
    }
}

/// A name, such as a group, a field or an event kind, as a `String` or a `Symbol`.
struct NameWrapper(String);

impl TryConvert for NameWrapper {
    fn try_convert(value: Value) -> Result<Self, Error> {
        match Symbol::from_value(value) {
            Some(symbol) => symbol.name().map(|name| Self(name.into_owned())),
            None => String::try_convert(value).map(Self),
        }
    }
}

/// A Ruby value as the JSON Dogwood reads, written as an event's values are written.
fn to_json(ruby: &Ruby, value: Value) -> Result<Json, Error> {
    let text = json::dump(ruby, value)?;
    from_str(&text).map_err(|e| error::raise(ruby, &EVENT_ERROR, &e))
}

/// A field's value as JSON, for the bounds, and as Dogwood's value, at the depth the `.log`
/// parser counts it.
fn field_value(ruby: &Ruby, value: Value, depth: usize) -> Result<(Json, DogwoodValue), Error> {
    let json = to_json(ruby, value)?;
    let value = to_value(&json, depth).map_err(|e| event_error(ruby, e))?;
    Ok((json, value))
}

/// An entity reference in any shape Cedar reads one.
fn entity_ref(ruby: &Ruby, json: &Json) -> Result<EntityRef, Error> {
    EntityUidJson::deserialize(json)
        .map(EntityRef::from)
        .map_err(|e| event_error(ruby, format!("invalid entity reference: {e}")))
}

/// Seconds, from an Integer, or from a `Time` with its fraction dropped, as an event's
/// timestamp is read.
fn seconds(ruby: &Ruby, timestamp: Value) -> Result<i64, Error> {
    if timestamp.funcall::<_, _, bool>("is_a?", (ruby.class_time(),))? {
        return timestamp.funcall("to_i", ());
    }
    i64::try_convert(timestamp)
}

fn event_error(ruby: &Ruby, message: String) -> Error {
    error::raise(ruby, &EVENT_ERROR, &OpError::message(message))
}

pub fn init(ruby: &Ruby, module: &RModule) -> Result<(), Error> {
    let builder = module.define_class("EventBuilder", ruby.class_object())?;
    builder.define_singleton_method("new", function!(REventBuilder::new, 2))?;
    builder.define_method("timestamp", method!(REventBuilder::timestamp, 1))?;
    builder.define_method("principal", method!(REventBuilder::principal, 1))?;
    builder.define_method("resource", method!(REventBuilder::resource, 1))?;
    builder.define_method("field", method!(REventBuilder::field, 3))?;
    builder.define_method("logged_field", method!(REventBuilder::logged_field, 2))?;
    builder.define_method(
        "request_context",
        method!(REventBuilder::request_context, 3),
    )?;
    builder.define_method(
        "request_context_field",
        method!(REventBuilder::request_context_field, 2),
    )?;
    builder.define_method("entity", method!(REventBuilder::entity, 2))?;
    builder.define_method("entity_parents", method!(REventBuilder::entity_parents, 2))?;
    builder.define_method("build", method!(REventBuilder::build, 0))?;

    Ok(())
}
