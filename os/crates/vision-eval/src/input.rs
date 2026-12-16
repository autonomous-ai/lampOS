//! What the person beside the lamp types during a session: read on its own
//! thread, so `stop` is heard during a countdown too, and a stray Enter typed
//! during a countdown is thrown away instead of answering the next prompt
//! (it would stamp a seat change at the wrong moment).

use std::{
    io::BufRead,
    sync::mpsc::{self, Receiver, TryRecvError},
    thread,
};

/// The word that ends a session at any moment.
pub const STOP: &str = "stop";

/// Lines typed, trimmed, in order.
pub struct Input {
    lines: Receiver<String>,
}

impl Input {
    /// Read `from` (the terminal) on its own thread until it ends.
    pub fn start(from: impl BufRead + Send + 'static) -> Self {
        let (send, lines) = mpsc::channel();
        thread::Builder::new()
            .name("session-input".into())
            .spawn(move || {
                for line in from.lines() {
                    let Ok(line) = line else { break };
                    if send.send(line.trim().to_owned()).is_err() {
                        break;
                    }
                }
            })
            .expect("a thread for the session's input");
        Self { lines }
    }

    /// The next line typed, waiting for it; none once input has ended.
    pub fn line(&self) -> Option<String> {
        self.lines.recv().ok()
    }

    /// Whether `stop` has been typed (or input has ended), without waiting;
    /// any other lines typed meanwhile are thrown away.
    pub fn stopped(&self) -> bool {
        loop {
            match self.lines.try_recv() {
                Ok(line) if line == STOP => return true,
                Ok(_) => {}
                Err(TryRecvError::Empty) => return false,
                Err(TryRecvError::Disconnected) => return true,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::{
        io::{BufReader, Cursor, Read},
        sync::mpsc::Sender,
        time::Duration,
    };

    use super::*;

    /// A terminal that types what a test sends, and stays open until the
    /// sender is dropped.
    struct Typed(Receiver<Vec<u8>>, Vec<u8>);

    impl Read for Typed {
        fn read(&mut self, out: &mut [u8]) -> std::io::Result<usize> {
            if self.1.is_empty() {
                match self.0.recv() {
                    Ok(bytes) => self.1 = bytes,
                    Err(_) => return Ok(0),
                }
            }
            let count = out.len().min(self.1.len());
            out[..count].copy_from_slice(&self.1[..count]);
            self.1.drain(..count);
            Ok(count)
        }
    }

    fn typed() -> (Sender<Vec<u8>>, Input) {
        let (send, receive) = mpsc::channel();
        (
            send,
            Input::start(BufReader::new(Typed(receive, Vec::new()))),
        )
    }

    fn settle() {
        thread::sleep(Duration::from_millis(50));
    }

    #[test]
    fn lines_come_in_order_and_end_with_the_input() {
        let input = Input::start(Cursor::new("  skip \n\nnext\n"));
        assert_eq!(input.line().as_deref(), Some("skip"));
        assert_eq!(input.line().as_deref(), Some(""));
        assert_eq!(input.line().as_deref(), Some("next"));
        assert_eq!(input.line(), None);
    }

    #[test]
    fn stop_is_heard_and_stray_lines_are_thrown_away() {
        let (terminal, input) = typed();
        assert!(!input.stopped());
        // An Enter during a countdown does not answer the next prompt.
        terminal.send(b"\n".to_vec()).unwrap();
        settle();
        assert!(!input.stopped());
        terminal.send(b"ok\n".to_vec()).unwrap();
        settle();
        assert_eq!(input.line().as_deref(), Some("ok"));
        terminal.send(b" stop\n".to_vec()).unwrap();
        settle();
        assert!(input.stopped());
        // Input that ends stops the session: nobody is there to answer.
        drop(terminal);
        settle();
        assert!(input.stopped());
    }
}
