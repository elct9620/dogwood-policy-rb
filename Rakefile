# frozen_string_literal: true

require "bundler/gem_tasks"
require "rspec/core/rake_task"

RSpec::Core::RakeTask.new(:spec)

require "rubocop/rake_task"

RuboCop::RakeTask.new

require "rb_sys/extensiontask"

task build: :compile

GEMSPEC = Gem::Specification.load("dogwood_policy.gemspec")

RbSys::ExtensionTask.new("dogwood_policy", GEMSPEC) do |ext|
  ext.lib_dir = "lib/dogwood_policy"
  ext.cross_compile = true
end

desc "Lint the Rust extension with clippy, treating warnings as errors"
task :clippy do
  sh "cargo", "clippy", "--quiet", "--", "-D", "warnings"
end

desc "Run the Rust tests of the extension, which hold it to dogwood-ops"
task :cargo_test do
  sh "cargo", "test", "--quiet", "--release"
end

task default: %i[compile spec rubocop clippy cargo_test]
