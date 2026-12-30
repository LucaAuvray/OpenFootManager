//! What goes over the network: invitations, and messages that nobody without the key of the game can read, forge or
//! replay. Whatever comes in is bounded before it is read.

use std::fmt;
use std::io::{self, ErrorKind, Read, Write};
use std::net::TcpStream;
use std::str::FromStr;
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use snow::{Builder, HandshakeState, StatelessTransportState};

use crate::Ask;

/// Raised with every change of `Ask`, `Answer`, `Hello`, `Welcome` or of what they are made of: two different games do not
/// understand each other.
pub const PROTOCOL: u16 = 3;

const NOISE: &str = "Noise_NNpsk0_25519_ChaChaPoly_BLAKE2s";
/// Bytes of a frame, its seal included.
const FRAME: usize = 65_535;
const SEAL: usize = 16;
/// Bytes of what a player may send, and of what he is answered, compressed or not.
pub(crate) const SMALL: usize = 64 << 10;
pub(crate) const LARGE: usize = 16 << 20;
const LEVEL: i32 = 1;
/// For each step of a greeting.
pub(crate) const GREETING: Duration = Duration::from_secs(10);

/// Opens a game, or gives a player his seat back.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Key([u8; 16]);

impl Key {
    pub fn random() -> io::Result<Key> {
        let mut key = [0; 16];
        getrandom::fill(&mut key).map_err(io::Error::other)?;
        Ok(Key(key))
    }
}

impl fmt::Display for Key {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.iter().try_for_each(|b| write!(f, "{b:02x}"))
    }
}

/// A key is never written by accident.
impl fmt::Debug for Key {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Key")
    }
}

impl FromStr for Key {
    type Err = String;

    fn from_str(text: &str) -> Result<Key, String> {
        let wrong = || "clé illisible : 32 chiffres et lettres de a à f".to_owned();
        if text.len() != 32 || !text.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(wrong());
        }
        let key = u128::from_str_radix(text, 16).map_err(|_| wrong())?;
        Ok(Key(key.to_be_bytes()))
    }
}

impl Serialize for Key {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for Key {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Key, D::Error> {
        let text = String::deserialize(d)?;
        text.parse().map_err(serde::de::Error::custom)
    }
}

/// What the host sends to those who are to join: where, and the key.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Invite {
    /// Host and port.
    pub address: String,
    pub key: Key,
}

impl fmt::Display for Invite {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}/{}", self.address, self.key)
    }
}

impl FromStr for Invite {
    type Err = String;

    /// Copied from a message, it may have been cut into lines.
    fn from_str(text: &str) -> Result<Invite, String> {
        let text: String = text.split_whitespace().collect();
        let (address, key) =
            (text.rsplit_once('/')).ok_or("invitation incomplète : adresse:port/clé")?;
        let port = address
            .rsplit_once(':')
            .filter(|(host, _)| !host.is_empty());
        let port = port.and_then(|(_, port)| port.parse::<u16>().ok());
        if port.is_none_or(|p| p == 0) {
            return Err("invitation incomplète : il manque l'adresse ou le port".into());
        }
        Ok(Invite {
            address: address.to_owned(),
            key: key.parse()?,
        })
    }
}

/// What a player says once the host has read his `PROTOCOL`, sent alone before it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Hello {
    pub name: String,
    /// Of the seat he had.
    pub seat: Option<Key>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum Welcome {
    /// Refused, and why. First, and never changed: other versions read it.
    No(String),
    /// The key of his seat.
    In(Key),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) enum Message {
    /// He is still there.
    Ping,
    Ask(Ask),
}

fn broken(why: impl fmt::Display) -> io::Error {
    io::Error::new(ErrorKind::InvalidData, why.to_string())
}

fn write_frame(out: &mut TcpStream, frame: &[u8]) -> io::Result<()> {
    let size = u16::try_from(frame.len()).map_err(broken)?;
    out.write_all(&[&size.to_be_bytes(), frame].concat())
}

/// Reads it all before `by`, however slowly it comes in.
fn fill(from: &mut TcpStream, mut buffer: &mut [u8], by: Instant) -> io::Result<()> {
    while !buffer.is_empty() {
        let left = by.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(ErrorKind::TimedOut.into());
        }
        from.set_read_timeout(Some(left))?;
        match from.read(buffer) {
            Ok(0) => return Err(ErrorKind::UnexpectedEof.into()),
            Ok(n) => buffer = &mut buffer[n..],
            Err(e) if e.kind() == ErrorKind::Interrupted => {}
            Err(e) => return Err(e),
        }
    }
    Ok(())
}

fn read_frame<'a>(
    from: &mut TcpStream,
    buffer: &'a mut [u8; FRAME],
    by: Instant,
) -> io::Result<&'a [u8]> {
    let mut size = [0; 2];
    fill(from, &mut size, by)?;
    let frame = &mut buffer[..usize::from(u16::from_be_bytes(size))];
    fill(from, frame, by)?;
    Ok(frame)
}

pub(crate) struct Writer {
    stream: TcpStream,
    noise: Arc<StatelessTransportState>,
    sent: u64,
}

