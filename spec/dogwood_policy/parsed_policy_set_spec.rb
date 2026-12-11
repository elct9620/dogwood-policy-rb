# frozen_string_literal: true

require "timeout"

RSpec.describe DogwoodPolicy::ParsedPolicySet do
  subject(:policies) { described_class.new(policy, service) }

  let(:service) { DogwoodPolicy::ServiceSchema.new }
  let(:policy) do
    <<~POLICY
      permit (principal, action == Drupe::Action::"Read", resource)
      when temporal { formerly within 1h Drupe::Action::"Login"::response{ input.user: context.input.user } };

      permit (principal, action == Drupe::Action::"Read", resource)
      unless guardrails { Risk::Score(context.input.user).above(decimal("0.5")) == true };
    POLICY
  end

  it "summarizes what each policy uses without an action schema" do
    expect(policies.policy_count).to eq(2)
    expect(policies.policies).to contain_exactly(
      have_attributes(temporal_count: 1, uses_temporal?: true, provider_invocations: [], undeclared_providers: []),
      have_attributes(temporal_count: 0, uses_temporal?: false,
                      provider_invocations: ["Risk::Score"], undeclared_providers: ["Risk::Score"])
    )
  end

  it "raises PolicySetError with the diagnostic of a policy that does not parse" do
    expect { described_class.new("permit(", service) }.to raise_error(DogwoodPolicy::PolicySetError) do |error|
      expect(error.diagnostic).to have_attributes(severity: :error, code: nil, message: error.message,
                                                  help: nil, spanned: true, related: [])
      expect(error.diagnostic.labels).to contain_exactly(have_attributes(start: Integer, len: Integer,
                                                                         message: /unexpected end of input/))
    end
  end

  it "raises PolicySetError for a macro the service schema does not declare" do
    expect { described_class.new("permit (principal, action, resource) when temporal { logged_in(1h) };", service) }
      .to raise_error(DogwoodPolicy::PolicySetError, /unknown macro `logged_in`/)
  end

  describe "#lower" do
    let(:policy) { "permit (principal, action, resource);" }

    def schema(principal)
      DogwoodPolicy::PolicySchema.new(
        "entity User; action view appliesTo { principal: [#{principal}], resource: [User] };"
      )
    end

    it "lowers against an action schema" do
      expect(policies.lower(schema("User"))).to be_a(DogwoodPolicy::LoweredPolicySet)
    end

    it "raises PolicySetError for an action schema that does not resolve" do
      expect { policies.lower(schema("Nope")) }
        .to raise_error(DogwoodPolicy::PolicySetError, /failed to resolve type: Nope/)
    end
  end

  describe "#explain" do
    let(:policy) do
      <<~POLICY
        // 登入後一小時內可讀取
        permit (principal, action == Drupe::Action::"Read", resource)
        when temporal { formerly within 1h Drupe::Action::"Login"::response{ input.user: context.input.user } };
      POLICY
    end
    let(:schema) do
      DogwoodPolicy::PolicySchema.new(<<~SCHEMA)
        namespace Drupe {
          type LoginInput = { user: String };
          type ReadInput = { user: String };
          entity Gateway;
          entity OAuthUser = { id: String };
          action "Login" appliesTo { principal: [OAuthUser], resource: [Gateway], context: { input: LoginInput } };
          action "Read" appliesTo { principal: [OAuthUser], resource: [Gateway], context: { input: ReadInput } };
        }
      SCHEMA
    end

    it "writes each name in full without an action schema, given none or nil" do
      expect([policies.explain, policies.explain(nil)].map(&:to_s))
        .to all(include('perform Drupe::Action::"Read" on any resource'))
    end

    it "drops the single namespace an action schema declares" do
      expect(policies.explain(schema).to_s).to eq(<<~TEXT.chomp)
        Only past events from this request's principal count.

        Rule 1
        PERMIT any principal to perform Read on any resource
          when:
            a Login response with this request's user occurred within the last 1 hour
      TEXT
    end

    it "states the event schema's pins before a temporal clause, and only then" do
      without_temporal = described_class.new('permit (principal, action == Drupe::Action::"Read", resource);', service)

      expect(policies.explain.preamble.to_s).to eq("Only past events from this request's principal count.")
      expect(without_temporal.explain.preamble).to be_nil
    end

    it "keeps each rule as a phrase tree over the source it came from" do
      explanation = policies.explain(schema)
      rule = explanation.rules.first

      expect(rule).to have_attributes(layout: :Block, span: Range, to_s: explanation.to_s.split("\n\n").last)
      expect(policy.byteslice(rule.span)).to eq(policy.lines.drop(1).join.strip)
      expect(rule.children).to all(be_a(DogwoodPolicy::Phrase))
      expect(rule.template).to include("{0}")
    end

    it "names each layout as Dogwood serializes it" do
      walk = ->(phrase) { [phrase, *phrase.children.flat_map(&walk)] }
      layouts = policies.explain(schema).rules.flat_map(&walk).map(&:layout)

      expect(layouts).to include(:Block, :Inline)
      expect(layouts - %i[Inline Block Hanging]).to be_empty
    end
  end

  describe "across threads" do
    let(:large) { ([policy] * 250).join("\n") }

    it "lets other threads run while Dogwood parses" do
      source = large
      ticks = 0
      ticker = Thread.new { loop { ticks += 1 } }
      Thread.pass until ticks.positive?

      progress = Array.new(5) do
        before = ticks
        described_class.new(source, service)
        ticks - before
      end
      ticker.kill

      expect(progress).to all(be_positive)
    end

    it "raises a Timeout that expires while Dogwood parses once the call returns" do
      source = large

      expect { Timeout.timeout(0.001) { described_class.new(source, service) } }.to raise_error(Timeout::Error)
    end
  end
end
