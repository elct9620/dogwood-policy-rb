# frozen_string_literal: true

module DogwoodCorpus
  # One case of the language tests: its policies joined in file order, its own action schema or
  # the group's shared one, its own event schema or the group's, its provider declarations and
  # its macro library. It is lowered once, for all the checks made of it.
  class Case
    def initialize(directory, shared_schema: nil, event_schema: nil)
      @directory = directory
      @shared_schema = shared_schema
      @event_schema = event_schema
    end

    def path = @directory.path
    def skip_validation? = @directory.file?("skip_validation.txt")
    def expected_error = @directory.file?("expected_error.txt") ? @directory.read("expected_error.txt") : nil
    def traces = @directory.files("trace_*.log").map { |file| File.basename(file, ".log") }

    def lower
      @lower ||= DogwoodPolicy::ParsedPolicySet.new(policy, service).lower(DogwoodPolicy::PolicySchema.new(schema))
    end

    # The verdict stream of a trace, as upstream's `replay_log` writes it for the corpus: one
    # line for each decision, with the event's place in the trace and whether it allowed.
    def replay(trace)
      lower.replay(@directory.read("#{trace}.log")).verdicts.map do |verdict|
        "@#{verdict.timestamp.to_i} (time point #{verdict.position}): #{verdict.verdict == :allow}"
      end
    end

    # The lines a trace's verdict stream must match, compared as upstream compares them.
    def expected_verdicts(trace)
      @directory.read("#{trace.sub("trace_", "expected_")}.out").lines.map(&:strip).reject(&:empty?)
    end

    def validation = DogwoodPolicy::Validator.new.validate(lower)

    # What rejects the case, as upstream reports it: the error that stops the policy set
    # from being built, or the messages of the validation errors; nil when nothing does.
    def rejection
      result = validation
      result.passed? ? nil : result.errors.map(&:message).join("\n")
    rescue DogwoodPolicy::Error => e
      e.message
    end

    private

    def policy = @directory.files("policy_*.dw").map { |file| @directory.read(file) }.join("\n")

    def schema
      @directory.file?("schema.cedarschema") ? @directory.read("schema.cedarschema") : @shared_schema
    end

    def service
      event_schema = @directory.file?("event.dwschema") ? @directory.read("event.dwschema") : @event_schema
      DogwoodPolicy::ServiceSchema.new(event_schema: event_schema, providers: @directory.providers,
                                       macros: @directory.macros)
    end
  end
end
