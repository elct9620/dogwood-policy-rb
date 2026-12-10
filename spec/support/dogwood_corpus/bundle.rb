# frozen_string_literal: true

module DogwoodCorpus
  # One documentation example bundle, named as upstream's examples harness names it: a policy
  # set, its action schema, the event schema, provider declarations and macro library it
  # overrides, and the explanation it reads as. It is parsed once, for all the checks made of it.
  class Bundle
    def initialize(directory)
      @directory = directory
    end

    def path = @directory.path
    def requires_arithmetic? = @directory.file?("requires-experimental-arithmetic")
    def expected_explanation = @directory.read("explain.out")

    def explanation = parsed.explain(schema).to_s
    def validation = DogwoodPolicy::Validator.new.validate(parsed.lower(schema))

    private

    def parsed = @parsed ||= DogwoodPolicy::ParsedPolicySet.new(@directory.read("policy.dw"), service)
    def schema = @schema ||= DogwoodPolicy::PolicySchema.new(@directory.read("schema.cedarschema"))

    # The bundle's event schema, under either name upstream accepts.
    def service
      name = %w[events.dwschema event.dwschema].find { |candidate| @directory.file?(candidate) }
      DogwoodPolicy::ServiceSchema.new(event_schema: name && @directory.read(name),
                                       providers: @directory.providers, macros: @directory.macros)
    end
  end
end
