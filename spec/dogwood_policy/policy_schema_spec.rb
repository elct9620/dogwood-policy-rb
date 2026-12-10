# frozen_string_literal: true

RSpec.describe DogwoodPolicy::PolicySchema do
  it "leaves the checks of a Cedar schema to lowering, as Dogwood does" do
    expect(described_class.new("entity ;")).to be_a(described_class)
  end

  it "raises PolicySchemaError with the diagnostic of a schema nested too deeply to read" do
    deep = "type T = #{"{ a: " * 100}String#{" }" * 100};"

    expect { described_class.new(deep) }.to raise_error(DogwoodPolicy::PolicySchemaError) do |error|
      expect(error.message).to match(/nested too deeply/)
      expect(error.diagnostic).to have_attributes(severity: :error, message: error.message)
    end
  end
end
