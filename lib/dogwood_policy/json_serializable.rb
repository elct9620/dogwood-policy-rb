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

    refine Time do
      # Cedar's datetime, which reads milliseconds and an offset of Z or +hhmm, so the instant is
      # written in UTC and a finer fraction is dropped
      def as_json(*) = { __extn: { fn: "datetime", arg: getutc.strftime("%Y-%m-%dT%H:%M:%S.%LZ") } }
    end

    refine Date do
      # Cedar reads a date alone as its midnight in UTC, as its toDate() gives it
      def as_json(*) = { __extn: { fn: "datetime", arg: strftime("%Y-%m-%d") } }
    end

    refine DateTime do
      def as_json(*) = to_time.as_json
    end

    refine IPAddr do
      def as_json(*) = { __extn: { fn: "ip", arg: "#{self}/#{prefix}" } }
    end
    using self

    # The forms of types from a library this gem does not depend on, by their class, which an
    # optional file such as dogwood_policy/active_support registers
    CONVERTERS = {} # rubocop:disable Style/MutableConstant
    private_constant :CONVERTERS

    # A Time is what answers is_a?(Time), as Rails' TimeWithZone does too; #getutc gives the plain
    # Time the refinement reads.
    CODER = JSON::Coder.new(max_nesting: MAX_NESTING) do |value, *|
      next value.getutc.as_json if value.is_a?(Time)

      cedar = defined?(CedarPolicy::JSONSerializable) && value.is_a?(CedarPolicy::JSONSerializable)
      next cedar_policy_form(value) if cedar
      next CONVERTERS[value.class].call(value) if CONVERTERS.key?(value.class)

      case value
      when BigDecimal, Date, IPAddr then value.as_json
      else value
      end
    end
    private_constant :CODER

    # cedar_policy's containers give their values by #to_hash or #to_ary, as its own binding reads
    # them, so the values reach Dogwood in the forms above and nothing is copied; its value objects,
    # such as EntityUid, give their own form by #as_json.
    def self.cedar_policy_form(value)
      case value
      when CedarPolicy::Context, CedarPolicy::Entity then value.to_hash
      when CedarPolicy::Entities then value.to_ary
      else value.as_json
      end
    end
    private_class_method :cedar_policy_form
  end
end
