# frozen_string_literal: true

RSpec.describe DogwoodPolicy::EventBuilder do
  subject(:builder) { described_class.new("Drupe::Action::Read", "request") }

  describe ".new" do
    it "builds an event of the action and kind with the time and scope it is given" do
      event = builder.timestamp(Time.at(10, in: "+08:00"))
                     .principal(CedarPolicy::EntityUid.new("Drupe::OAuthUser", "alice"))
                     .resource({ type: "Drupe::Gateway", id: "gw1" })
                     .build

      expect(event).to have_attributes(
        kind: "request", action: "Read", namespace: %w[Drupe Action], timestamp: Time.at(10),
        principal: 'Drupe::OAuthUser::"alice"', resource: 'Drupe::Gateway::"gw1"'
      )
      expect(event.timestamp).to be_utc
    end

    it "is at time 0 and wraps no request until given them" do
      expect(builder.build).to have_attributes(timestamp: Time.at(0), principal: nil, resource: nil)
    end

    it "takes the timestamp in seconds" do
      expect(builder.timestamp(7200).build.timestamp).to eq(Time.at(7200))
    end

    it "splits an action id at its last ::, but keeps the id of an action reference whole" do
      split = described_class.new("Drupe::Action::a::b", "request").build
      whole = described_class.new(CedarPolicy::EntityUid.new("Drupe::Action", "a::b"), "request").build

      expect([split, whole].map { |event| [event.namespace, event.action] })
        .to eq([[%w[Drupe Action a], "b"], [%w[Drupe Action], "a::b"]])
    end

    it "takes the action id and the kind as Symbols too" do
      event = described_class.new(:"Drupe::Action::Read", :request).build

      expect(event).to have_attributes(action: "Read", namespace: %w[Drupe Action], kind: "request")
    end

    it "raises EventError for an action that is no entity reference" do
      expect { described_class.new({ id: "Read" }, "request") }
        .to raise_error(DogwoodPolicy::EventError, /invalid entity reference/)
    end
  end

  describe "#build and the changes before it" do
    it "changes itself and returns itself" do
      expect(builder.timestamp(1).field(:input, :user, "alice").request_context("input", "user", "alice"))
        .to be(builder)
    end

    it "builds again after a build, with the changes made since, and leaves the earlier event as it was" do
      first = builder.timestamp(1).build
      second = builder.timestamp(2).build

      expect([first, second].map(&:timestamp)).to eq([Time.at(1), Time.at(2)])
    end

    it "cannot be copied" do
      expect { builder.dup }.to raise_error(TypeError)
    end

    it "raises EventError for an entity reference that is not one, and keeps what it had" do
      builder.principal({ type: "Drupe::OAuthUser", id: "alice" })

      expect { builder.principal({ id: "bob" }) }.to raise_error(DogwoodPolicy::EventError, /invalid entity reference/)
      expect(builder.build.principal).to eq('Drupe::OAuthUser::"alice"')
    end

    it "raises EventError for a value Dogwood cannot read" do
      expect { builder.field(:input, :count, 2**64) }.to raise_error(DogwoodPolicy::EventError, /out of range/)
    end

    it "raises EventError for entity attributes that are not a Hash" do
      expect { builder.entity({ type: "Drupe::Gateway", id: "gw1" }, [1]) }
        .to raise_error(DogwoodPolicy::EventError, /invalid entity attributes/)
    end

    it "raises EventError for entity parents that are not entity references" do
      expect { builder.entity_parents({ type: "Drupe::Gateway", id: "gw1" }, [1]) }
        .to raise_error(DogwoodPolicy::EventError, /invalid entity parents/)
    end

    describe "event bounds" do
      def nested(depth) = depth.zero? ? "alice" : [nested(depth - 1)]

      it "takes a value nested as deep as an event of a Hash takes" do
        expect { builder.field(:input, :list, nested(127)) }.not_to raise_error
      end

      it "raises EventError for a value nested deeper than an event of a Hash takes" do
        expect { builder.field(:input, :list, nested(128)) }.to raise_error(DogwoodPolicy::EventError, /nested deeper/)
      end

      it "counts the values of every call toward the limit of one event" do
        builder.field(:input, :list, Array.new(60_000, "a"))

        expect { builder.request_context(:input, :list, Array.new(60_000, "a")) }
          .to raise_error(DogwoodPolicy::EventError, /values/)
      end

      it "counts the strings of every call toward the limit of one event" do
        builder.logged_field(:note, "a" * (10 * 1024 * 1024))

        expect { builder.request_context_field(:note, "a" * (10 * 1024 * 1024)) }
          .to raise_error(DogwoodPolicy::EventError, /strings total/)
      end

      it "counts nothing of a call it refuses" do
        builder.field(:input, :list, Array.new(60_000, "a"))
        expect { builder.field(:input, :more, Array.new(60_000, "a")) }.to raise_error(DogwoodPolicy::EventError)

        expect { builder.field(:input, :rest, Array.new(39_000, "a")) }.not_to raise_error
      end
    end
  end
end