pub(crate) struct Reader {
    stream: TcpStream,
    noise: Arc<StatelessTransportState>,
    seen: u64,
}

fn builder(psk: &[u8; 32]) -> io::Result<Builder<'_>> {
    let params = NOISE.parse().map_err(broken)?;
    Builder::new(params).psk(0, psk).map_err(broken)
}

/// The key of a game, as long as the cipher wants it.
fn psk(key: Key) -> [u8; 32] {
    let mut psk = [0; 32];
    psk[..16].copy_from_slice(&key.0);
    psk
}

fn open(noise: HandshakeState, stream: TcpStream) -> io::Result<(Reader, Writer)> {
    let noise = Arc::new(noise.into_stateless_transport_mode().map_err(broken)?);
    let reader = Reader {
        stream: stream.try_clone()?,
        noise: noise.clone(),
        seen: 0,
    };
    Ok((
        reader,
        Writer {
            stream,
            noise,
            sent: 0,
        },
    ))
}

/// Greets the host of the game of this key.
pub(crate) fn knock(mut stream: TcpStream, key: Key) -> io::Result<(Reader, Writer)> {
    let (mut buffer, mut frame) = ([0; FRAME], [0; 128]);
    let psk = psk(key);
    let mut noise = builder(&psk)?.build_initiator().map_err(broken)?;
    let size = noise.write_message(&[], &mut frame).map_err(broken)?;
    write_frame(&mut stream, &frame[..size])?;
    let answer = read_frame(&mut stream, &mut buffer, Instant::now() + GREETING)?;
    noise.read_message(answer, &mut frame).map_err(broken)?;
    open(noise, stream)
}

/// Lets in who knows the key of the game; the others do not get a byte.
pub(crate) fn admit(mut stream: TcpStream, key: Key) -> io::Result<(Reader, Writer)> {
    let (mut buffer, mut frame) = ([0; FRAME], [0; 128]);
    let psk = psk(key);
    let mut noise = builder(&psk)?.build_responder().map_err(broken)?;
    let first = read_frame(&mut stream, &mut buffer, Instant::now() + GREETING)?;
    noise.read_message(first, &mut frame).map_err(broken)?;
    let size = noise.write_message(&[], &mut frame).map_err(broken)?;
    write_frame(&mut stream, &frame[..size])?;
    open(noise, stream)
}

impl Writer {
    pub fn send(&mut self, message: &impl Serialize) -> io::Result<()> {
        let plain = postcard::to_allocvec(message).map_err(broken)?;
        let packed = zstd::bulk::compress(&plain, LEVEL)?;
        let size = FRAME - SEAL - 1;
        let count = packed.len().div_ceil(size);
        for (i, part) in packed.chunks(size).enumerate() {
            // the first byte tells whether something follows
            let part = [&[u8::from(i + 1 < count)], part].concat();
            let mut sealed = vec![0; part.len() + SEAL];
            (self.noise.write_message(self.sent, &part, &mut sealed)).map_err(broken)?;
            self.sent += 1;
            write_frame(&mut self.stream, &sealed)?;
        }
        Ok(())
    }

    pub fn stream(&self) -> &TcpStream {
        &self.stream
    }
}

impl Reader {
    /// The next message, of `most` bytes at most, unless it takes longer than `patience`.
    pub fn read<T: DeserializeOwned>(&mut self, most: usize, patience: Duration) -> io::Result<T> {
        let by = Instant::now() + patience;
        let (mut buffer, mut part) = ([0; FRAME], [0; FRAME]);
        let mut packed = Vec::new();
        loop {
            let sealed = read_frame(&mut self.stream, &mut buffer, by)?;
            let size = (self.noise.read_message(self.seen, sealed, &mut part)).map_err(broken)?;
            self.seen += 1;
            let (more, data) = part[..size].split_first().ok_or_else(|| broken("vide"))?;
            if packed.len() + data.len() > most {
                return Err(broken("message trop long"));
            }
            packed.extend_from_slice(data);
            if *more == 0 {
                break;
            }
        }
        let plain = zstd::bulk::decompress(&packed, most)?;
        postcard::from_bytes(&plain).map_err(broken)
    }
}

#[cfg(test)]
mod tests {
    use std::net::{Shutdown, TcpListener};
    use std::thread;

    use ofm_content::{Plugins, assemble};
    use ofm_view::view::Screen;
    use ofm_world::{ClubId, GenParams, PersonId, WorldSize};

    use super::*;
    use crate::Answer;
    use crate::game::Game;

    /// The two ends of a connection.
    fn pair(knocking: Key, asked: Key) -> [io::Result<(Reader, Writer)>; 2] {
        let door = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = door.local_addr().unwrap();
        let guest = thread::spawn(move || knock(TcpStream::connect(address)?, knocking));
        let host = admit(door.accept().unwrap().0, asked);
        // whoever is refused is hung up on
        [guest.join().unwrap(), host]
    }

