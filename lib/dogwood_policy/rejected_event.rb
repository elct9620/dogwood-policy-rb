# frozen_string_literal: true

module DogwoodPolicy
  # A history event of a replayed trace that does not conform to the event schema, so no
  # later decision sees it.
  class RejectedEvent
    attr_reader :position, :timestamp, :reason

    def to_h = { position:, timestamp:, reason: }
  end
end
