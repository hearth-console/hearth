# 0093: The protocol between the devices of a home

Status: accepted (2026-12-28). Carries out [0070](0070-one-home-of-paired-devices.md) in `bathynomos-peer` and `bathynomos-sync`, for "Local sync".

## Context
0070 says which devices make a home, what they share and who may read what. This says how they speak. The local network is hostile: a guest, a cheap camera or a machine that answers in the place of another are all on it. No server, account or name can vouch for a device, since everything works without the Internet, and a small 32-bit ARM device must be able to take part.

## Decision

### Connections
- **QUIC, with TLS 1.3 and the raw public keys of both ends** ([RFC 9000](https://www.rfc-editor.org/rfc/rfc9000), [RFC 7250](https://www.rfc-editor.org/rfc/rfc7250)). There is no certificate, no authority and no date to check, so a wrong clock costs nothing. Many requests share a connection, and a large game does not hold back a save. The key exchange also resists a quantum computer.
- **A device has two keys**, Ed25519: one that is its identity and signs, which only the shell holds; one for its connections, which the identity signed and which the program that faces the network has. Whoever takes over that program can be this device for as long as it stays there, and can add nobody to the home.
- **The ends agree in the handshake on what the connection is for.** To exchange, a key that is neither of the home nor of a friend's console is refused before anything that it says is read. To pair, any key is taken, only while the player adds a device.
- **Only addresses of the local network are called or answered.** The program refuses the others itself, since the unit of a user cannot filter them.
- **UDP port 43270**, or any other when that one is taken: what is announced says which.

### Finding each other
- **DNS-SD over multicast DNS, `_bathynomos._udp`.** The name announced is random and new at each start. The devices of the home recognise one another by a tag worked out from the key for connections, which tells the others nothing. Someone who connects does learn that key, since a server shows its own first.
- **An address is never proof of anything**, only somewhere to try. Those of the last connections are kept, and the player can type one, for a network that blocks multicast.

### Pairing
- **Six digits that both show and that both players compare**, as in the numeric comparison of Bluetooth. They come from the keys of both ends and from a random value of each. The one that asks commits to its value before it knows the other's, so a machine in between has one chance in a million at each attempt, and no use for the keys that it could look for beforehand.
- **Three attempts in a row that end before the player compared close the door** until the page is opened again (0070).
- **What a device says of itself**, its name and its kind, is shown and never trusted: the player says what it is added as. One that awaits a single kind, as the home service does, refuses the others before it gives its random value.

### Exchanges
- **Each end first gives its list of devices**, so that a removal acts before anything else is given.
- **Then each asks for an overview of the other, and fetches the parts that differ.** A device that learns something tells the ones that it is connected to; one that learns nothing new tells nobody, so this ends, and a save crosses a third console on the way.
- **A device pulls what it lacks and is never sent anything.** What enters is so always checked by the one that keeps it, in the order and at the pace that it chooses.
- **Messages are JSON, each on a stream of its own after its size.** Unknown fields are ignored and an unknown request is answered as such, so that consoles of two versions of BathynomOS go on together. Files follow as they are, and a cut transfer goes on where it stopped, with whichever device has the same item.
- **Files of 1 MiB at most come many in one request**, up to 256 of them and 4 MiB, and reach the disk together. A game for computers can have tens of thousands, and asking for each, then waiting for the disk, took ten times as long: 325 s for 50,000 files of 16 KiB with 3 ms between the consoles, against 32 s.
- **Everything has a limit**: the size of each message, the requests at once, the time to answer, the slowest pace, the connections of one address. They are constants beside the code that they protect.

### Two programs
- **`bathynomos-sync` alone faces the network**, without a view of the files, the bus or the devices of the console. The shell answers it over [a link of its own](../../protocols/sync-link.md), and checks all that comes from it as from a stranger.
- **It runs while a device is paired or being added, and at no other time.** Without either, nothing listens (0020).

## Alternatives rejected
- **HTTPS with certificates**: names, dates and authorities that nobody in a home can vouch for, and a warning to learn to ignore.
- **Noise over TCP**: as sound, but streams, limits of flow and the return after a cut would be ours to write.
- **A code typed on the other device, with a key exchange by password**: longer with a controller than comparing six digits, for no more safety.
- **An existing tool for files, such as Syncthing**: it knows files and not saves that went two ways, players or removals, and its rights are by folder.
- **The program in the shell**: a fault in the reading of a message would give the library, the keys and the session.

## Consequences
- A network that keeps its machines apart, as those for guests often do, keeps the devices apart. The page lets the player type an address, which does not help there.
- Whoever listens on the network can tell that a device of BathynomOS is there, and by connecting to it, that it is the one of the day before.
- A device that was removed is told so as its connection is closed, and forgets the home.
- The version announced is 1. A change that older consoles cannot ignore takes another.

## How it is checked
The crates test each part, with stolen, silent and slow devices among them. The scenario `my-devices` starts three consoles on one network that leads nowhere: nothing listens on any at first; they are added to one home with a gamepad each; the first sends its game to the others, whose players take it; one player then goes on from the save of each console on the next. The scenario `devices-apart` goes on with the same consoles while their cables are unplugged and plugged in: a save passes through another console, a favourite reaches all of them, a damaged copy of a game is refused, and so are a console that was removed and a device of no home.

## What would change it
A flaw found in QUIC or in its library; homes whose networks block both multicast and typed addresses.
