# frozen_string_literal: true

require_relative "dogwood_policy/version"

begin
  RUBY_VERSION =~ /(\d+\.\d+)/
  require "dogwood_policy/#{Regexp.last_match(1)}/dogwood_policy"
rescue LoadError
  require "dogwood_policy/dogwood_policy"
end
