# frozen_string_literal: true

module DogwoodCorpus
  # One assertion an upstream harness makes of a case, keyed by the case and what it asserts.
  module Check
    def key = [kase.path, description]
    def id = key.join(" ")

    def pass?
      actual == expected
    rescue StandardError
      false
    end
  end

  # The policy set lowers against its schema and validates.
  ValidationCheck = Data.define(:kase) do
    include Check

    def description = "validates"
    def expected = true
    def actual = kase.validation.passed?
  end

  # The policy set is rejected, while it is built or when it validates.
  RejectionCheck = Data.define(:kase) do
    include Check

    def description = "is rejected"
    def expected = true
    def actual = !kase.rejection.nil?
  end

  # The policy set is rejected with the message the case pins.
  PinnedErrorCheck = Data.define(:kase) do
    include Check

    def description = "reports the pinned error"
    def expected = kase.expected_error.strip
    def actual = kase.rejection.to_s.strip
  end

  # Replaying the trace decides each event as the case expects.
  ReplayCheck = Data.define(:kase, :trace) do
    include Check

    def description = "replays #{trace}"
    def expected = kase.expected_verdicts(trace)
    def actual = kase.replay(trace)
  end

  # The policy set explains as its explain.out reads, compared as upstream compares them.
  ExplainCheck = Data.define(:kase) do
    include Check

    def description = "explains"
    def expected = kase.expected_explanation.rstrip
    def actual = kase.explanation.rstrip
  end
end
