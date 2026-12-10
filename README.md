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

### Authorizer

An `Authorizer` holds the policies, the schema, and one ordered history of events. Each event it authorizes joins the history that later decisions see.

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

authorizer = DogwoodPolicy::Authorizer.new(policy, schema)
```

`event_schema:`, `providers:` and `macros:` take the optional Dogwood sources as strings. A source that does not build raises `DogwoodPolicy::AuthorizerError`.

### Events

An event is a `Hash`, or anything with `#to_hash`, in the shape of Dogwood's event input. `timestamp` is in seconds and must not go backwards; `kind` defaults to `"request"`.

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

authorizer.authorize(event("Login", 0))                     # => AuthorizerDecision, Deny
authorizer.authorize(event("Login", 5, kind: "response"))   # => nil, history only
authorizer.authorize(event("Read", 10)).allowed?            # => true
authorizer.authorize(event("Read", 7200)).allowed?          # => false, the login is over an hour old
```

`entities:` takes `{ uid:, attrs:, parents: }` or `{ type:, id:, attrs:, parents: }`. A `BigDecimal` becomes a Cedar `decimal`, and a cedar_policy value its Cedar JSON.

An event Dogwood rejects raises `DogwoodPolicy::EventError` and stays out of the history. Both raised errors inherit `DogwoodPolicy::Error` and carry Dogwood's finding in `#diagnostic`, a `DogwoodPolicy::Diagnostic` with its `severity`, `message`, `code`, `help`, source `labels`, `spanned` and `related` findings. Like Ruby's `KeyError`, an error takes its finding when built: `DogwoodPolicy::EventError.new(message, diagnostic:)`.

### AuthorizerDecision

| Method | Returns |
|---|---|
| `#verdict` | `DogwoodPolicy::Verdict::ALLOW` or `DENY` |
| `#allowed?` | Whether the verdict allows |
| `#determining_rules` | Indices of the rules that determined the verdict |
| `#errors` | Messages of evaluation errors; any error denies the verdict |
| `#index`, `#timestamp` | The decision's place in the history |

### History

The history lives in memory. To keep it across processes, store the events you authorize and authorize them again, in order, on a new `Authorizer`. `#reset` forgets the history, and `#decision_count`, `#last_timestamp`, `#actions`, `#event_kinds` and `#decision_kinds` describe it.

> [!NOTE]
> Cedar measures the stack it has left and denies a decision when too little remains. Inside a Ruby `Fiber` and on the main thread of musl, the gem moves evaluation to a stack Cedar can measure. In a `Fiber` started from another `Thread`, Cedar may misjudge the stack and crash on a policy nested hundreds of levels deep.

### From cedar_policy

Dogwood supports Cedar policies, and its event generalizes a Cedar `Request`: the same scope and context, plus when it happened and what later events correlate on. The cedar_policy objects carry over as follows.

| cedar_policy | In Dogwood |
|---|---|
| `PolicySet`, `Schema` | Their Cedar source, as strings, to `Authorizer.new` |
| `Request` | The event: its principal, resource and context become `principal:`, `resource:` and `context:` |
| The action's `EntityUid` | `action:` as it is, or as its fully qualified id, such as `"Action::view"`, not the Cedar literal `Action::"view"` |
| `EntityUid`, `Entity`, `Entities` | As they are, in `principal:`, `resource:` and `entities:` |
| `Context` | `context:`, with its fields in groups, such as `input` |
| — | `timestamp:`, `kind:`, and `logged:`, the record later events correlate on |
| `Response#decision` | `AuthorizerDecision#verdict` |
| `Diagnostics#reason`, the policy IDs | `#determining_rules`, the indices of the rules in the policy source |
| `Diagnostics#errors`, `AuthorizationError`s | `#errors`, their messages |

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

authorizer = DogwoodPolicy::Authorizer.new(policy, schema)
authorizer.authorize(
  action: "Action::view", timestamp: Time.now.to_i,
  principal: principal, resource: resource, entities: entities,
  context: context, logged: context
).allowed? # => true
```

The logged record must log the fields the action's signature requires; an event that does not is denied, with the cause in `#errors`.

## Roadmap

* [x] Live authorization with temporal history
* [ ] Check and validate policies against the schemas
* [ ] Lower policies to Cedar
* [ ] Replay a trace
* [ ] Explain policies
* [ ] Check action schemas, event schemas and provider declarations
* [ ] Generate a Cedar action schema from an MCP `tools/list` manifest

## Development

After checking out the repo, run `bin/setup` to install dependencies. Then, run `rake spec` to run the tests. You can also run `bin/console` for an interactive prompt that will allow you to experiment.

To install this gem onto your local machine, run `bundle exec rake install`. Releases are made by release-please from the commit messages.

## Contributing

Bug reports and pull requests are welcome on GitHub at https://github.com/elct9620/dogwood-policy-rb.

## License

The gem is available as open source under the terms of the [Apache-2.0 License](https://opensource.org/license/apache-2-0).
