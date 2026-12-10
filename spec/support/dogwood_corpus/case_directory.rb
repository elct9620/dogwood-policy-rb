# frozen_string_literal: true

module DogwoodCorpus
  # One case directory in a source, its files read as the upstream harnesses read them.
  class CaseDirectory
    attr_reader :path

    def initialize(source, path)
      @source = source
      @path = path
    end

    def file?(name) = @source.exist?("#{path}/#{name}")
    def read(name) = @source.read("#{path}/#{name}")
    def files(pattern) = @source.files("#{path}/#{pattern}").map { |file| File.basename(file) }

    # Upstream reads `providers.json` from its file, which resolves each `scriptFile` next to
    # it. The binding takes the declarations as text, so each script is inlined as Dogwood asks,
    # in place: the rest of the text stays as written, as do the positions its errors report.
    def providers
      return unless file?("providers.json")

      read("providers.json").gsub(/"scriptFile"\s*:\s*"([^"]*)"/) do
        %("script": #{JSON.generate(read(Regexp.last_match(1)))})
      end
    end

    def macros = file?("macros.dw") ? read("macros.dw") : nil
  end
end
