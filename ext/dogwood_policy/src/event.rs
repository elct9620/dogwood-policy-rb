use std::collections::BTreeMap;

use dogwood_ops::{
    bounds::{add_string, admit, check_json_text, EVENT_FRAMING_DEPTH, MAX_VALUE_DEPTH},
    EntityInput, EntityRef, EventInput, OpError,
};
use magnus::{value::ReprValue, Error, IntoValue, RHash, Ruby, TryConvert, Value};
use serde::Deserialize;
use serde_json::Value as Json;

use crate::json;

/// The deepest nesting a value may reach within an event, counted from the event itself,
/// as the official bindings count it.
pub const MAX_DEPTH: usize = MAX_VALUE_DEPTH + EVENT_FRAMING_DEPTH;

/// A Ruby event written as the JSON Dogwood reads; `parse` turns it into Dogwood's `EventInput`.
pub struct EventWrapper(String);

impl TryConvert for EventWrapper {
    fn try_convert(value: Value) -> Result<Self, Error> {
        let ruby = Ruby::get_with(value);
        let event = in_seconds(&ruby, to_hash(&ruby, value, "EventInput")?)?;
        json::dump(&ruby, event.as_value()).map(Self)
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

impl EventWrapper {
    /// Reads the event within the bounds the official bindings apply, so an event they accept is
    /// accepted here, and one they reject is rejected before Dogwood sees it.
    pub fn parse(self) -> Result<EventInput, OpError> {
        let event = from_str(&self.0)?;
        check_event(&event).map_err(OpError::message)?;
        EventJson::deserialize(event)
            .map(EventInput::from)
            .map_err(|e| OpError::message(format!("invalid event: {e}")))
    }
}

/// Parses JSON text as serde_json does, with the nesting capped first, since the parser then
/// recurses without a limit.
fn from_str(text: &str) -> Result<Json, OpError> {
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
enum EntityUidJson {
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
    let mut stack = vec![(event, 0usize)];
    let mut values = 1usize;
    let mut string_length = 0usize;

    while let Some((value, depth)) = stack.pop() {
        let child_depth = depth + 1;
        match value {
            Json::String(s) => add_string(s.chars().count(), &mut string_length)?,
            Json::Array(items) => {
                admit(items.len(), child_depth, MAX_DEPTH, &mut values)?;
                stack.extend(items.iter().map(|item| (item, child_depth)));
            }
            Json::Object(map) => {
                admit(map.len(), child_depth, MAX_DEPTH, &mut values)?;
                for (key, item) in map {
                    add_string(key.chars().count(), &mut string_length)?;
                    stack.push((item, child_depth));
                }
            }
            Json::Null | Json::Bool(_) | Json::Number(_) => {}
        }
    }
    Ok(())
}
