# frozen_string_literal: true

module DogwoodPolicy
  # A finding of Dogwood: what went wrong, how severe it is, and where in the source. An error
  # carries it in #diagnostic; a validation returns its findings as these.
  class Diagnostic
    attr_reader :severity, :code, :message, :labels, :help, :spanned, :related

    # A span of the source a diagnostic points at, in bytes.
    class Label
      attr_reader :start, :len, :message
    end
  end
end
