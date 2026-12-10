# frozen_string_literal: true

RSpec.describe DogwoodPolicy::Validator do
  subject(:result) { described_class.new.validate(lower(policy, schema)) }

  let(:schema) do
    "entity User = { age: Long }; action view appliesTo { principal: [User], resource: [User] };"
  end

  context "with policies that check out" do
    let(:policy) { 'permit (principal, action == Action::"view", resource);' }

    it { is_expected.to have_attributes(passed?: true, passed_without_warnings?: true, errors: [], warnings: []) }
  end

  context "with a type error the policy set lowers with" do
    let(:policy) { 'permit (principal, action == Action::"view", resource) when { principal.age == "x" };' }

    it "fails with Dogwood's finding" do
      expect(result).to have_attributes(passed?: false, passed_without_warnings?: false, warnings: [])
      expect(result.errors).to contain_exactly(
        have_attributes(severity: :error, message: /Long and String are not compatible/, help: /compatible types/,
                        labels: [have_attributes(start: Integer, len: Integer)])
      )
    end
  end

  context "with only a warning" do
    let(:policy) { 'permit (principal, action == Action::"view", resource) when { "аbc" != "abc" };' }

    it "passes, though not without warnings" do
      expect(result).to have_attributes(passed?: true, passed_without_warnings?: false, errors: [])
      expect(result.warnings).to contain_exactly(have_attributes(severity: :warning, message: /mixed scripts/))
    end
  end
end
