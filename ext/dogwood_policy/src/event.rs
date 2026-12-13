use std::collections::BTreeMap;

use dogwood_ops::{
    bounds::{add_string, admit, check_json_text, EVENT_FRAMING_DEPTH, MAX_VALUE_DEPTH},
    dogwood_language::Event,
    EntityInput, EntityRef, EventInput, OpError,
};
use magnus::{
    method, typed_data::Obj, value::ReprValue, Error, IntoValue, Module, RHash, RModule, Ruby,
    TryConvert, TypedData, Value,
};
use serde::Deserialize;
use serde_json::Value as Json;

use crate::{json, utils::UtcTime};

/// The deepest nesting a value may reach within an event, counted from the event itself,
/// as the official bindings count it.
pub const MAX_DEPTH: usize = MAX_VALUE_DEPTH + EVENT_FRAMING_DEPTH;

/// A Ruby event: an `Event` an `EventBuilder` built, or a Hash written as the JSON Dogwood
/// reads, which `parse` turns into Dogwood's `EventInput`.
pub enum EventWrapper {
    Built(Obj<REvent>),
    Input(String),
}

impl TryConvert for EventWrapper {
    fn try_convert(value: Value) -> Result<Self, Error> {
        let ruby = Ruby::get_with(value);
        if value.is_kind_of(REvent::class(&ruby)) {
            return Obj::<REvent>::try_convert(value).map(Self::Built);
        }
        let event = in_seconds(&ruby, to_hash(&ruby, value, "EventInput")?)?;
        json::dump(&ruby, event.as_value()).map(Self::Input)
    }
}

/// The event with a `Time` timestamp written in the seconds Dogwood counts, the fraction dropped
/// as `Time#to_i` drops it, and the given Hash left as it was. A `Time` is what answers
/// `is_a?(Time)`, as Rails' `ActiveSupport::TimeWithZone` does too.
fn in_seconds(ruby: &Ruby, event: RHash) -> Result<RHash, Error> {
    for key in [
        ruby.to_symbol("timestamp").into_value_with(ruby),
        ruby.str_new("timestamp").into_value_with(ruby),
    ] {
        let Some(timestamp) = event.get(key) else {
            continue;
        };
        if timestamp.funcall::<_, _, bool>("is_a?", (ruby.class_time(),))? {
            let seconds: Value = timestamp.funcall("to_i", ())?;
            let patch = ruby.hash_new();
            patch.aset(key, seconds)?;
            return event.funcall("merge", (patch,));
        }
    }
    Ok(event)
}

/// A Hash, or a value Ruby converts to one implicitly by `#to_hash`; any other value raises
/// `TypeError` naming the shape of Dogwood it was given for.
fn to_hash(ruby: &Ruby, value: Value, shape: &str) -> Result<RHash, Error> {
    if let Some(hash) = RHash::from_value(value) {
        return Ok(hash);
    }
    if value.respond_to("to_hash", false)? {
        return RHash::try_convert(value);
    }
    Err(Error::new(
        ruby.exception_type_error(),
        format!("no implicit conversion of {} into {shape}", value.class()),
    ))
}

/// Reads an event's JSON text within the bounds the official bindings apply, so an event they
/// accept is accepted here, and one they reject is rejected before Dogwood sees it.
pub fn parse(text: &str) -> Result<EventInput, OpError> {
    let event = from_str(text)?;
    check_event(&event).map_err(OpError::message)?;
    EventJson::deserialize(event)
        .map(EventInput::from)
        .map_err(|e| OpError::message(format!("invalid event: {e}")))
}

/// Parses JSON text as serde_json does, with the nesting capped first, since the parser then
/// recurses without a limit.
pub(crate) fn from_str(text: &str) -> Result<Json, OpError> {
    check_json_text("event", text, usize::MAX, json::MAX_NESTING).map_err(OpError::message)?;
    let mut deserializer = serde_json::Deserializer::from_str(text);
    deserializer.disable_recursion_limit();
    Json::deserialize(&mut deserializer)
        .and_then(|value| deserializer.end().map(|()| value))
        .map_err(|e| OpError::message(format!("invalid event: {e}")))
}

/// A context or logged record: Dogwood reads its fields by group, as `<group>.<name>`.
type Record = BTreeMap<String, BTreeMap<String, Json>>;

/// Dogwood's `EventInput`, whose action, entity references and entities may also take Cedar's
/// shapes.
#[derive(Deserialize)]
struct EventJson {
    action: ActionJson,
    #[serde(default = "default_kind")]
    kind: String,
    timestamp: i64,
    #[serde(default)]
    principal: Option<EntityUidJson>,
    #[serde(default)]
    resource: Option<EntityUidJson>,
    #[serde(default)]
    logged: Record,
    #[serde(default)]
    context: Record,
    #[serde(default)]
    entities: Vec<EntityJson>,
}

/// The kind of an event that names none, as `dogwood_ops::live::default_kind` gives it.
fn default_kind() -> String {
    "request".to_string()
}

impl From<EventJson> for EventInput {
    fn from(event: EventJson) -> Self {
        EventInput {
            action: event.action.into(),
            kind: event.kind,
            timestamp: event.timestamp,
            principal: event.principal.map(EntityRef::from),
            resource: event.resource.map(EntityRef::from),
            logged: event.logged,
            context: event.context,
            entities: event.entities.into_iter().map(EntityInput::from).collect(),
        }
    }
}

/// An action, by Dogwood's fully qualified id, or by Cedar's entity reference to it.
#[derive(Deserialize)]
#[serde(
    untagged,
    expecting = "an action, its fully qualified id such as `Ns::Action::Id` or its entity reference"
)]
enum ActionJson {
    QualifiedId(String),
    EntityUid(EntityUidJson),
}