    fn line() -> ((Reader, Writer), (Reader, Writer)) {
        let key = Key::random().unwrap();
        let [guest, host] = pair(key, key);
        (guest.unwrap(), host.unwrap())
    }

    #[test]
    fn a_screen_arrives_as_it_left() {
        let data = concat!(env!("CARGO_MANIFEST_DIR"), "/../../data");
        let setup = assemble(data.as_ref(), &[]).unwrap();
        let sim = setup.new_game(&GenParams::preset(WorldSize::Demo), 7);
        let mut game = Game::new(sim.unwrap(), Plugins::load(&[]));
        let seat = game.sit("Ada Lune");
        game.obey(seat, Ask::Take(ClubId(3), String::new()));
        game.day();
        let ((mut guest, mut asks), (mut host, mut answers)) = line();
        for screen in [
            Screen::News(None),
            Screen::Tactics,
            Screen::Training,
            Screen::Squad(ClubId(3)),
            Screen::Player(PersonId(5)),
            Screen::Search(Default::default()),
            Screen::Club(ClubId(4)),
        ] {
            let ask = Message::Ask(Ask::Look(screen));
            asks.send(&ask).unwrap();
            assert_eq!(host.read::<Message>(SMALL, GREETING).unwrap(), ask);
            let Message::Ask(ask) = ask else {
                unreachable!()
            };
            game.obey(seat, ask);
            let answer = Answer {
                head: Some(game.head(seat)),
                view: Some(Box::new(game.look(seat))),
                ..Answer::default()
            };
            answers.send(&answer).unwrap();
            assert_eq!(guest.read::<Answer>(LARGE, GREETING).unwrap(), answer);
        }
    }

    #[test]
    fn nobody_comes_in_without_the_key() {
        let (key, other) = (Key::random().unwrap(), Key::random().unwrap());
        assert_ne!(key, other);
        let [guest, host] = pair(other, key);
        assert!(guest.is_err() && host.is_err());
    }

    #[test]
    fn what_is_too_long_cut_short_or_changed_is_refused() {
        // several frames, then too many
        let ((_, mut guest), (mut host, _)) = line();
        let mut noise = 7u32;
        let long: Vec<u32> = std::iter::repeat_with(|| {
            noise = noise.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            noise
        })
        .take(100_000)
        .collect();
        let sender = thread::spawn(move || {
            guest.send(&long).unwrap();
            let _ = guest.send(&long); // the other end may have hung up
            long
        });
        let read = host.read::<Vec<u32>>(LARGE, GREETING).unwrap();
        assert!(host.read::<Vec<u32>>(SMALL, GREETING).is_err());
        drop(host);
        assert_eq!(read, sender.join().unwrap());

        // small on the wire, huge once unpacked
        let ((_, mut guest), (mut host, _)) = line();
        guest.send(&vec![0u8; SMALL * 4]).unwrap();
        assert!(host.read::<Vec<u8>>(SMALL, GREETING).is_err());

        let ((_, mut guest), (mut host, _)) = line();
        guest.stream.write_all(&[0, 40, 1, 2, 3]).unwrap();
        guest.stream.shutdown(Shutdown::Both).unwrap();
        assert!(host.read::<Message>(SMALL, GREETING).is_err());

        let ((_, mut guest), (mut host, _)) = line();
        write_frame(&mut guest.stream, &[9; 40]).unwrap();
        assert!(host.read::<Message>(SMALL, GREETING).is_err());

        // a message that is not one of those expected
        let ((_, mut guest), (mut host, _)) = line();
        guest.send(&[200u8; 9]).unwrap();
        assert!(host.read::<Message>(SMALL, GREETING).is_err());
    }

    #[test]
    fn an_invitation_is_read_back_however_it_was_pasted() {
        let invite = Invite {
            address: "192.168.1.20:7707".into(),
            key: "00ff10a0b0c0d0e0f0112233445566ff".parse().unwrap(),
        };
        let text = invite.to_string();
        assert_eq!(text, "192.168.1.20:7707/00ff10a0b0c0d0e0f0112233445566ff");
        let (start, end) = text.split_at(25);
        assert_eq!(format!("  {start}\r\n {end} ").parse(), Ok(invite));
        for wrong in [
            "",
            "192.168.1.20:7707",
            "192.168.1.20/00ff10a0b0c0d0e0f0112233445566ff",
            ":7707/00ff10a0b0c0d0e0f0112233445566ff",
            "a:0/00ff10a0b0c0d0e0f0112233445566ff",
            "a:70000/00ff10a0b0c0d0e0f0112233445566ff",
            "a:7707/00ff10a0b0c0d0e0f0112233445566f",
            "a:7707/+0ff10a0b0c0d0e0f0112233445566ff",
            "a:7707/é0ff10a0b0c0d0e0f0112233445566f",
        ] {
            assert!(wrong.parse::<Invite>().is_err(), "{wrong}");
        }
        let shown = format!(
            "{:?}",
            "a:1/00ff10a0b0c0d0e0f0112233445566ff".parse::<Invite>()
        );
        assert!(!shown.contains("00ff"), "{shown}");
    }
}
