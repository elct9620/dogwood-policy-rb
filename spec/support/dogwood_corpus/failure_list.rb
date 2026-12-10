# frozen_string_literal: true

require "yaml"

module DogwoodCorpus
  # Checks this binding cannot pass yet, grouped by the missing capability.
  class FailureList
    UNTRIAGED = "untriaged"
    HEADER = <<~YAML.freeze
      # Checks of the Dogwood corpus this binding cannot pass yet.
      # Each group names the missing capability; its checks run as pending.
      # Run `rake corpus:failure_list` to drop checks that pass and to add
      # new failures to "#{UNTRIAGED}". Move each new failure to its cause.
    YAML

    def self.load
      new(File.exist?(FAILURE_LIST) ? YAML.safe_load_file(FAILURE_LIST) || {} : {})
    end

    def initialize(groups)
      @groups = groups
    end

    def reason_for(check)
      @reasons ||= @groups.each_value.with_object({}) do |group, reasons|
        pairs(group).each { |pair| reasons[pair] = group["reason"] }
      end
      @reasons[check.key]
    end

    # Keep only the listed checks that still fail; file the unlisted failures as untriaged.
    def update(failures)
      unlisted = failures.to_set
      @groups.each_value do |group|
        kept = pairs(group).select { |pair| failures.include?(pair) }
        group["checks"] = nest(kept)
        unlisted -= kept
      end
      file_untriaged(unlisted)
      @groups.reject! { |_, group| group["checks"].empty? }
      @reasons = nil
      self
    end

    def write
      groups = @groups.empty? ? "" : @groups.sort.to_h.to_yaml.delete_prefix("---\n")
      File.write(FAILURE_LIST, HEADER + groups)
    end

    private

    def file_untriaged(failures)
      checks = nest(pairs(@groups[UNTRIAGED]) + failures.to_a)
      @groups[UNTRIAGED] = { "reason" => "Not triaged yet", "checks" => checks }
    end

    def pairs(group)
      return [] unless group

      group.fetch("checks", {}).flat_map do |file, descriptions|
        descriptions.map { |description| [file, description] }
      end
    end

    def nest(pairs)
      pairs.uniq.group_by(&:first).sort.to_h { |file, grouped| [file, grouped.map(&:last)] }
    end
  end
end
