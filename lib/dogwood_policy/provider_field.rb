# frozen_string_literal: true

module DogwoodPolicy
  # A provider call lowering hoisted out of the policies: Cedar reads its value from
  # `context.providers.<id>`, which only Dogwood can compute by calling the provider.
  class ProviderField
    attr_reader :id
  end
end
