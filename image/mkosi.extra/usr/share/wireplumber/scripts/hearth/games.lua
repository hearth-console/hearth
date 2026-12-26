-- A game plays streams, and is nothing else to the console: a node that would
-- record, that would be an output, a microphone or a filter for everyone, or
-- that would keep an output for itself, is removed before any policy sees it,
-- or as soon as it changes into one. Permissions cannot say this, since they
-- are about the objects of others.

log = Log.open_topic ("s-hearth")

function isStream (node)
  return node:get_property ("media.class") == "Stream/Output/Audio"
      and node:get_property ("node.link-group") == nil
      and not node.properties:get_boolean ("node.exclusive")
end

function remove (node)
  log:warning (node, "removed a node that a game may not have")
  node:request_destroy ()
end

SimpleEventHook {
  name = "hearth/remove-nodes-of-games",
  before = "node/create-item",
  interests = {
    EventInterest {
      Constraint { "event.type", "=", "node-added" },
      Constraint { "client.id", "+" },
    },
  },
  execute = function (event)
    local node = event:get_subject ()
    local clients = event:get_source ():call ("get-object-manager", "client")
    local client = clients:lookup {
      Constraint { "bound-id", "=", node:get_property ("client.id"), type = "gobject" }
    }
    if client == nil or client:get_property ("pipewire.sec.socket") ~= "pipewire-games" then
      return
    end

    if isStream (node) then
      node:connect ("notify::properties", function (changed)
        if not isStream (changed) then
          remove (changed)
        end
      end)
      return
    end

    remove (node)
    event:stop_processing ()
  end
}:register ()
