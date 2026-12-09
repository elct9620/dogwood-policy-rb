Dogwood Policy
===

Ruby bindings for [Dogwood](https://github.com/dogwood-policy/dogwood), the Cedar-based policy language that adds temporal conditions over an agent's recent events.

Every Cedar policy is a Dogwood policy, so the value objects of [cedar_policy](https://github.com/elct9620/cedar-policy-rb), such as `CedarPolicy::EntityUid`, `CedarPolicy::Entity` and `CedarPolicy::Context`, can be passed in without depending on that gem.

## Installation

Install the gem and add to the application's Gemfile by executing:

    $ bundle add dogwood_policy

If bundler is not being used to manage dependencies, install the gem by executing:

    $ gem install dogwood_policy

## Usage

> [!WARNING]
> This gem is still under development and the API may change in the future.

## Roadmap

* [ ] Live authorization with temporal history
* [ ] Check and validate policies against the schemas
* [ ] Lower policies to Cedar
* [ ] Replay a trace
* [ ] Explain policies
* [ ] Check action schemas, event schemas and provider declarations
* [ ] Generate a Cedar action schema from an MCP `tools/list` manifest

## Development

After checking out the repo, run `bin/setup` to install dependencies. Then, run `rake spec` to run the tests. You can also run `bin/console` for an interactive prompt that will allow you to experiment.

To install this gem onto your local machine, run `bundle exec rake install`. Releases are made by release-please from the commit messages.

## Contributing

Bug reports and pull requests are welcome on GitHub at https://github.com/elct9620/dogwood-policy-rb.

## License

The gem is available as open source under the terms of the [Apache-2.0 License](https://opensource.org/license/apache-2-0).
