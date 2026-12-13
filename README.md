Dogwood Policy
===

Ruby bindings for [Dogwood](https://github.com/dogwood-policy/dogwood), a governance language for AI agents and their tools. It supports Cedar policies and adds temporal conditions over an agent's recent events.

Because Dogwood reads Cedar's values, the value objects of [cedar_policy](https://github.com/elct9620/cedar-policy-rb), such as `CedarPolicy::EntityUid`, `CedarPolicy::Entity` and `CedarPolicy::Context`, can be passed in without depending on that gem.

## Installation

Install the gem and add to the application's Gemfile by executing:

    $ bundle add dogwood_policy

If bundler is not being used to manage dependencies, install the gem by executing:

    $ gem install dogwood_policy

## Usage

> [!WARNING]
> This gem is still under development and the API may change in the future.

### Policies

A Dogwood schema has two halves. A `ServiceSchema` holds what a service fixes once: the event schema, the provider declarations and the macro library, each Dogwood's default when omitted. A `PolicySchema` holds the Cedar action schema, which a policy set lowers against.

```ruby
schema = <<~SCHEMA
  namespace Drupe {
    type LoginInput = { user: String };
    type ReadInput = { user: String };
    entity Gateway;
    entity OAuthUser = { id: String };
    action "Login" appliesTo { principal: [OAuthUser], resource: [Gateway], context: { input: LoginInput } };
    action "Read" appliesTo { principal: [OAuthUser], resource: [Gateway], context: { input: ReadInput } };
  }
SCHEMA

policy = <<~POLICY
  permit (principal, action == Drupe::Action::"Read", resource)
  when temporal {
    formerly within 1h Drupe::Action::"Login"::response{ input.user: context.input.user }
  };
POLICY

service = DogwoodPolicy::ServiceSchema.new # event_schema:, providers:, macros: as strings
parsed = DogwoodPolicy::ParsedPolicySet.new(policy, service)
policies = parsed.lower(DogwoodPolicy::PolicySchema.new(schema))
```

The provider declarations are JSON, so `providers:` also takes the data the text holds, such as a `Hash`, or an object that gives it by `#as_json`.

`ServiceSchema#warnings` lists what the provider declarations accept but likely do not mean, such as a `paramType` Dogwood does not know and reads as `String`.

A `PolicySchema` is checked only when a policy set lowers against it, since whether it fits depends on the policies: lowering adds the fields they need. `PolicySchema#check` checks it on its own, so a broken schema is told from a broken policy before lowering. It raises `PolicySchemaError` with the finding in the schema's source when Cedar cannot read it, and returns what Cedar accepts but likely is not meant, such as a type named as one of Cedar's own:

```ruby
DogwoodPolicy::PolicySchema.new("entity decimal;").check
# => ["The name `decimal` shadows a builtin Cedar name. You'll have to refer to the builtin as `__cedar::decimal`."]
```

`ParsedPolicySet` parses and expands the macros, which needs no action schema; `#policy_count` and `#policies` summarize each policy's temporal clauses and the providers it calls. `#lower` returns a `LoweredPolicySet`, which validates and authorizes.

### Validator

Validate the policies before authorizing with them: lowering does not type-check them, so a type error, such as comparing a `Long` with a `String`, shows only here and not as an error of a decision.

```ruby
result = DogwoodPolicy::Validator.new.validate(policies)
result.passed?                  # => true
result.passed_without_warnings? # => true
result.errors                   # => [], each a DogwoodPolicy::Diagnostic
```

The validator takes no schema: the schema it checks against travels with the lowered policies. A warning does not fail the validation.

### Authorizer

An `Authorizer` holds the lowered policies and one ordered history of events. Each event it authorizes joins the history that later decisions see.

```ruby
authorizer = DogwoodPolicy::Authorizer.new(policies)
```

### Events

An event is a `Hash`, or anything with `#to_hash`, in the shape of Dogwood's event input, or an `Event` an [`EventBuilder`](#eventbuilder) builds. `timestamp` is in seconds, or a `Time`, its fraction dropped, and must not go backwards; `kind` defaults to `"request"`.

```ruby
def event(action, timestamp, kind: "request")
  {
    action: "Drupe::Action::#{action}", kind: kind, timestamp: timestamp,
    principal: CedarPolicy::EntityUid.new("Drupe::OAuthUser", "alice"), # or { type:, id: }
    resource: { type: "Drupe::Gateway", id: "gw1" },
    logged: { input: { user: "alice" } },
    context: { input: { user: "alice" } }
  }
end

authorizer.authorize(event("Login", 0)).verdict             # => :deny
authorizer.authorize(event("Login", 5, kind: "response"))   # => nil, history only
authorizer.authorize(event("Read", 10)).allowed?            # => true
authorizer.authorize(event("Read", 7200)).allowed?          # => false, the login is over an hour old
```

`entities:` takes `{ uid:, attrs:, parents: }` or `{ type:, id:, attrs:, parents: }`. A `BigDecimal` becomes a Cedar `decimal`, a `Time` or `DateTime` a Cedar `datetime` in UTC to the millisecond, a `Date` a `datetime` at its midnight in UTC, and an `IPAddr` a Cedar `ip` with its prefix. An `ActiveSupport::Duration`, such as `1.hour`, becomes a Cedar `duration` to the millisecond, and one in months or years raises `ArgumentError`, since their length varies; this support loads with dogwood_policy when ActiveSupport is loaded first, as in Rails, and otherwise by `require "dogwood_policy/active_support"`. A cedar_policy `Context`, `Entity` or `Entities` is read by its values, as cedar_policy's own binding reads it, so those values take the forms above; any other cedar_policy object, such as `EntityUid`, by its Cedar JSON. A `Time` is what answers `is_a?(Time)`, as Rails' `ActiveSupport::TimeWithZone` does.

An event Dogwood rejects raises `DogwoodPolicy::EventError` and stays out of the history. A schema or policy set that does not build raises `DogwoodPolicy::ServiceSchemaError`, `PolicySchemaError` or `PolicySetError`, and an authorizer that does not, `AuthorizerError`. Every raised error inherits `DogwoodPolicy::Error` and carries Dogwood's finding in `#diagnostic`, a `DogwoodPolicy::Diagnostic` with its `severity`, `message`, `code`, `help`, source `labels`, `spanned` and `related` findings. Like Ruby's `KeyError`, an error takes its finding when built: `DogwoodPolicy::EventError.new(message, diagnostic:)`.

### EventBuilder

An event can also be built as Dogwood builds one: `EventBuilder.new` starts it for an action and kind, and the builder sets the rest. A field goes either to the logged record, which later events' temporal conditions correlate on, or to the request context, which the policies read as `context.<group>.<name>`; a field both need is given to both, as with `logged:` and `context:`. A field in no group, such as `sessionId`, takes `#logged_field` or `#request_context_field`, which a `Hash` event cannot give.

```ruby
event = DogwoodPolicy::EventBuilder.new("Drupe::Action::Read", "request")
                                   .timestamp(Time.now)
                                   .principal(CedarPolicy::EntityUid.new("Drupe::OAuthUser", "alice"))
                                   .resource({ type: "Drupe::Gateway", id: "gw1" })
                                   .field(:input, :user, "alice")
                                   .request_context(:input, :user, "alice")
                                   .logged_field(:sessionId, "s1")
                                   .build

authorizer.authorize(event) # checked and decided as the same event given as a Hash
```

| Builder method | Sets |
|---|---|
| `#timestamp` | Seconds, or a `Time`; 0 until set |
| `#principal`, `#resource` | The request scope, by an entity reference as `principal:` takes it |
| `#field`, `#logged_field` | A field of the logged record, in a group or in none |
| `#request_context`, `#request_context_field` | A field of the request context, in a group or in none |
| `#entity`, `#entity_parents` | An entity's attributes and its direct parents, by its reference |
| `#build` | The `Event` built so far |

Each method changes the builder and returns it, and `#build` leaves it as it is, so it builds again with the changes made since; an event once built does not change. The builder holds to the bounds of one event across its calls, counting a field set again as often as it is set, and a call it refuses with `EventError` changes nothing. An action given as text is split at its last `::`, so an action whose id holds `::` itself is given by its entity reference, such as `{ type: "Action", id: "Read::All" }`.

An `Event` tells its `#kind`, `#action`, its `#namespace`, `#timestamp`, a `Time` in UTC, and its `#principal` and `#resource` as Cedar entity references, such as `Drupe::OAuthUser::"alice"`, or nil.

### AuthorizerDecision

| Method | Returns |
|---|---|
| `#verdict` | `:allow` or `:deny` |
| `#allowed?` | Whether the verdict allows |
| `#determining_rules` | Indices of the rules that determined the verdict |
| `#errors` | Messages of evaluation errors; any error denies the verdict |
| `#index`, `#timestamp` | The decision's place in the history; the timestamp is a `Time` in UTC |
| `#to_h` | The fields above but `#allowed?`, by name |

### History

The history lives in memory and keeps every event, so it grows for as long as the `Authorizer` lives. To keep it across processes, or to bound it, store the events you authorize and authorize them again, in order, on a new `Authorizer`; only those your temporal conditions can still look back to are needed. `#reset` forgets the history, and `#decision_count`, `#last_timestamp`, a `Time` in UTC, `#actions`, `#event_kinds` and `#decision_kinds` describe it.

### Replay

`LoweredPolicySet#replay` drives a trace in Dogwood's `.log` text, one event per line, through a fresh authorizer and decides each event as an `Authorizer` would.

```ruby
trace = <<~LOG
  @5 scope(principal: Drupe::OAuthUser::"alice", resource: Drupe::Gateway::"gw1") request_context(input: { user: "alice" }) Drupe::Action::"Login"::response(callerPrincipal: Drupe::OAuthUser::"alice", callerResource: Drupe::Gateway::"gw1", input: { user: "alice" })
  @10 scope(principal: Drupe::OAuthUser::"alice", resource: Drupe::Gateway::"gw1") request_context(input: { user: "alice" }) Drupe::Action::"Read"::request(callerPrincipal: Drupe::OAuthUser::"alice", callerResource: Drupe::Gateway::"gw1", input: { user: "alice" })
LOG

report = policies.replay(trace)
report.verdicts.map(&:verdict) # => [:allow], the response is history only
report.rejected                # => [], history events the event schema rejects
```

Each of `#verdicts` is a `DogwoodPolicy::TimepointVerdict` with the methods of an `AuthorizerDecision` but `#allowed?`, plus `#position`, the event's place in the trace. Each of `#rejected` is a `DogwoodPolicy::RejectedEvent` with its `#position`, `#timestamp` and `#reason`. A timestamp is a `Time` in UTC, read from the trace's `@` seconds. `#to_h` gives either one's fields by name. A trace that does not parse raises `DogwoodPolicy::TraceError`.

### Cedar

A `LoweredPolicySet` writes itself as Cedar, for cedar_policy or any Cedar policy store: `#cedar_policies` as policy text, and `#cedar_schema` and `#cedar_schema_json` as the action schema with the fields lowering hoisted.

```ruby
policies.cedar_policies
# => permit(principal, action == Drupe::Action::"Read", resource) when { context.policy_0__temporal_0 };
policies.self_contained?               # => false
policies.temporal_fields.map(&:id)     # => ["policy_0__temporal_0"]
policies.decision_kinds                # => ["request"]
```

A policy with a `temporal` or `guardrails` clause is not self-contained: Cedar reads the clause's value from `context.<id>`, a `TemporalField`, or `context.providers.<id>`, a `ProviderField`, which only Dogwood computes from the history or the provider. Cedar decides such a policy on its own only when each decision is given those values.

### Explain

`ParsedPolicySet#explain` writes the policies in semi-English, as `dogwood explain` does, and returns a `DogwoodPolicy::Informalization`. Given a `PolicySchema`, it drops the single namespace the schema declares from names; it validates nothing, so a policy that would not validate is still explained.

```ruby
explanation = parsed.explain(DogwoodPolicy::PolicySchema.new(schema))
puts explanation
# Only past events from this request's principal count.
#
# Rule 1
# PERMIT any principal to perform Read on any resource
#   when:
#     a Login response with this request's user occurred within the last 1 hour
```

The text is also a tree to walk: `#preamble`, the event schema's pins when a temporal clause needs them, and `#rules`, one per policy, are `DogwoodPolicy::Phrase`s. A phrase has a `#template` whose `{0}`, `{1}`, … slots hold its `#children`, a `#layout` hint named as Dogwood names it, such as `:Block`, and a `#span`, the byte range of the source it came from, so `policy.byteslice(phrase.span)` reads it back; `String#[]` counts characters, not bytes. The span is nil for text Dogwood adds that no source wrote, such as the preamble.

### Threads

Parsing, lowering, validating, explaining, replaying and checking an action schema take milliseconds as the policy set, the trace or the schema grows, so they release the GVL and other threads keep running meanwhile. Building an `Authorizer` from a lowered set, a decision and the Cedar exports keep it: they take a fraction of a millisecond, and a thread that gives up the GVL can wait a whole time slice of a busy thread, 100ms, to get it back. An `Authorizer` can be shared across threads: their calls take turns, and their events join one history in that order, so one `Authorizer` per session is usually what you want. `Thread#kill` and `Timeout` wait for the call to finish, so an event they interrupt is still in the history.

> [!NOTE]
> Cedar measures the stack it has left and denies a decision when too little remains. Inside a Ruby `Fiber` and on the main thread of musl, the gem moves evaluation to a stack Cedar can measure. In a `Fiber` started from another `Thread`, Cedar can misjudge the stack, but Dogwood caps how deep a policy, a schema type and an event value may nest, so a decision stays within what that stack holds: on Linux, the deepest takes 192 to 256 KiB of the 512 KiB a `Fiber` has. Setting `RUBY_FIBER_MACHINE_STACK_SIZE` below 256 KiB can crash the process there.

### From cedar_policy

Dogwood supports Cedar policies, and its event generalizes a Cedar `Request`: the same scope and context, plus when it happened and what later events correlate on. The cedar_policy objects carry over as follows.

| cedar_policy | In Dogwood |
|---|---|
| `PolicySet`, `Schema` | Their Cedar source, to `ParsedPolicySet.new` and `PolicySchema.new` |
| `Validator#validate`, `ValidationResult` | `Validator#validate` of the lowered policies, a `ValidationResult` of `Diagnostic`s |
| `Request` | The event: its principal, resource and context become `principal:`, `resource:` and `context:` |
| The action's `EntityUid` | `action:` as it is, or as its fully qualified id, such as `"Action::view"`, not the Cedar literal `Action::"view"` |
| `EntityUid`, `Entity`, `Entities` | As they are, in `principal:`, `resource:` and `entities:` |
| `Context` | `context:`, with its fields in groups, such as `input` |
| — | `timestamp:`, `kind:`, and `logged:`, the record later events correlate on |
| `Response#decision` | `AuthorizerDecision#verdict` |
| `Diagnostics#reason`, the policy IDs | `#determining_rules`, the indices of the rules in the policy source |
| `Diagnostics#errors`, `AuthorizationError`s | `#errors`, their messages |

The other way, `LoweredPolicySet#cedar_policies` and `#cedar_schema` give the Cedar a self-contained policy set lowers to, for `CedarPolicy::PolicySet.new` and `CedarPolicy::Schema.new`.

Dogwood reads the context as `context.<group>.<name>`, so a schema that declares the context flat, such as `context: { ip: String }`, moves its fields into a group, and the policy reads them through it:

```ruby
schema = <<~SCHEMA
  entity User;
  entity Image { owner: User };
  type ViewInput = { ip: String };
  action view appliesTo { principal: [User], resource: [Image], context: { input: ViewInput } };
SCHEMA

policy = <<~POLICY
  permit(principal, action == Action::"view", resource)
  when { resource.owner == principal && context.input.ip == "127.0.0.1" };
POLICY

principal = CedarPolicy::EntityUid.new("User", "1")
resource = CedarPolicy::EntityUid.new("Image", "1")
entities = CedarPolicy::Entities.new([{ uid: resource, attrs: { owner: principal } }])
context = CedarPolicy::Context.new(input: { ip: "127.0.0.1" })

policies = DogwoodPolicy::ParsedPolicySet.new(policy, DogwoodPolicy::ServiceSchema.new)
                                       .lower(DogwoodPolicy::PolicySchema.new(schema))
authorizer = DogwoodPolicy::Authorizer.new(policies)
authorizer.authorize(
  action: "Action::view", timestamp: Time.now.to_i,
  principal: principal, resource: resource, entities: entities,
  context: context, logged: context
).allowed? # => true
```

The logged record must log the fields the action's signature requires; an event that does not is denied, with the cause in `#errors`.

## Roadmap

* [x] Live authorization with temporal history
* [x] Check and validate policies against the schemas
* [x] Lower policies to Cedar
* [x] Replay a trace
* [x] Explain policies
* [x] Check an action schema on its own, before lowering
* [ ] Generate a Cedar action schema from an MCP `tools/list` manifest

## Development

After checking out the repo, run `bin/setup` to install dependencies. Then, run `rake spec` to run the tests. You can also run `bin/console` for an interactive prompt that will allow you to experiment.

To install this gem onto your local machine, run `bundle exec rake install`. Releases are made by release-please from the commit messages.

## Contributing

Bug reports and pull requests are welcome on GitHub at https://github.com/elct9620/dogwood-policy-rb.

## License

The gem is available as open source under the terms of the [Apache-2.0 License](https://opensource.org/license/apache-2-0).
