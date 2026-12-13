# frozen_string_literal: true

require "active_support"
require "active_support/core_ext/integer/time"
require "active_support/core_ext/numeric/time"
require "delegate"
# spec_helper loads dogwood_policy before ActiveSupport, so its support is required by hand
require "dogwood_policy/active_support"

RSpec.describe DogwoodPolicy::Authorizer do
  subject(:authorizer) { described_class.new(lower(policy, schema)) }

  let(:schema) do
    <<~SCHEMA
      namespace Drupe {
        type LoginInput = { user: String };
        type ReadInput = { user: String };
        entity Gateway;
        entity OAuthUser = { id: String };
        action "Login" appliesTo {
          principal: [OAuthUser],
          resource: [Gateway],
          context: { input: LoginInput }
        };
        action "Read" appliesTo {
          principal: [OAuthUser],
          resource: [Gateway],
          context: { input: ReadInput }
        };
      }
    SCHEMA
  end

  let(:policy) do
    <<~POLICY
      @id("read_after_login")
      permit (principal, action == Drupe::Action::"Read", resource)
      when temporal {
        formerly within 1h Drupe::Action::"Login"::response{ input.user: context.input.user }
      };
    POLICY
  end

  def event(action, timestamp, kind: "request", user: "alice")
    {
      action: "Drupe::Action::#{action}", kind: kind, timestamp: timestamp,
      principal: { type: "Drupe::OAuthUser", id: user },
      resource: { type: "Drupe::Gateway", id: "gw1" },
      logged: { input: { user: user } },
      context: { input: { user: user } }
    }
  end

  describe "#authorize" do
    it "decides each request by the history before it" do
      decisions = [
        authorizer.authorize(event("Login", 0)),
        authorizer.authorize(event("Login", 5, kind: "response")),
        authorizer.authorize(event("Read", 10)),
        authorizer.authorize(event("Read", 7200))
      ]

      expect(decisions.map { |decision| decision&.verdict }).to eq([:deny, nil, :allow, :deny])
    end

    it "tells which decision it is, when, and which rules determined it" do
      authorizer.authorize(event("Login", 0))
      authorizer.authorize(event("Login", 5, kind: "response"))
      decision = authorizer.authorize(event("Read", 10))

      expect(decision).to have_attributes(index: 1, timestamp: Time.at(10), determining_rules: [0], errors: [])
    end

    it "gives a decision as a Hash of its fields" do
      authorizer.authorize(event("Login", 0))
      authorizer.authorize(event("Login", 5, kind: "response"))

      expect(authorizer.authorize(event("Read", 10)).to_h)
        .to eq(index: 1, timestamp: Time.at(10), verdict: :allow, determining_rules: [0], errors: [])
    end

    it "shows the size of its policies and history" do
      authorizer.authorize(event("Login", 0))

      expect(authorizer.inspect).to eq("#<DogwoodPolicy::Authorizer actions=2 decisions=1>")
    end

    it "answers nil to a history-only event and keeps it in the history" do
      expect(authorizer.authorize(event("Login", 0, kind: "response"))).to be_nil
      expect(authorizer.authorize(event("Read", 10))).to be_allowed
    end

    it "decides inside a Fiber as it does on the thread" do
      authorizer.authorize(event("Login", 0, kind: "response"))

      expect(Fiber.new { authorizer.authorize(event("Read", 10)) }.resume).to be_allowed
    end

    it "keeps the history of one user from another" do
      authorizer.authorize(event("Login", 0, kind: "response", user: "bob"))

      expect(authorizer.authorize(event("Read", 10))).not_to be_allowed
    end

    it "restores a history by authorizing its stored events again in order" do
      stored = [event("Login", 0, kind: "response")]
      restored = described_class.new(lower(policy, schema))
      stored.each { |past| restored.authorize(past) }

      expect(restored.authorize(event("Read", 10))).to be_allowed
    end

    it "reads the request scope and context from cedar_policy objects" do
      authorizer.authorize(event("Login", 0, kind: "response"))
      read = event("Read", 10).merge(
        principal: CedarPolicy::EntityUid.new("Drupe::OAuthUser", "alice"),
        resource: CedarPolicy::EntityUid.new("Drupe::Gateway", "gw1"),
        context: CedarPolicy::Context.new({ input: { user: "alice" } })
      )

      expect(authorizer.authorize(read)).to be_allowed
    end

    it "raises EventError for an event earlier than the last and keeps deciding after it" do
      authorizer.authorize(event("Login", 5, kind: "response"))

      expect { authorizer.authorize(event("Read", 1)) }.to raise_error(DogwoodPolicy::EventError, /before/)
      expect(authorizer.authorize(event("Read", 10))).to be_allowed
    end

    it "raises EventError for an action the schema does not declare" do
      expect { authorizer.authorize(event("Write", 0)) }
        .to raise_error(DogwoodPolicy::EventError, /unknown action/)
    end

    it "raises EventError for a history event that does not conform to the event schema" do
      response = event("Login", 0, kind: "response").merge(logged: {})

      expect { authorizer.authorize(response) }.to raise_error(DogwoodPolicy::EventError, /not recorded/)
    end

    it "raises TypeError for an event without #to_hash" do
      expect { authorizer.authorize(1) }.to raise_error(TypeError, "no implicit conversion of Integer into EventInput")
    end

    it "raises EventError for a request scope that is not an entity reference" do
      expect { authorizer.authorize(event("Read", 0).merge(principal: 1)) }
        .to raise_error(DogwoodPolicy::EventError, /invalid event/)
    end

    it "raises EventError for an event without a timestamp" do
      expect { authorizer.authorize(event("Read", 0).except(:timestamp)) }
        .to raise_error(DogwoodPolicy::EventError, /timestamp/)
    end

    it "keeps the structured diagnostic of an EventError" do
      expect { authorizer.authorize(event("Read", 0).except(:timestamp)) }
        .to raise_error(DogwoodPolicy::EventError) { |error|
          expect(error.diagnostic).to have_attributes(severity: :error, message: error.message, labels: [])
        }
    end
  end

  describe "values" do
    let(:schema) do
      <<~SCHEMA
        entity User;
        action "Pay" appliesTo {
          principal: [User], resource: [User],
          context: { input: { payee: User, amount: decimal } }
        };
      SCHEMA
    end
    let(:policy) do
      <<~POLICY
        permit(principal, action, resource)
        when { context.input.payee == resource && context.input.amount.lessThan(decimal("10.0")) };
      POLICY
    end

    def pay(amount, context: nil)
      input = { payee: CedarPolicy::EntityUid.new("User", "bob"), amount: amount }
      authorizer.authorize(
        action: "Action::Pay", timestamp: 0,
        principal: { type: "User", id: "alice" }, resource: { type: "User", id: "bob" },
        logged: { input: input }, context: context || { input: input }
      )
    end

    it "reads a cedar_policy entity reference and a BigDecimal as Dogwood values" do
      expect(pay(BigDecimal("9.99"))).to be_allowed
    end

    it "compares a BigDecimal by its value" do
      expect(pay(BigDecimal("10.5"))).not_to be_allowed
    end

    it "reads a cedar_policy Context by its values, as cedar_policy's own binding does" do
      # cedar_policy writes a decimal by #as_json in Cedar's form, which Dogwood's event does not read
      cedar_form = Class.new(CedarPolicy::Context) do
        def as_json(*)
          { "input" => { "payee" => { "__entity" => { "type" => "User", "id" => "bob" } },
                         "amount" => { "__extn" => { "fn" => "decimal", "arg" => "9.99" } } } }
        end
      end
      context = cedar_form.new(input: { payee: CedarPolicy::EntityUid.new("User", "bob"), amount: BigDecimal("9.99") })

      expect(pay(BigDecimal("9.99"), context: context)).to be_allowed
    end

    it "raises for a value without a JSON form, as cedar_policy does" do
      expect { pay(Object.new) }.to raise_error(JSON::GeneratorError)
    end
  end

  describe "times" do
    # A stand-in for Rails' ActiveSupport::TimeWithZone, which wraps a Time, answers is_a?(Time)
    # and writes itself as a string by #as_json.
    let(:zoned_time) do
      Class.new(SimpleDelegator) do
        def is_a?(klass) = klass == Time || super
        def as_json(*) = __getobj__.iso8601
      end
    end

    let(:schema) do
      <<~SCHEMA
        entity User;
        action "Sign" appliesTo { principal: [User], resource: [User], context: { input: { at: datetime } } };
      SCHEMA
    end
    let(:policy) do
      <<~POLICY
        permit(principal, action, resource)
        when { context.input.at == datetime("2025-06-01T00:00:00.123Z") };
      POLICY
    end

    def sign(at, timestamp: 0)
      authorizer.authorize(
        action: "Action::Sign", timestamp: timestamp,
        principal: { type: "User", id: "alice" }, resource: { type: "User", id: "bob" },
        logged: { input: { at: at } }, context: { input: { at: at } }
      )
    end

    let(:at) { Time.utc(2025, 6, 1, 0, 0, Rational(123_456, 1_000_000)) }

    it "reads a Time as a Cedar datetime, to the millisecond" do
      expect(sign(at)).to be_allowed
    end

    it "reads a Time in another zone as the same instant" do
      expect(sign(at.getlocal("+08:00"))).to be_allowed
    end

    it "reads a DateTime as the instant it names" do
      expect(sign(DateTime.new(2025, 6, 1, 8, 0, Rational(123, 1000), "+08:00"))).to be_allowed
    end

    it "reads what answers is_a?(Time), as Rails' TimeWithZone, as a Time" do
      expect(sign(zoned_time.new(at))).to be_allowed
    end

    it "takes a Time as the timestamp, in the seconds Dogwood counts, the fraction dropped" do
      expect(sign(at, timestamp: Time.at(10.9)).timestamp).to eq(Time.at(10))
    end

    it "takes what answers is_a?(Time) as the timestamp" do
      expect(sign(at, timestamp: zoned_time.new(Time.at(10))).timestamp).to eq(Time.at(10))
    end

    it "takes a Time as the timestamp under a String key" do
      event = { "action" => "Action::Sign", "timestamp" => Time.at(10),
                "principal" => { "type" => "User", "id" => "alice" }, "resource" => { "type" => "User", "id" => "bob" },
                "logged" => { "input" => { "at" => at } }, "context" => { "input" => { "at" => at } } }

      expect(authorizer.authorize(event).timestamp).to eq(Time.at(10))
    end

    it "leaves the event it is given as it was" do
      event = { action: "Action::Sign", timestamp: Time.at(10), principal: { type: "User", id: "alice" },
                resource: { type: "User", id: "bob" }, logged: { input: { at: at } }, context: { input: { at: at } } }

      expect { authorizer.authorize(event) }.not_to(change { event[:timestamp] })
    end

    it "gives each timestamp as a Time in UTC" do
      sign(at, timestamp: 10)

      expect([sign(at, timestamp: 11).timestamp, authorizer.last_timestamp]).to all(be_utc)
    end

    context "with a date" do
      let(:policy) do
        'permit(principal, action, resource) when { context.input.at == datetime("2025-06-01") };'
      end

      it "reads a Date as its midnight in UTC" do
        expect(sign(Date.new(2025, 6, 1))).to be_allowed
      end

      it "reads a Date inside a cedar_policy Context" do
        date = Date.new(2025, 6, 1)
        decision = authorizer.authorize(
          action: "Action::Sign", timestamp: 0,
          principal: { type: "User", id: "alice" }, resource: { type: "User", id: "bob" },
          logged: { input: { at: date } }, context: CedarPolicy::Context.new(input: { at: date })
        )

        expect(decision).to be_allowed
      end
    end
  end

  describe "durations" do
    let(:schema) do
      <<~SCHEMA
        entity User;
        action "Wait" appliesTo { principal: [User], resource: [User], context: { input: { for: duration } } };
      SCHEMA
    end
    let(:policy) { "permit(principal, action, resource) when { context.input.for == #{literal} };" }

    def wait_for(length)
      authorizer.authorize(
        action: "Action::Wait", timestamp: 0,
        principal: { type: "User", id: "alice" }, resource: { type: "User", id: "bob" },
        logged: { input: { for: length } }, context: { input: { for: length } }
      )
    end

    context "with a duration in fractions of a day" do
      let(:literal) { 'duration("36h")' }

      it("reads a Rails duration as a Cedar duration") { expect(wait_for(1.5.days)).to be_allowed }
    end

    context "with a duration of weeks and hours" do
      let(:literal) { 'duration("7d2h")' }

      it("adds up the parts of a Rails duration") { expect(wait_for(1.week + 2.hours)).to be_allowed }
    end

    context "with a negative duration" do
      let(:literal) { 'duration("-1d")' }

      it("reads a negative Rails duration") { expect(wait_for(-1.day)).to be_allowed }
    end

    context "with a duration in months, whose length varies" do
      let(:literal) { 'duration("30d")' }

      it("raises instead of taking an average month") do
        expect { wait_for(1.month) }.to raise_error(ArgumentError, /months/)
      end
    end
  end

  describe "addresses" do
    let(:schema) do
      <<~SCHEMA
        entity User;
        action "Call" appliesTo { principal: [User], resource: [User], context: { input: { from: ipaddr } } };
      SCHEMA
    end
    let(:policy) do
      'permit(principal, action, resource) when { context.input.from.isInRange(ip("10.0.0.0/8")) };'
    end

    def call_from(from)
      authorizer.authorize(
        action: "Action::Call", timestamp: 0,
        principal: { type: "User", id: "alice" }, resource: { type: "User", id: "bob" },
        logged: { input: { from: from } }, context: { input: { from: from } }
      )
    end

    it "reads an IPAddr as a Cedar ip" do
      expect([call_from(IPAddr.new("10.1.2.3")), call_from(IPAddr.new("192.168.0.1"))].map(&:allowed?))
        .to eq([true, false])
    end

    it "reads an IPAddr with its prefix" do
      expect([call_from(IPAddr.new("10.1.0.0/16")), call_from(IPAddr.new("10.0.0.0/7"))].map(&:allowed?))
        .to eq([true, false])
    end

    it "reads an IPv6 IPAddr" do
      expect(call_from(IPAddr.new("::1")).verdict).to eq(:deny)
      expect(call_from(IPAddr.new("::1")).errors).to be_empty
    end
  end

  describe "an event built by an EventBuilder" do
    def built(action, timestamp, kind: "request", user: "alice")
      DogwoodPolicy::EventBuilder.new("Drupe::Action::#{action}", kind).timestamp(timestamp)
                                 .principal({ type: "Drupe::OAuthUser", id: user })
                                 .resource({ type: "Drupe::Gateway", id: "gw1" })
                                 .field(:input, :user, user).request_context("input", "user", user)
    end

    def outcome(event)
      authorizer.authorize(event)&.to_h
    rescue DogwoodPolicy::EventError => e
      e.message
    end

    it "is decided as the same event given as a Hash" do
      events = [["Login", 0, "request"], ["Login", 5, "response"], ["Read", 10, "request"], ["Read", 7200, "request"]]
      as_hash = events.map { |action, timestamp, kind| outcome(event(action, timestamp, kind:)) }
      authorizer.reset

      expect(events.map { |action, timestamp, kind| outcome(built(action, timestamp, kind:).build) }).to eq(as_hash)
    end

    it "is checked as an event given as a Hash is" do
      cases = [
        [built("Write", 0).build, event("Write", 0)],
        [built("Read", 0, kind: "audit").build, event("Read", 0, kind: "audit")],
        [DogwoodPolicy::EventBuilder.new("Read", "request").build, event("Read", 0).merge(action: "Read")]
      ]

      expect(cases.map { |from_builder, as_hash| [outcome(from_builder), outcome(as_hash)] })
        .to all(satisfy { |pair| pair.uniq.size == 1 && pair.first.is_a?(String) })
    end

    it "is refused when it goes back in time, as an event given as a Hash is" do
      authorizer.authorize(built("Read", 10).build)

      expect { authorizer.authorize(built("Read", 5).build) }
        .to raise_error(DogwoodPolicy::EventError, /before the previous event's/)
    end

    it "logs a field in no group, which a temporal condition correlates on" do
      policy = <<~POLICY
        permit (principal, action == Drupe::Action::"Read", resource)
        when temporal { formerly within 1h Drupe::Action::"Login"::response{ sessionId: "s1" } };
      POLICY
      verdicts = %w[s1 s2].map do |session|
        authorizer = described_class.new(lower(policy, schema))
        authorizer.authorize(built("Login", 1, kind: "response").logged_field(:sessionId, session).build)
        authorizer.authorize(built("Read", 2).build).verdict
      end

      expect(verdicts).to eq(%i[allow deny])
    end

    context "with an action whose id holds ::" do
      let(:schema) do
        <<~SCHEMA
          entity User;
          action "Read::All" appliesTo { principal: [User], resource: [User] };
        SCHEMA
      end
      let(:policy) { "permit(principal, action, resource);" }

      def read_all(action)
        DogwoodPolicy::EventBuilder.new(action, "request")
                                   .principal({ type: "User", id: "a" }).resource({ type: "User", id: "a" }).build
      end

      it "decides the event built from the action's entity reference" do
        expect(authorizer.authorize(read_all({ type: "Action", id: "Read::All" })).verdict).to eq(:allow)
      end

      it "raises EventError for the event built from its id as text, which splits the id" do
        expect { authorizer.authorize(read_all("Action::Read::All")) }
          .to raise_error(DogwoodPolicy::EventError, /entity reference/)
      end
    end
  end

  describe "event bounds" do
    def nested(depth) = depth.zero? ? "alice" : [nested(depth - 1)]

    let(:schema) do
      <<~SCHEMA
        entity User;
        action "Call" appliesTo { principal: [User], resource: [User], context: { input: { list: Set<String> } } };
      SCHEMA
    end
    let(:policy) { "permit(principal, action, resource);" }

    def call_with(value)
      authorizer.authorize(
        action: "Action::Call", timestamp: 0,
        principal: { type: "User", id: "a" }, resource: { type: "User", id: "a" },
        logged: { input: { list: value } }, context: { input: { list: value } }
      )
    end

    it "takes a value nested as deep as Dogwood allows" do
      expect { call_with(nested(127)) }.not_to raise_error
    end

    it "raises EventError for a value nested deeper than Dogwood allows" do
      expect { call_with(nested(128)) }.to raise_error(DogwoodPolicy::EventError, /nested deeper/)
    end

    it "raises EventError for an event with more values than Dogwood allows" do
      expect { call_with(Array.new(100_001, "a")) }.to raise_error(DogwoodPolicy::EventError, /values/)
    end

    it "raises EventError for strings longer in total than Dogwood allows" do
      expect { call_with(["a" * (16 * 1024 * 1024)]) }.to raise_error(DogwoodPolicy::EventError, /strings total/)
    end
  end

  describe "fail-closed decisions" do
    it "denies a request whose context does not conform and returns why" do
      decision = authorizer.authorize(event("Read", 0).merge(context: { input: {} }))

      expect(decision).to have_attributes(verdict: :deny, allowed?: false)
      expect(decision.errors).to include(/nonconforming request/)
    end
  end

  describe "entities" do
    let(:schema) do
      <<~SCHEMA
        entity Team;
        entity User in [Team] = { dept: String, lead?: User };
        action "Read" appliesTo { principal: [User], resource: [User], context: {} };
      SCHEMA
    end
    let(:policy) do
      <<~POLICY
        permit(principal in Team::"eng", action, resource)
        when { principal.dept == "eng" && (!(principal has lead) || principal.lead == principal) };
      POLICY
    end

    def read_with(entities)
      authorizer.authorize(
        action: "Action::Read", timestamp: 0,
        principal: { type: "User", id: "alice" }, resource: { type: "User", id: "alice" },
        entities: entities
      )
    end

    it "reads entities in the shape of Dogwood" do
      entity = { type: "User", id: "alice", attrs: { dept: "eng" }, parents: [{ type: "Team", id: "eng" }] }

      expect(read_with([entity])).to be_allowed
    end

    it "reads entities in the shape of Cedar and cedar_policy objects" do
      entities = CedarPolicy::Entities.new([
                                             CedarPolicy::Entity.new(
                                               CedarPolicy::EntityUid.new("User", "alice"),
                                               attrs: { dept: "eng",
                                                        lead: CedarPolicy::EntityUid.new("User", "alice") },
                                               parents: [CedarPolicy::EntityUid.new("Team", "eng")]
                                             )
                                           ])

      expect(read_with(entities)).to be_allowed
    end
  end

  describe "a Cedar request carried over from cedar_policy" do
    let(:schema) do
      <<~SCHEMA
        entity User;
        entity Image { owner: User };
        type ViewInput = { ip: String };
        action view appliesTo { principal: [User], resource: [Image], context: { input: ViewInput } };
      SCHEMA
    end
    let(:policy) do
      <<~POLICY
        permit(principal, action == Action::"view", resource)
        when { resource.owner == principal && context.input.ip == "127.0.0.1" };
      POLICY
    end
    let(:principal) { CedarPolicy::EntityUid.new("User", "1") }
    let(:resource) { CedarPolicy::EntityUid.new("Image", "1") }
    let(:entities) { CedarPolicy::Entities.new([{ uid: resource, attrs: { owner: principal } }]) }
    let(:context) { CedarPolicy::Context.new(input: { ip: "127.0.0.1" }) }

    def event(**fields)
      { action: "Action::view", timestamp: 0, principal: principal, resource: resource, entities: entities,
        context: context, logged: context }.merge(fields)
    end

    it "decides as cedar_policy does on the same policy and objects" do
      request = CedarPolicy::Request.new(principal, CedarPolicy::EntityUid.new("Action", "view"), resource, context)
      cedar = CedarPolicy::Authorizer.new.authorize(request, CedarPolicy::PolicySet.new(policy), entities)

      expect(cedar.decision).to eq(:allow)
      expect(authorizer.authorize(event)).to have_attributes(allowed?: true, determining_rules: [0])
    end

    it "takes the action as its cedar_policy EntityUid, as its fully qualified id" do
      decision = authorizer.authorize(event(action: CedarPolicy::EntityUid.new("Action", "view")))

      expect(decision).to have_attributes(allowed?: true, determining_rules: [0])
    end

    it "raises EventError for an action neither an id nor an entity reference" do
      expect { authorizer.authorize(event(action: 1)) }
        .to raise_error(DogwoodPolicy::EventError, /an action, its fully qualified id/)
    end

    it "raises EventError for the action as a Cedar literal" do
      expect { authorizer.authorize(event(action: 'Action::"view"')) }
        .to raise_error(DogwoodPolicy::EventError, /fully qualified/)
    end

    it "raises EventError for a context without groups" do
      expect { authorizer.authorize(event(context: CedarPolicy::Context.new(ip: "127.0.0.1"))) }
        .to raise_error(DogwoodPolicy::EventError, /expected a map/)
    end
  end

  describe ".new" do
    it "builds with the service schema the policies were lowered against" do
      macros = <<~MACROS
        def temporal logged_in(?w) {
          formerly within ?w Drupe::Action::"Login"::response{ input.user: context.input.user }
        };
      MACROS
      policies = lower(
        'permit (principal, action == Drupe::Action::"Read", resource) when temporal { logged_in(1h) };',
        schema, macros: macros
      )
      authorizer = described_class.new(policies)
      authorizer.authorize(event("Login", 0, kind: "response"))

      expect(authorizer.authorize(event("Read", 10))).to have_attributes(allowed?: true)
    end
  end

  describe "the history it keeps" do
    before do
      authorizer.authorize(event("Login", 0))
      authorizer.authorize(event("Login", 5, kind: "response"))
    end

    it "tells what it has decided" do
      expect(authorizer).to have_attributes(
        decision_count: 1, last_timestamp: Time.at(5),
        actions: ["Drupe::Action::Login", "Drupe::Action::Read"],
        event_kinds: %w[error request response]
      )
    end

    it "forgets the history on #reset" do
      authorizer.reset

      expect(authorizer).to have_attributes(decision_count: 0, last_timestamp: nil)
      expect(authorizer.authorize(event("Read", 10))).not_to be_allowed
    end
  end

  # In a Fiber started from another Thread, Cedar cannot measure the stack left, so only Dogwood's
  # caps on nesting keep a decision within the Fiber's stack: on glibc, the deepest of each takes
  # 192 to 256 KiB of the 512 KiB a Fiber has. Should the caps rise, the first example below fails.
  describe "at the deepest nesting Dogwood allows" do
    def nested_type(depth) = (1..depth).reduce("Long") { |type, _| "{ a: #{type} }" }
    def nested_record(depth) = (1..depth).reduce("1") { |record, _| "{ a: #{record} }" }
    def nested_value(depth) = (1..depth).reduce(1) { |value, _| { a: value } }

    let(:schema) do
      <<~SCHEMA
        entity User;
        action "Go" appliesTo { principal: [User], resource: [User], context: { input: { r: #{nested_type(61)} } } };
      SCHEMA
    end
    let(:policy) do
      <<~POLICY
        permit(principal, action, resource) when { #{nested_record(30)} == #{nested_record(30)} };
        forbid(principal, action, resource) unless { context.input.r == context.input.r };
      POLICY
    end

    it "rejects a policy record or a context type one level deeper" do
      deeper_policy = "permit(principal, action, resource) when { #{nested_record(31)} == 1 };"
      deeper_schema = schema.sub(nested_type(61), nested_type(62))

      expect { lower(deeper_policy, schema) }.to raise_error(DogwoodPolicy::PolicySetError, /nested deeper/)
      expect { lower(policy, deeper_schema) }.to raise_error(DogwoodPolicy::PolicySchemaError, /nested too deeply/)
    end

    it "decides in a Fiber of another Thread" do
      value = nested_value(61)
      event = { action: "Action::Go", timestamp: 0, principal: { type: "User", id: "a" },
                resource: { type: "User", id: "b" }, logged: { input: { r: value } }, context: { input: { r: value } } }

      expect(Thread.new { Fiber.new { authorizer.authorize(event) }.resume }.value).to be_allowed
    end
  end

  describe "across threads" do
    def session(authorizer)
      first = authorizer.authorize(event("Read", 0))
      authorizer.authorize(event("Login", 1, kind: "response"))
      [first, *(2..50).map { |timestamp| authorizer.authorize(event("Read", timestamp)) }].map(&:verdict)
    end

    it "decides each instance by its own history, as one thread does" do
      lowered = lower(policy, schema)
      expected = session(described_class.new(lowered))

      sessions = Array.new(8) { Thread.new { session(described_class.new(lowered)) } }.map(&:value)

      expect(sessions).to all(eq(expected))
    end

    it "keeps every event of an instance the threads share" do
      threads = Array.new(4) { Thread.new { 100.times { authorizer.authorize(event("Read", 0)) } } }
      threads.each(&:join)

      expect(authorizer.decision_count).to eq(400)
    end

    it "decides without waiting for a busy thread to yield" do
      ticks = 0
      busy = Thread.new { loop { ticks += 1 } }
      Thread.pass until ticks.positive?

      started = Process.clock_gettime(Process::CLOCK_MONOTONIC)
      20.times { |timestamp| authorizer.authorize(event("Read", timestamp)) }
      elapsed = Process.clock_gettime(Process::CLOCK_MONOTONIC) - started
      busy.kill

      expect(elapsed).to be < 1
    end

    it "builds without waiting for a busy thread to yield" do
      lowered = lower(policy, schema)
      ticks = 0
      busy = Thread.new { loop { ticks += 1 } }
      Thread.pass until ticks.positive?

      started = Process.clock_gettime(Process::CLOCK_MONOTONIC)
      20.times { described_class.new(lowered) }
      elapsed = Process.clock_gettime(Process::CLOCK_MONOTONIC) - started
      busy.kill

      expect(elapsed).to be < 1
    end
  end
end
