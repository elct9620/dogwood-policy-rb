# frozen_string_literal: true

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
end
