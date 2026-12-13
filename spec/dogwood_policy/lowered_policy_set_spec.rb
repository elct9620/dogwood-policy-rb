# frozen_string_literal: true

RSpec.describe DogwoodPolicy::LoweredPolicySet do
  subject(:policies) { lower(policy, schema) }

  let(:schema) do
    <<~SCHEMA
      namespace Drupe {
        entity Gateway;
        entity OAuthUser = { id: String } tags String;
        type ReadInput = { document: String };
        type ReadOutput = { content: String };
        action "Read" appliesTo {
          principal: [OAuthUser], resource: [Gateway],
          context: { input: ReadInput, output?: ReadOutput }
        };
      }
    SCHEMA
  end
  let(:policy) { 'permit(principal, action == Drupe::Action::"Read", resource);' }

  def request(timestamp, document)
    scope = 'scope(principal: Drupe::OAuthUser::"alice", resource: Drupe::Gateway::"gw1")'
    "@#{timestamp} #{scope} request_context(input: { document: #{document} }) " \
      'Drupe::Action::"Read"::request(callerPrincipal: Drupe::OAuthUser::"alice", ' \
      "callerResource: Drupe::Gateway::\"gw1\", input: { document: #{document} })"
  end

  describe "#replay" do
    it "decides each event of the trace" do
      report = policies.replay(request(1000, '"a"'))

      expect(report.verdicts).to contain_exactly(
        have_attributes(index: 0, position: 0, timestamp: Time.at(1000), verdict: :allow, determining_rules: [0],
                        errors: [])
      )
      expect(report.rejected).to be_empty
    end

    it "gives a verdict and a rejected event as a Hash of their fields" do
      bad = '@2 scope(principal: Drupe::OAuthUser::"alice", resource: Drupe::Gateway::"gw1") ' \
            'Drupe::Action::"Read"::response(callerPrincipal: Drupe::OAuthUser::"alice", ' \
            'callerResource: Drupe::Gateway::"gw1", input: { document: 7 })'
      report = policies.replay("#{request(1000, '"a"')}\n#{bad}")

      expect(report.verdicts.map(&:to_h)).to eq([{ index: 0, position: 0, timestamp: Time.at(1000), verdict: :allow,
                                                   determining_rules: [0], errors: [] }])
      expect(report.rejected.map(&:to_h)).to contain_exactly(
        { position: 1, timestamp: Time.at(2), reason: a_string_including("document") }
      )
    end

    it "gives each timestamp as a Time in UTC" do
      report = policies.replay(request(1000, '"a"'))

      expect(report.verdicts.map(&:timestamp)).to all(be_utc)
    end

    it "reports a history event the event schema rejects, which no decision sees" do
      bad = '@2 scope(principal: Drupe::OAuthUser::"alice", resource: Drupe::Gateway::"gw1") ' \
            'Drupe::Action::"Read"::response(callerPrincipal: Drupe::OAuthUser::"alice", ' \
            'callerResource: Drupe::Gateway::"gw1", input: { document: 7 })'
      report = policies.replay("#{request(1, '"a"')}\n#{bad}")

      expect(report.verdicts.map(&:verdict)).to eq([:allow])
      expect(report.rejected).to contain_exactly(have_attributes(position: 1, timestamp: Time.at(2),
                                                                 reason: /document/))
    end

    it "decides as it does on the main thread in another thread" do
      decide = -> { policies.replay(request(1, '"a"')).verdicts.map(&:verdict) }

      expect(Thread.new(&decide).value).to eq(decide.call)
    end

    it "raises TraceError with the diagnostic of a trace that does not parse" do
      expect { policies.replay("@1 not a trace") }.to raise_error(DogwoodPolicy::TraceError) do |error|
        expect(error.diagnostic).to have_attributes(severity: :error, message: error.message)
      end
    end
  end

  describe "as Cedar" do
    let(:schema) do
      <<~SCHEMA
        entity User;
        entity Image { owner: User };
        type ViewInput = { ip: String };
        action view appliesTo { principal: [User], resource: [Image], context: { input: ViewInput } };
        action edit appliesTo { principal: [User], resource: [Image], context: { input: ViewInput } };
      SCHEMA
    end

    context "with policies Cedar decides on its own" do
      let(:policy) do
        'permit(principal, action == Action::"view", resource) ' \
          'when { resource.owner == principal && context.input.ip == "127.0.0.1" };'
      end
      let(:principal) { CedarPolicy::EntityUid.new("User", "1") }
      let(:resource) { CedarPolicy::EntityUid.new("Image", "1") }
      let(:entities) { CedarPolicy::Entities.new([{ uid: resource, attrs: { owner: principal } }]) }

      def decide_in_cedar(ip)
        request = CedarPolicy::Request.new(principal, CedarPolicy::EntityUid.new("Action", "view"), resource,
                                           CedarPolicy::Context.new(input: { ip: ip }))
        CedarPolicy::Authorizer.new.authorize(request, CedarPolicy::PolicySet.new(policies.cedar_policies), entities)
                               .decision
      end

      def decide_in_dogwood(ip)
        context = { input: { ip: ip } }
        DogwoodPolicy::Authorizer.new(policies).authorize(
          action: "Action::view", timestamp: 0, principal: principal, resource: resource, entities: entities,
          context: context, logged: context
        ).verdict
      end

      it "writes them self-contained, with nothing hoisted" do
        expect(policies).to have_attributes(self_contained?: true, temporal_fields: [], provider_fields: [],
                                            decision_kinds: ["request"])
      end

      it "writes policies cedar_policy decides as Dogwood does" do
        expect(%w[127.0.0.1 10.0.0.1].map { |ip| decide_in_cedar(ip) })
          .to eq(%w[127.0.0.1 10.0.0.1].map { |ip| decide_in_dogwood(ip) }).and eq(%i[allow deny])
      end

      it "writes a schema cedar_policy validates the policies against" do
        result = CedarPolicy::Validator.new(CedarPolicy::Schema.new(policies.cedar_schema))
                                       .validate(CedarPolicy::PolicySet.new(policies.cedar_policies))

        expect(result).to be_passed
      end
    end

    context "with a temporal condition" do
      let(:policy) do
        'permit(principal, action == Action::"edit", resource) ' \
          'when temporal { formerly within 1h Action::"view"::request{} };'
      end

      it "hoists the condition into a context field only Dogwood can compute" do
        id = policies.temporal_fields.map(&:id).first

        expect(policies).to have_attributes(self_contained?: false, temporal_fields: [have_attributes(id: String)])
        expect(policies.cedar_policies).to include("context.#{id}")
        expect(policies.cedar_schema).to include(id)
        expect(JSON.parse(policies.cedar_schema_json).to_s).to include(id)
      end
    end

    context "with a provider call" do
      subject(:policies) { lower(policy, schema, providers: JSON.generate(providers)) }

      let(:providers) do
        { availableProviders: {
          "Net::Trusted": { argumentTypes: [{ paramType: "string" }], outputType: { paramType: "bool" },
                            implementation: { kind: "rhai", script: "fn evaluate(ip) { true }" } }
        } }
      end
      let(:policy) do
        'permit(principal, action == Action::"view", resource) when guardrails { Net::Trusted(context.input.ip) };'
      end

      it "hoists the call into a context field only Dogwood can compute" do
        id = policies.provider_fields.map(&:id).first

        expect(policies).to have_attributes(self_contained?: false, provider_fields: [have_attributes(id: String)])
        expect(policies.cedar_policies).to include("context.providers.#{id}")
      end
    end
  end
end
