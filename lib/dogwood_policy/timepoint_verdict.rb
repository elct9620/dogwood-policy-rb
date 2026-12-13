# frozen_string_literal: true

module DogwoodPolicy
  # The verdict of one decision point in a replayed trace: an AuthorizerDecision's fields but
  # #allowed?, plus the event's position in the trace.
  class TimepointVerdict
    attr_reader :index, :position, :timestamp, :verdict, :determining_rules, :errors

    def to_h = { index:, position:, timestamp:, verdict:, determining_rules:, errors: }
  end
end
