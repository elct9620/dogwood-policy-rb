# frozen_string_literal: true

require_relative "../support/dogwood_corpus"

RSpec.describe "Dogwood corpus" do
  failure_list = DogwoodCorpus::FailureList.load

  DogwoodCorpus::Suite.new.each do |check|
    it check.id do
      reason = failure_list.reason_for(check)
      pending(reason) if reason
      expect(check.actual).to eq(check.expected)
    end
  end
end
