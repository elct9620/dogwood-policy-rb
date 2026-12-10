# frozen_string_literal: true

module DogwoodCorpus
  # The checks the upstream harnesses make of the corpus groups: which policy sets validate and
  # which are rejected, and the verdicts each trace replays to. Each group is lowered with the
  # service schema its upstream harness uses: the defaults for pure Cedar, the request and
  # response event schema for the others.
  class Suite
    include Enumerable

    HANDWRITTEN = "passing/cedar_only/corpus_handwritten"
    EXPECTED_FAILURES = "expected_failures/corpus"
    PROVIDER_ONLY = "passing/provider_only"
    TEMPORAL_ONLY = "passing/temporal_only"
    MACROS = "passing/macros/corpus"
    MIXED = "passing/mixed/corpus"

    def initialize(source: Directory.new(ROOT))
      raise "#{ROOT} is empty; run `git submodule update --init`" unless source.exist?("README.md")

      @source = source
    end

    def each(&)
      return enum_for(:each) unless block_given?

      [*handwritten, *expected_failures, *provider_only, *replays].each(&)
    end

    private

    def cases(group, shared_schema: nil, event_schema: nil)
      @source.files("#{group}/*/").map do |dir|
        Case.new(source: @source, path: dir.delete_suffix("/"),
                 shared_schema: shared_schema, event_schema: event_schema)
      end
    end

    def event_schema = @source.read("fixtures/request_response.dwschema")

    # Each policy set lowers against its schema and validates.
    def handwritten
      cases(HANDWRITTEN).select { |kase| @source.exist?("#{kase.path}/schema.cedarschema") }
                        .map { |kase| ValidationCheck.new(kase) }
    end

    # Each policy set is rejected, and with the pinned message when the case has one.
    def expected_failures
      cases(EXPECTED_FAILURES, shared_schema: "", event_schema: event_schema).flat_map do |kase|
        [RejectionCheck.new(kase), (PinnedErrorCheck.new(kase) if kase.expected_error)].compact
      end
    end

    # Each policy set validates, unless the case says why it need not.
    def provider_only
      shared_schema = @source.read("#{PROVIDER_ONLY}/shared_schema.cedarschema")
      cases("#{PROVIDER_ONLY}/corpus", shared_schema: shared_schema, event_schema: event_schema)
        .reject(&:skip_validation?)
        .map { |kase| ValidationCheck.new(kase) }
    end

    # Each trace replays to the verdicts the case expects.
    def replays
      [*cases("#{TEMPORAL_ONLY}/corpus", shared_schema: @source.read("#{TEMPORAL_ONLY}/shared_schema.cedarschema"),
                                         event_schema: event_schema),
       *cases(MACROS, shared_schema: "", event_schema: event_schema),
       *cases(MIXED, shared_schema: "", event_schema: event_schema),
       *cases("#{PROVIDER_ONLY}/corpus", shared_schema: @source.read("#{PROVIDER_ONLY}/shared_schema.cedarschema"),
                                         event_schema: event_schema)]
        .flat_map { |kase| kase.traces.map { |trace| ReplayCheck.new(kase, trace) } }
    end
  end
end
