# frozen_string_literal: true

RSpec.describe DogwoodPolicy::LoweredPolicySet do
  subject(:policies) { lower(policy, schema) }

  let(:schema) do
    <<~SCHEMA
      namespace Drupe {
        entity Gateway;
        entity OAuthUser = { id: String } tags String;
        type ReadInput = { document: String };
        type ReadOutput = { content: String };
        action "Read" appliesTo {
          principal: [OAuthUser], resource: [Gateway],
          context: { input: ReadInput, output?: ReadOutput }
        };
      }
    SCHEMA
  end
  let(:policy) { 'permit(principal, action == Drupe::Action::"Read", resource);' }

  def request(timestamp, document)
    scope = 'scope(principal: Drupe::OAuthUser::"alice", resource: Drupe::Gateway::"gw1")'
    "@#{timestamp} #{scope} request_context(input: { document: #{document} }) " \
      'Drupe::Action::"Read"::request(callerPrincipal: Drupe::OAuthUser::"alice", ' \
      "callerResource: Drupe::Gateway::\"gw1\", input: { document: #{document} })"
  end

  describe "#replay" do
    it "decides each event of the trace" do
      report = policies.replay(request(1000, '"a"'))

      expect(report.verdicts).to contain_exactly(
        have_attributes(index: 0, position: 0, timestamp: 1000, verdict: :allow, determining_rules: [0], errors: [])
      )
      expect(report.rejected).to be_empty
    end

    it "reports a history event the event schema rejects, which no decision sees" do
      bad = '@2 scope(principal: Drupe::OAuthUser::"alice", resource: Drupe::Gateway::"gw1") ' \
            'Drupe::Action::"Read"::response(callerPrincipal: Drupe::OAuthUser::"alice", ' \
            'callerResource: Drupe::Gateway::"gw1", input: { document: 7 })'
      report = policies.replay("#{request(1, '"a"')}\n#{bad}")

      expect(report.verdicts.map(&:verdict)).to eq([:allow])
      expect(report.rejected).to contain_exactly(have_attributes(position: 1, timestamp: 2, reason: /document/))
    end

    it "decides as it does on the main thread in another thread" do
      decide = -> { policies.replay(request(1, '"a"')).verdicts.map(&:verdict) }

      expect(Thread.new(&decide).value).to eq(decide.call)
    end

    it "raises TraceError with the diagnostic of a trace that does not parse" do
      expect { policies.replay("@1 not a trace") }.to raise_error(DogwoodPolicy::TraceError) do |error|
        expect(error.diagnostic).to have_attributes(severity: :error, message: error.message)
      end
    end
  end
end
