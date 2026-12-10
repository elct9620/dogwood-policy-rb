# frozen_string_literal: true

RSpec.describe DogwoodPolicy::ServiceSchema do
  it "is Dogwood's default event schema, providers and macros when given none" do
    expect(described_class.new(event_schema: nil, providers: nil, macros: nil)).to be_a(described_class)
  end

  it "raises ServiceSchemaError with the diagnostic of an event schema that does not parse" do
    expect { described_class.new(event_schema: "nonsense {") }
      .to raise_error(DogwoodPolicy::ServiceSchemaError, /event schema/) do |error|
        expect(error.diagnostic).to have_attributes(severity: :error, message: error.message)
      end
  end

  it "raises ServiceSchemaError for provider declarations that are not JSON" do
    expect { described_class.new(providers: "{") }.to raise_error(DogwoodPolicy::ServiceSchemaError, /providers.json/)
  end

  it "raises ServiceSchemaError for a provider script file it cannot resolve from text" do
    providers = {
      availableProviders: {
        "Risk::Score": {
          argumentTypes: [{ paramType: "string" }], outputType: { paramType: "bool" },
          implementation: { kind: "rhai", scriptFile: "risk.rhai" }
        }
      }
    }

    expect { described_class.new(providers: JSON.generate(providers)) }
      .to raise_error(DogwoodPolicy::ServiceSchemaError, /Inline the file's contents/)
  end

  describe "#warnings" do
    def providers(param_type)
      JSON.generate(availableProviders: {
                      "Risk::Score": {
                        argumentTypes: [{ paramType: param_type }], outputType: { paramType: "bool" },
                        implementation: { kind: "rhai", script: "fn evaluate(user) { true }" }
                      }
                    })
    end

    it "reports a paramType Dogwood does not know and reads as String" do
      expect(described_class.new(providers: providers("decimel")).warnings)
        .to contain_exactly(a_string_including("argumentTypes[0]", "unknown paramType `decimel`"))
    end

    it "is empty for declarations that use only known types, or none" do
      expect([described_class.new(providers: providers("string")), described_class.new].map(&:warnings))
        .to eq([[], []])
    end
  end
end
