# frozen_string_literal: true

RSpec.describe DogwoodPolicy::PolicySchema do
  it "leaves the checks of a Cedar schema to lowering, as Dogwood does" do
    schema = described_class.new("entity ;")

    expect { DogwoodPolicy::ParsedPolicySet.new("permit (principal, action, resource);", DogwoodPolicy::ServiceSchema.new).lower(schema) }
      .to raise_error(DogwoodPolicy::PolicySetError)
  end

  describe "#check" do
    it "returns what Cedar accepts but likely is not meant, such as a type that shadows a builtin" do
      expect(described_class.new("entity decimal;").check)
        .to contain_exactly(a_string_including("`decimal` shadows a builtin Cedar name"))
    end

    it "returns no warnings for a schema Cedar reads cleanly" do
      expect(described_class.new("entity User;").check).to eq([])
    end

    it "raises PolicySchemaError with the finding in the schema's source, before any lowering" do
      source = "entity User;\nentity Doc = { owner: Usr };"

      expect { described_class.new(source).check }.to raise_error(DogwoodPolicy::PolicySchemaError) do |error|
        expect(error.message).to match(/failed to resolve type: Usr/)
        expect(error.diagnostic.labels).to contain_exactly(have_attributes(start: source.index("Usr"), len: 3))
      end
    end

    it "passes a schema whose fit depends on the policies it lowers with" do
      schema = described_class.new(<<~SCHEMA)
        entity User;
        action "Read" appliesTo { principal: [User], resource: [User], context: { policy_0__temporal_0: Bool } };
      SCHEMA

      expect(schema.check).to eq([])
    end
  end

  it "raises PolicySchemaError with the diagnostic of a schema nested too deeply to read" do
    deep = "type T = #{"{ a: " * 100}String#{" }" * 100};"

    expect { described_class.new(deep) }.to raise_error(DogwoodPolicy::PolicySchemaError) do |error|
      expect(error.message).to match(/nested too deeply/)
      expect(error.diagnostic).to have_attributes(severity: :error, message: error.message)
    end
  end

  it "lets other threads run while Cedar checks the schema" do
    source = (1..2000).map { |n| "entity User#{n} = { name: String, tags: Set<String> };" }.join("\n")
    schema = described_class.new(source)
    ticks = 0
    ticker = Thread.new { loop { ticks += 1 } }
    Thread.pass until ticks.positive?

    progress = Array.new(5) do
      before = ticks
      schema.check
      ticks - before
    end
    ticker.kill

    expect(progress).to all(be_positive)
  end
end