impl From<ActionJson> for String {
    /// The qualified id of an action is its namespace, `Ns::Action`, joined to its id, as Dogwood
    /// keys the actions a schema declares; for a reference, its type and its id.
    fn from(action: ActionJson) -> Self {
        match action {
            ActionJson::QualifiedId(id) => id,
            ActionJson::EntityUid(uid) => {
                let EntityRef { ty, id } = uid.into();
                format!("{ty}::{id}")
            }
        }
    }
}

/// An entity reference in any shape Cedar reads one, as Cedar's type of the same name.
#[derive(Deserialize)]
#[serde(
    untagged,
    expecting = "an entity reference, `{ type, id }` or `{ __entity: { type, id } }`"
)]
pub(crate) enum EntityUidJson {
    ExplicitEntityEscape { __entity: EntityRef },
    ImplicitEntityEscape(EntityRef),
}

impl From<EntityUidJson> for EntityRef {
    fn from(uid: EntityUidJson) -> Self {
        match uid {
            EntityUidJson::ExplicitEntityEscape { __entity } => __entity,
            EntityUidJson::ImplicitEntityEscape(entity) => entity,
        }
    }
}

/// An entity in Cedar's shape, `{ uid, attrs, parents }`, or Dogwood's, `{ type, id, attrs,
/// parents }`; its tags, which Dogwood does not read, are left out.
#[derive(Deserialize)]
struct EntityJson {
    #[serde(flatten)]
    identity: EntityIdentity,
    #[serde(default)]
    attrs: BTreeMap<String, Json>,
    #[serde(default)]
    parents: Vec<EntityUidJson>,
}

/// The identity of an entity, as `EntityInput` calls its `type` and `id`: under Cedar's `uid`, or
/// beside its attributes as Dogwood writes it.
#[derive(Deserialize)]
#[serde(
    untagged,
    expecting = "an entity named by `uid`, or by `type` and `id`"
)]
enum EntityIdentity {
    Uid { uid: EntityUidJson },
    TypeAndId(EntityRef),
}

impl From<EntityJson> for EntityInput {
    fn from(entity: EntityJson) -> Self {
        let EntityRef { ty, id } = match entity.identity {
            EntityIdentity::Uid { uid } => uid.into(),
            EntityIdentity::TypeAndId(entity) => entity,
        };
        EntityInput {
            ty,
            id,
            attrs: entity.attrs,
            parents: entity.parents.into_iter().map(EntityRef::from).collect(),
        }
    }
}

/// The bounds walk of the official bindings: the value count and the nesting are checked as a
/// container's children are admitted, and every string counts toward the total length.
fn check_event(event: &Json) -> Result<(), String> {
    Bounds {
        values: 1,
        string_length: 0,
    }
    .walk(event, 0)
}

/// What an event has used of the bounds so far: how many values it holds and how long its strings
/// are in total. The event itself is its first value.
#[derive(Clone, Copy)]
pub(crate) struct Bounds {
    pub(crate) values: usize,
    pub(crate) string_length: usize,
}

impl Bounds {
    /// Admits `value`, at `depth` from the event, with everything it holds.
    fn walk(&mut self, value: &Json, depth: usize) -> Result<(), String> {
        let mut stack = vec![(value, depth)];
        while let Some((value, depth)) = stack.pop() {
            let child_depth = depth + 1;
            match value {
                Json::String(s) => self.string(s)?,
                Json::Array(items) => {
                    admit(items.len(), child_depth, MAX_DEPTH, &mut self.values)?;
                    stack.extend(items.iter().map(|item| (item, child_depth)));
                }
                Json::Object(map) => {
                    admit(map.len(), child_depth, MAX_DEPTH, &mut self.values)?;
                    for (key, item) in map {
                        self.string(key)?;
                        stack.push((item, child_depth));
                    }
                }
                Json::Null | Json::Bool(_) | Json::Number(_) => {}
            }
        }
        Ok(())
    }

    /// Admits `value` as a member `name` of a record at `depth - 1`, as the walk admits the
    /// members of an object.
    pub(crate) fn member(&mut self, name: &str, value: &Json, depth: usize) -> Result<(), String> {
        admit(1, depth, MAX_DEPTH, &mut self.values)?;
        self.string(name)?;
        self.walk(value, depth)
    }

    pub(crate) fn string(&mut self, s: &str) -> Result<(), String> {
        add_string(s.chars().count(), &mut self.string_length)
    }
}

/// One event as Dogwood holds it: an occurrence of an action, of a kind, at a time, with the
/// request it wraps. An `EventBuilder` builds it.
#[magnus::wrap(class = "DogwoodPolicy::Event", free_immediately, size)]
pub struct REvent(pub Event);

impl REvent {
    fn kind(&self) -> String {
        self.0.kind().to_string()
    }

    fn action(&self) -> String {
        self.0.action().to_string()
    }

    fn namespace(&self) -> Vec<String> {
        self.0.namespace().to_vec()
    }

    fn timestamp(&self) -> UtcTime {
        UtcTime(self.0.timestamp())
    }

    fn principal(&self) -> Option<String> {
        self.0.principal()
    }

    fn resource(&self) -> Option<String> {
        self.0.resource()
    }
}

pub fn init(ruby: &Ruby, module: &RModule) -> Result<(), Error> {
    let event = module.define_class("Event", ruby.class_object())?;
    event.define_method("kind", method!(REvent::kind, 0))?;
    event.define_method("action", method!(REvent::action, 0))?;
    event.define_method("namespace", method!(REvent::namespace, 0))?;
    event.define_method("timestamp", method!(REvent::timestamp, 0))?;
    event.define_method("principal", method!(REvent::principal, 0))?;
    event.define_method("resource", method!(REvent::resource, 0))?;

    Ok(())
}
