# frozen_string_literal: true

module DogwoodCorpus
  # One case directory: its policies joined in file order, its own action schema or the
  # group's shared one, and its provider declarations, read as the upstream harnesses read them.
  Case = Data.define(:source, :path, :shared_schema, :event_schema) do
    def policy = source.files("#{path}/policy_*.dw").map { |file| source.read(file) }.join("\n")
    def schema = file?("schema.cedarschema") ? read("schema.cedarschema") : shared_schema
    def skip_validation? = file?("skip_validation.txt")
    def expected_error = file?("expected_error.txt") ? read("expected_error.txt") : nil

    # Upstream reads `providers.json` from its file, which resolves each `scriptFile` next to
    # it. The binding takes the declarations as text, so each script is inlined as Dogwood asks,
    # in place: the rest of the text stays as written, as do the positions its errors report.
    def providers
      return unless file?("providers.json")

      read("providers.json").gsub(/"scriptFile"\s*:\s*"([^"]*)"/) do
        %("script": #{JSON.generate(read(Regexp.last_match(1)))})
      end
    end

    def lower
      service = DogwoodPolicy::ServiceSchema.new(event_schema: event_schema, providers: providers)
      DogwoodPolicy::ParsedPolicySet.new(policy, service).lower(DogwoodPolicy::PolicySchema.new(schema))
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

    def file?(name) = source.exist?("#{path}/#{name}")
    def read(name) = source.read("#{path}/#{name}")
  end
end
