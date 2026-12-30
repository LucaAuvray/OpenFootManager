//! `ofm heberger`: a shared game on a machine without a window.

use std::error::Error;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::RecvTimeoutError;
use std::time::Duration;

use ofm_play::{Desk, Order, Sharing};

/// Hosts until someone presses Enter. Started by the system, without a keyboard, it goes on until it is stopped.
pub fn run(path: PathBuf, sharing: Sharing) -> Result<(), Box<dyn Error>> {
    let mut desk = Desk::open(PathBuf::new(), || ()); // it makes no world
    desk.send(Order::Host(path, sharing));
    let first = desk.answers.recv()?;
    if let Some(wrong) = first.said.iter().find(|s| !s.good) {
        return Err(wrong.text.clone().into());
    }
    first.said.iter().for_each(|s| println!("{}", s.text));
    println!(
        "L'adresse est celle de cette machine sur son réseau : par Internet, donnez celle d'un VPN ou de votre box.\n\
         La partie s'enregistre dès que personne ne joue pendant dix secondes. Entrée : enregistrer et arrêter."
    );
    let over = Arc::new(AtomicBool::new(false));
    let end = over.clone();
    std::thread::spawn(move || {
        let read = std::io::stdin().read_line(&mut String::new());
        end.store(read.is_ok_and(|n| n > 0), Ordering::Relaxed);
    });
    while !over.load(Ordering::Relaxed) {
        match desk.answers.recv_timeout(Duration::from_millis(500)) {
            Ok(answer) => answer.said.iter().for_each(|s| println!("{}", s.text)),
            Err(RecvTimeoutError::Timeout) => {}
            Err(e) => return Err(e.into()),
        }
    }
    desk.close();
    Ok(())
}
