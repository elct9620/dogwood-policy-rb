# frozen_string_literal: true

module DogwoodCorpus
  # The checks the upstream harnesses make of the corpus groups: which policy sets validate and
  # which are rejected, the verdicts each trace replays to, and how each documentation example
  # explains. Each group is lowered with the service schema its upstream harness uses: the
  # defaults for pure Cedar, the request and response event schema for the other language
  # tests, and whatever each documentation example carries.
  class Suite
    include Enumerable

    HANDWRITTEN = "passing/cedar_only/corpus_handwritten"
    EXPECTED_FAILURES = "expected_failures/corpus"
    PROVIDER_ONLY = "passing/provider_only"
    TEMPORAL_ONLY = "passing/temporal_only"
    MACROS = "passing/macros/corpus"
    MIXED = "passing/mixed/corpus"
    EXAMPLES = "examples"

    # The language tests and the documentation, both in the Dogwood submodule.
    def self.default_sources
      raise "#{TESTS} is empty; run `git submodule update --init`" unless File.exist?(File.join(TESTS, "README.md"))

      { tests: Directory.new(TESTS), docs: Directory.new(DOCS) }
    end

    def initialize(sources: self.class.default_sources)
      @tests = sources.fetch(:tests)
      @docs = sources.fetch(:docs)
    end

    def each(&)
      return enum_for(:each) unless block_given?

      [*handwritten, *expected_failures, *provider_only, *replays, *examples].each(&)
    end

    private

    def cases(group, shared_schema: nil, event_schema: nil)
      @tests.files("#{group}/*/").map do |dir|
        Case.new(CaseDirectory.new(@tests, dir.delete_suffix("/")), shared_schema: shared_schema,
                                                                    event_schema: event_schema)
      end
    end

    def event_schema = @tests.read("fixtures/request_response.dwschema")

    # Each policy set lowers against its schema and validates.
    def handwritten
      cases(HANDWRITTEN).select { |kase| @tests.exist?("#{kase.path}/schema.cedarschema") }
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
      shared_schema = @tests.read("#{PROVIDER_ONLY}/shared_schema.cedarschema")
      cases("#{PROVIDER_ONLY}/corpus", shared_schema: shared_schema, event_schema: event_schema)
        .reject(&:skip_validation?)
        .map { |kase| ValidationCheck.new(kase) }
    end

    # Each trace replays to the verdicts the case expects.
    def replays
      [*cases("#{TEMPORAL_ONLY}/corpus", shared_schema: @tests.read("#{TEMPORAL_ONLY}/shared_schema.cedarschema"),
                                         event_schema: event_schema),
       *cases(MACROS, shared_schema: "", event_schema: event_schema),
       *cases(MIXED, shared_schema: "", event_schema: event_schema),
       *cases("#{PROVIDER_ONLY}/corpus", shared_schema: @tests.read("#{PROVIDER_ONLY}/shared_schema.cedarschema"),
                                         event_schema: event_schema)]
        .flat_map { |kase| kase.traces.map { |trace| ReplayCheck.new(kase, trace) } }
    end

    # Each documentation example validates and explains as its explain.out reads, but those that
    # need Dogwood's off-by-default arithmetic, which upstream skips without it too.
    def examples
      @docs.files("#{EXAMPLES}/*/policy.dw")
           .map { |file| Bundle.new(CaseDirectory.new(@docs, File.dirname(file))) }
           .reject(&:requires_arithmetic?)
           .flat_map { |bundle| [ValidationCheck.new(bundle), ExplainCheck.new(bundle)] }
    end
  end
end
