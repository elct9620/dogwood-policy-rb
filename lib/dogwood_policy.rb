# frozen_string_literal: true

require "bigdecimal"
require "date"
require "ipaddr"
require "json"

require_relative "dogwood_policy/version"
require_relative "dogwood_policy/error"
require_relative "dogwood_policy/diagnostic"
require_relative "dogwood_policy/timepoint_verdict"
require_relative "dogwood_policy/rejected_event"
require_relative "dogwood_policy/temporal_field"
require_relative "dogwood_policy/provider_field"
require_relative "dogwood_policy/phrase"
require_relative "dogwood_policy/json_serializable"

begin
  RUBY_VERSION =~ /(\d+\.\d+)/
  require "dogwood_policy/#{Regexp.last_match(1)}/dogwood_policy"
rescue LoadError
  require "dogwood_policy/dogwood_policy"
end

require_relative "dogwood_policy/active_support" if defined?(ActiveSupport)
