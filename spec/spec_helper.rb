# frozen_string_literal: true

require "simplecov"
SimpleCov.start do
  skip "/spec/"
  skip "/vendor/"
end

require "dogwood_policy"
require "cedar_policy"

# Builds a lowered policy set as an application does, from the sources of its policies and schemas.
module LoweringHelpers
  def lower(policy, schema, **service)
    DogwoodPolicy::ParsedPolicySet.new(policy, DogwoodPolicy::ServiceSchema.new(**service))
                                  .lower(DogwoodPolicy::PolicySchema.new(schema))
  end
end

RSpec.configure do |config|
  config.include LoweringHelpers

  # Enable flags like --only-failures and --next-failure
  config.example_status_persistence_file_path = ".rspec_status"

  # Disable RSpec exposing methods globally on `Module` and `main`
  config.disable_monkey_patching!

  config.expect_with :rspec do |c|
    c.syntax = :expect
  end
end
