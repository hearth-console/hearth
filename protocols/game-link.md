# The link between the games of two consoles

A game linked to that of another console, as by the cable or the wireless of
the real ones ([ADR 0088](../docs/adr/0088-play-together.md)), speaks to it
over one socket. The shell gives that socket to the engine with `Link()`
([`org.bathynomos.Game1`](dbus/org.bathynomos.Game1.xml)); what is at the other
end is another engine on the same console, or what carries the packets to the
other console. An engine cannot tell which, and knows nothing of addresses or
of pairing.

- **Socket**: a connected `AF_UNIX` socket of type `SOCK_SEQPACKET`. One
  message is one packet.
- **Numbers**: each console of a link has one, from 0. There are two consoles
  today, 0 and 1; the packets say who sends and who receives so that more can
  come. The console 0 leads where the cores tell one from the others.
- **The end**: the socket closes. It is a cable pulled out: the game goes on
  alone and says so itself, if it does. An engine ends the link by closing its
  end, and by exiting. What carries the packets closes both ends when one is
  lost.

## Packets

| Bytes | Content |
|---|---|
| 1 | Kind |
| 1 | Flags: bit 0 is set when the packet must arrive, in the order of the others that must. The others are 0 |
| 1 | Number of the console that sends |
| 1 | Number of the one that receives, 255 for every other one |
| … | Data, 64 KiB at most |

| Kind | Content |
|---|---|
| 0 Data | What the core of the game sends. Only a core of the same protocol reads it |
| 1 Paused | The game is paused. No data, must arrive, for every console |
| 2 Resumed | It goes on. The same |

- **Before the link**, the shell compares the `LinkProtocol` of the two
  engines. They are the same, or there is no link: nothing of it is said on the
  socket.
- **Pause**: an engine sends Paused before `Pause()` returns, and reads nothing
  until `Resume()`, after which it sends Resumed. An engine that is linked
  while it is paused sends Paused at once.
- **Held**: an engine that receives Paused stops its game as for a pause: no
  frame, sound or vibration, and the save goes to the storage. It answers its
  control interface, where `LinkState` is `held`, and keeps reading until
  Resumed or the end of the link. Its own `State` does not change.
- **Time**: packets are read between two frames too, as soon as they come.
- **What is refused**: a message without a whole header, too large, of an
  unknown kind, or with other numbers than those of its two consoles ends the
  link. So does one that cannot follow the one before: data or Paused from a
  console that is paused, and Resumed from one that is not. So does a packet that must arrive when the socket is full:
  the other end has stopped reading without having said Paused. A packet that
  need not arrive is then dropped.
- **Trust**: the data comes from another console. The engine gives it to the
  core, in the sandbox of the game.
