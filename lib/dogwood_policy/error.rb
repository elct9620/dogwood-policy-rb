# frozen_string_literal: true

module DogwoodPolicy
  # The base of every error Dogwood raises. Like Ruby's own errors that carry data, such as KeyError,
  # it takes Dogwood's finding with the message, as `diagnostic:`.
  class Error
    attr_reader :diagnostic

    def initialize(message = nil, diagnostic: nil)
      super(message)
      @diagnostic = diagnostic
    end
  end
end
