# frozen_string_literal: true

require "bigdecimal"
require "json"

require_relative "dogwood_policy/version"

begin
  RUBY_VERSION =~ /(\d+\.\d+)/
  require "dogwood_policy/#{Regexp.last_match(1)}/dogwood_policy"
rescue LoadError
  require "dogwood_policy/dogwood_policy"
end

# These reopen classes and read constants the native extension defines
require_relative "dogwood_policy/error"
require_relative "dogwood_policy/json_serializable"
