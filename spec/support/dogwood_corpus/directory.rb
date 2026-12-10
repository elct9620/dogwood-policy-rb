# frozen_string_literal: true

module DogwoodCorpus
  # Test files on disk, addressed by their path under the root.
  class Directory
    def initialize(root)
      @root = root
    end

    def files(pattern) = Dir[File.join(@root, pattern)].map { |path| path.delete_prefix("#{@root}/") }.sort
    def exist?(path) = File.exist?(File.join(@root, path))
    def read(path) = File.read(File.join(@root, path))
  end
end
