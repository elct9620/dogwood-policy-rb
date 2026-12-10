# frozen_string_literal: true

module DogwoodPolicy
  # One node of a policy in semi-English: a template whose `{0}`, `{1}`, … slots hold its
  # children, the byte range of the source it came from, nil for text no source wrote, and a
  # layout hint, as Dogwood names it. #to_s is the node as Dogwood writes it.
  class Phrase
    attr_reader :template, :children, :span, :layout

    def to_s = @text
  end
end
