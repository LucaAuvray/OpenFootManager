//! The door of a shared game: whoever knocks with its key gets a line to the simulation.

use std::io;
use std::net::{Ipv4Addr, Shutdown, SocketAddr, TcpListener, TcpStream, UdpSocket};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use crate::wire::{
    GREETING, Hello, Key, Message, PROTOCOL, Reader, SMALL, Welcome, Writer, admit, knock,
};
use crate::{Answer, Ask};

/// Connections at once.
const LINES: usize = 64;
/// A sign of life goes out this often, and each one is answered.
const PULSE: Duration = Duration::from_secs(20);
/// Without a sign of life for this long, the other end is gone.
pub(crate) const SILENCE: Duration = Duration::from_secs(90);
/// The other end no longer reads.
pub(crate) const STUCK: Duration = Duration::from_secs(30);
/// Lines of news kept for someone too slow to read them.
const SAID: usize = 20;

/// Never twice the same: tells what comes from a door, a line or a call that is no more.
pub(crate) fn fresh() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

/// What comes in by the door.
pub(crate) enum Event {
    Hello(Hello, Arc<Line>),
    /// From the line of this id; no other comes before it is carried out.
    Ask(u64, Ask),
    Gone(u64),
}

#[derive(Default)]
struct Slot {
    welcome: Option<Welcome>,
    answer: Option<Answer>,
    /// Something was asked for, and the answer has not left yet.
    asked: bool,
    closed: bool,
}

/// Towards a player on another machine. What is too fast for him is melted into one answer.
pub(crate) struct Line {
    pub id: u64,
    slot: Mutex<Slot>,
    moved: Condvar,
}

impl Line {
    fn slot(&self) -> MutexGuard<'_, Slot> {
        self.slot.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn welcome(&self, welcome: Welcome) {
        self.slot().welcome = Some(welcome);
        self.moved.notify_all();
    }

    pub fn post(&self, new: Answer) {
        let mut slot = self.slot();
        let mut said = slot.answer.take().unwrap_or_default();
        let old = std::mem::take(&mut said.said);
        said.head = new.head.or(said.head);
        said.view = new.view.or(said.view);
        said.done |= new.done;
        said.closed |= new.closed;
        said.said = old.into_iter().chain(new.said).collect();
        let extra = said.said.len().saturating_sub(SAID);
        said.said.drain(..extra);
        slot.answer = Some(said);
        self.moved.notify_all();
    }

    /// Hangs up once what was posted has left.
    pub fn close(&self) {
        self.slot().closed = true;
        self.moved.notify_all();
    }

    /// Sends what is posted until the line closes.
    fn write(&self, mut out: Writer) -> io::Result<()> {
        loop {
            let mut slot = self.slot();
            while slot.welcome.is_none() && slot.answer.is_none() && !slot.closed {
                let (back, wait) =
                    (self.moved.wait_timeout(slot, PULSE)).unwrap_or_else(PoisonError::into_inner);
                slot = back;
                if wait.timed_out() {
                    break;
                }
            }
            if let Some(welcome) = slot.welcome.take() {
                drop(slot);
                out.send(&welcome)?;
                continue;
            }
            let answer = slot.answer.take();
            if answer.is_none() && slot.closed {
                return Ok(());
            }
            drop(slot);
            let answer = answer.unwrap_or_default();
            out.send(&answer)?;
            if answer.done {
                self.slot().asked = false;
                self.moved.notify_all();
            }
        }
    }

    /// Passes on what he asks for, one thing at a time, until he is gone.
    fn read(&self, mut from: Reader, tell: &Tell) -> io::Result<()> {
        loop {
            let Message::Ask(ask) = from.read(SMALL, SILENCE)? else {
                continue;
            };
            self.slot().asked = true;
            tell(Event::Ask(self.id, ask));
            let mut slot = self.slot();
            while slot.asked && !slot.closed {
                slot = (self.moved.wait(slot)).unwrap_or_else(PoisonError::into_inner);
            }
            if slot.closed {
                return Ok(());
            }
        }
    }
}

