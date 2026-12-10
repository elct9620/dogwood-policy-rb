# frozen_string_literal: true

namespace :corpus do
  desc "Rewrite the failure list of the Dogwood corpus from the current results"
  task failure_list: :compile do
    $LOAD_PATH.unshift(File.expand_path("../lib", __dir__))
    require "dogwood_policy"
    require_relative "../spec/support/dogwood_corpus"

    failures = DogwoodCorpus::Suite.new.reject(&:pass?).map(&:key)
    DogwoodCorpus::FailureList.load.update(failures).write
    puts "#{failures.size} failing checks in #{DogwoodCorpus::FAILURE_LIST}"
  end
end
