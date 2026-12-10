# frozen_string_literal: true

RSpec.describe DogwoodPolicy::Error do
  it "is the one StandardError every raised error of Dogwood inherits" do
    errors = [DogwoodPolicy::ServiceSchemaError, DogwoodPolicy::PolicySchemaError, DogwoodPolicy::PolicySetError,
              DogwoodPolicy::AuthorizerError, DogwoodPolicy::EventError, DogwoodPolicy::TraceError]

    expect(errors).to all(be < described_class)
    expect(described_class).to be < StandardError
  end

  it "takes Dogwood's finding with the message, as Ruby's errors that carry data do" do
    error = DogwoodPolicy::EventError.new("rejected", diagnostic: :finding)

    expect(error).to have_attributes(message: "rejected", diagnostic: :finding)
  end
end
