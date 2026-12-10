# frozen_string_literal: true

module DogwoodPolicy
  # The base of every error Dogwood raises, so one `rescue DogwoodPolicy::Error` catches them all.
  # Each subclass names the object that cannot be built. Like Ruby's own errors that carry data,
  # such as KeyError, it takes Dogwood's finding with the message, as `diagnostic:`.
  class Error < StandardError
    attr_reader :diagnostic

    def initialize(message = nil, diagnostic: nil)
      super(message)
      @diagnostic = diagnostic
    end
  end

  # A ServiceSchema that cannot be built from its event schema, provider declarations and macros.
  class ServiceSchemaError < Error; end

  # A PolicySchema that cannot be built from its Cedar action schema.
  class PolicySchemaError < Error; end

  # A policy set that cannot be parsed from its source, or lowered against its schemas.
  class PolicySetError < Error; end

  # An Authorizer that cannot be built from its policies, or that an earlier failure left unusable.
  class AuthorizerError < Error; end

  # An event that is neither decided nor recorded in the history.
  class EventError < Error; end

  # A trace that cannot be replayed, such as one whose text does not parse.
  class TraceError < Error; end
end
