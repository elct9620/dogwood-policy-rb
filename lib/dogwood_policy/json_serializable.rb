# frozen_string_literal: true

module DogwoodPolicy
  # Writes the JSON text the extension passes to Dogwood. Strict as cedar_policy's coder: a value
  # without a JSON form raises instead of turning into a string, and a value object gives its form by
  # #as_json.
  module JSONSerializable
    # The deepest nesting the coder writes, as JSON counts it: by the brackets open, the event
    # object being the first. It stops a structure that refers to itself and must admit the
    # deepest event Dogwood reads, a value 128 deep (`MAX_VALUE_DEPTH`) under the event's own
    # 4 levels of framing (`EVENT_FRAMING_DEPTH`); Dogwood itself rejects anything deeper.
    MAX_NESTING = 128 + 4 + 1

    refine BigDecimal do
      # Dogwood's decimal, which Cedar compares by value
      def as_json(*) = { __decimal: to_s("F") }
    end
    using self

    CODER = JSON::Coder.new(max_nesting: MAX_NESTING) do |value, *|
      cedar = defined?(CedarPolicy::JSONSerializable) && value.is_a?(CedarPolicy::JSONSerializable)
      cedar || value.is_a?(BigDecimal) ? value.as_json : value
    end
    private_constant :CODER
  end
end
