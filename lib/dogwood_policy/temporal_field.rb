# frozen_string_literal: true

module DogwoodPolicy
  # A temporal condition lowering hoisted out of the policies: Cedar reads its value from
  # `context.<id>`, which only Dogwood can compute from the history.
  class TemporalField
    attr_reader :id
  end
end
