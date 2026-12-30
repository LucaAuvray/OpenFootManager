//! The call to a game played on another machine. When it is cut, it is placed again until someone answers.

use std::io;
use std::net::{Shutdown, TcpStream, ToSocketAddrs};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::Duration;

use crate::host::{SILENCE, STUCK, fresh};
use crate::places::Link;
use crate::wire::{
    GREETING, Hello, Key, LARGE, Message, PROTOCOL, Reader, SMALL, Welcome, Writer, knock,
};
use crate::{Answer, Ask};

/// Between two tries.
const AGAIN: Duration = Duration::from_secs(3);

pub(crate) enum Heard {
    /// He has a seat, of this key.
    In(Key),
    Answer(Box<Answer>),
    /// Refused: it is of no use to try again.
    No(String),
    /// Cut, or nobody answers; tries again.
    Lost(String),
}

#[derive(Default)]
struct Slot {
    writer: Option<Writer>,
    over: bool,
}

#[derive(Default)]
struct Phone {
    slot: Mutex<Slot>,
    moved: Condvar,
}

impl Phone {
    fn slot(&self) -> MutexGuard<'_, Slot> {
        self.slot.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn send(&self, message: &Message) -> bool {
        let mut slot = self.slot();
        let sent = slot.writer.as_mut().map(|w| w.send(message));
        sent.is_some_and(|s| s.is_ok())
    }

    fn hang_up(&self, slot: &mut Slot) {
        if let Some(writer) = slot.writer.take() {
            let _ = writer.stream().shutdown(Shutdown::Both); // may already be cut
        }
    }
}

pub(crate) struct Guest {
    pub id: u64,
    phone: Arc<Phone>,
}

impl Guest {
    pub fn call(mut link: Link, tell: impl Fn(u64, Heard) + Send + 'static) -> io::Result<Guest> {
        let (id, phone) = (fresh(), Arc::<Phone>::default());
        let own = phone.clone();
        thread::Builder::new().name("guest".into()).spawn(move || {
            loop {
                let end = once(&own, &mut link, &|heard| tell(id, heard));
                // before it is told: what would leave by a dead line would never be answered
                own.hang_up(&mut own.slot());
                match end {
                    Ok(None) => return,
                    Ok(Some(why)) => return tell(id, Heard::No(why)),
                    Err(e) => tell(id, Heard::Lost(e.to_string())),
                }
                let mut slot = own.slot();
                if !slot.over {
                    slot = (own.moved.wait_timeout(slot, AGAIN))
                        .unwrap_or_else(PoisonError::into_inner)
                        .0;
                }
                if slot.over {
                    return;
                }
            }
        })?;
        Ok(Guest { id, phone })
    }

    /// False when nobody listens.
    pub fn ask(&self, ask: Ask) -> bool {
        self.phone.send(&Message::Ask(ask))
    }
}

impl Drop for Guest {
    fn drop(&mut self) {
        let mut slot = self.phone.slot();
        slot.over = true;
        self.phone.hang_up(&mut slot);
        self.phone.moved.notify_all();
    }
}

/// One call, to its end: an error when it is cut, a reason when he is refused, nothing when he hangs up.
fn once(phone: &Phone, link: &mut Link, tell: &dyn Fn(Heard)) -> io::Result<Option<String>> {
    let stream = reach(&link.address)?;
    stream.set_nodelay(true)?;
    stream.set_write_timeout(Some(STUCK))?;
    let refused = |_| io::Error::other("l'hôte ne reconnaît pas cette invitation");
    let (mut reader, mut writer) = knock(stream, link.key).map_err(refused)?;
    writer.send(&PROTOCOL)?;
    let hello = Hello {
        name: link.name.clone(),
        seat: link.seat,
    };
    writer.send(&hello)?;
    match reader.read(SMALL, SILENCE)? {
        Welcome::No(why) => return Ok(Some(why)),
        Welcome::In(seat) => link.seat = Some(seat),
    }
    {
        let mut slot = phone.slot();
        if slot.over {
            return Ok(None);
        }
        slot.writer = Some(writer);
    }
    tell(Heard::In(link.seat.expect("just given")));
    let end = listen(&mut reader, phone, tell);
    if phone.slot().over {
        Ok(None)
    } else {
        end.map(|()| None)
    }
}

/// Until the host closes the game to him.
fn listen(reader: &mut Reader, phone: &Phone, tell: &dyn Fn(Heard)) -> io::Result<()> {
    loop {
        let answer: Answer = reader.read(LARGE, SILENCE)?;
        if answer == Answer::default() {
            phone.send(&Message::Ping); // a sign of life for a sign of life
            continue;
        }
        let closed = answer.closed;
        tell(Heard::Answer(Box::new(answer)));
        if closed {
            return Ok(());
        }
    }
}

fn reach(address: &str) -> io::Result<TcpStream> {
    let mut last = io::Error::other("adresse inconnue");
    for address in address.to_socket_addrs()? {
        match TcpStream::connect_timeout(&address, GREETING) {
            Ok(stream) => return Ok(stream),
            Err(e) => last = e,
        }
    }
    Err(last)
}

#[cfg(test)]
mod tests {
    use std::net::{Ipv4Addr, TcpListener};
    use std::sync::mpsc;

    use super::*;
    use crate::wire::admit;

    /// Whoever is told of a cut must not speak into the dead line: nobody would ever answer.
    #[test]
    fn nothing_leaves_by_a_line_that_was_cut() {
        let key = Key::random().unwrap();
        let door = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let link = Link {
            address: door.local_addr().unwrap().to_string(),
            key,
            name: "Bob Vent".into(),
            seat: None,
        };
        let guest = Arc::<Mutex<Option<Guest>>>::default();
        let (own, (tell, told)) = (guest.clone(), mpsc::channel());
        let heard = move |_, heard| {
            if let Heard::Lost(_) = heard {
                let sent = own.lock().unwrap().as_ref().map(|g| g.ask(Ask::Continue));
                let _ = tell.send(sent); // heard once is enough
            }
        };
        *guest.lock().unwrap() = Some(Guest::call(link, heard).unwrap());
        let (mut reader, mut writer) = admit(door.accept().unwrap().0, key).unwrap();
        assert_eq!(reader.read::<u16>(SMALL, GREETING).unwrap(), PROTOCOL);
        let _: Hello = reader.read(SMALL, GREETING).unwrap();
        writer.send(&Welcome::In(key)).unwrap();
        drop((reader, writer));
        assert_eq!(told.recv().unwrap(), Some(false));
        *guest.lock().unwrap() = None;
    }
}
