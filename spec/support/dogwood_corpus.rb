# frozen_string_literal: true

require "json"

# Runs the regression corpora of Dogwood (dogwood-policy/dogwood, dogwood-language/tests)
# through this binding. Each case is a directory of policies and schemas; the checks follow
# the upstream harnesses of the groups this binding can run, those that need no event trace.
module DogwoodCorpus
  ROOT = File.expand_path("../fixtures/dogwood/dogwood-language/tests", __dir__)
  FAILURE_LIST = File.expand_path("../fixtures/dogwood_corpus_failure_list.yml", __dir__)
end

require_relative "dogwood_corpus/directory"
require_relative "dogwood_corpus/case"
require_relative "dogwood_corpus/check"
require_relative "dogwood_corpus/suite"
require_relative "dogwood_corpus/failure_list"
