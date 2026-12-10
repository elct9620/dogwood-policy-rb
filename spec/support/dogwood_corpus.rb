# frozen_string_literal: true

require "json"

# Runs the regression corpora of Dogwood (dogwood-policy/dogwood) through this binding: the
# language tests in dogwood-language/tests and the documentation examples in
# dogwood-docs/examples. Each case is a directory of policies and schemas; the checks follow
# the upstream harnesses of the groups this binding can run.
module DogwoodCorpus
  TESTS = File.expand_path("../fixtures/dogwood/dogwood-language/tests", __dir__)
  DOCS = File.expand_path("../fixtures/dogwood/dogwood-docs", __dir__)
  FAILURE_LIST = File.expand_path("../fixtures/dogwood_corpus_failure_list.yml", __dir__)
end

require_relative "dogwood_corpus/directory"
require_relative "dogwood_corpus/case_directory"
require_relative "dogwood_corpus/case"
require_relative "dogwood_corpus/bundle"
require_relative "dogwood_corpus/check"
require_relative "dogwood_corpus/suite"
require_relative "dogwood_corpus/failure_list"
