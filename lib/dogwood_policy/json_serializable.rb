# frozen_string_literal: true

module DogwoodPolicy
  # Writes the JSON text the extension passes to Dogwood. Strict as cedar_policy's coder: a value
  # without a JSON form raises instead of turning into a string, and a value object gives its form by
  # #as_json.
  module JSONSerializable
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