type Tell = Arc<dyn Fn(Event) + Send + Sync>;

pub(crate) struct Door {
    pub port: u16,
    closed: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Door {
    /// Listens on `port`, on any that is free when it is 0.
    /// shortcut: IPv4 only, the day someone has nothing else to join by
    pub fn open(port: u16, key: Key, tell: Tell) -> io::Result<Door> {
        let listener = TcpListener::bind((Ipv4Addr::UNSPECIFIED, port))?;
        let port = listener.local_addr()?.port();
        let closed = Arc::new(AtomicBool::new(false));
        let shut = closed.clone();
        let thread = thread::Builder::new()
            .name("door".into())
            .spawn(move || listen(&listener, key, &tell, &shut))?;
        Ok(Door {
            port,
            closed,
            thread: Some(thread),
        })
    }
}

impl Drop for Door {
    /// The port is free again at the end.
    fn drop(&mut self) {
        self.closed.store(true, Ordering::Relaxed);
        let own = SocketAddr::from((Ipv4Addr::LOCALHOST, self.port));
        // wakes it up
        if TcpStream::connect_timeout(&own, Duration::from_secs(1)).is_ok()
            && let Some(thread) = self.thread.take()
        {
            let _ = thread.join(); // a panic has already been reported
        }
    }
}

fn listen(listener: &TcpListener, key: Key, tell: &Tell, closed: &AtomicBool) {
    let count = Arc::new(AtomicUsize::new(0));
    loop {
        let stream = listener.accept();
        if closed.load(Ordering::Relaxed) {
            return;
        }
        let Ok((stream, _)) = stream else {
            thread::sleep(Duration::from_millis(100)); // too many open files, for instance
            continue;
        };
        if count.load(Ordering::Relaxed) >= LINES {
            continue; // hung up on
        }
        count.fetch_add(1, Ordering::Relaxed);
        let (own, tell) = (count.clone(), tell.clone());
        let serve = move || {
            let _ = serve(stream, key, &tell); // whoever is refused is hung up on
            own.fetch_sub(1, Ordering::Relaxed);
        };
        if thread::Builder::new()
            .name("line".into())
            .spawn(serve)
            .is_err()
        {
            count.fetch_sub(1, Ordering::Relaxed);
        }
    }
}

fn serve(stream: TcpStream, key: Key, tell: &Tell) -> io::Result<()> {
    stream.set_nodelay(true)?;
    stream.set_write_timeout(Some(STUCK))?;
    let own = stream.try_clone()?;
    let (mut reader, mut writer) = admit(stream, key)?;
    if reader.read::<u16>(SMALL, GREETING)? != PROTOCOL {
        let why = "L'hôte joue avec une autre version du jeu";
        return writer.send(&Welcome::No(why.into()));
    }
    let hello: Hello = reader.read(SMALL, GREETING)?;
    let line = Arc::new(Line {
        id: fresh(),
        slot: Mutex::default(),
        moved: Condvar::new(),
    });
    let out = line.clone();
    let sender = thread::Builder::new()
        .name("answers".into())
        .spawn(move || {
            let _ = out.write(writer); // he is gone: the reading ends too
            out.close();
            let _ = own.shutdown(Shutdown::Both);
        })?;
    tell(Event::Hello(hello, line.clone()));
    let _ = line.read(reader, tell); // same
    line.close();
    tell(Event::Gone(line.id));
    let _ = sender.join(); // a panic has already been reported
    Ok(())
}

/// Whether the game of this key is already open to others on this machine.
pub(crate) fn hosted(port: u16, key: Key) -> bool {
    let here = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
    let stream = TcpStream::connect_timeout(&here, GREETING);
    stream.is_ok_and(|stream| knock(stream, key).is_ok())
}

/// The address of this machine on its network, for the invitations.
pub(crate) fn address() -> Option<String> {
    let probe = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).ok()?;
    // sends nothing: only picks the way out
    probe.connect((Ipv4Addr::new(192, 0, 2, 1), 9)).ok()?;
    Some(probe.local_addr().ok()?.ip().to_string())
}
