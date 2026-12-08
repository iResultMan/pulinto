//! Cinnamon on X11 (6.6 and later): XKB reads the layout, Cinnamon switches it.
//!
//! Cinnamon keeps track of the layout it chose and, a few milliseconds after
//! anyone else locks another XKB group, locks its own one back. So the switch
//! has to be told to Cinnamon first (`ActivateInputSourceIndex`), and only then
//! locked on every keyboard device as on any X11 session.
//!
//! The D-Bus calls live on a thread of their own: the caller holds the grabbed
//! keyboard and must not wait on a busy desktop for longer than [`PATIENCE`].

use crate::x11::X11LayoutController;
use crate::{LayoutController, LayoutError};
use std::sync::mpsc;
use std::sync::Mutex;
use std::time::Duration;

const BUS: &str = "org.Cinnamon";
const PATH: &str = "/org/Cinnamon";
const PATIENCE: Duration = Duration::from_millis(500);

struct Request {
    group: u8,
    done: mpsc::Sender<Result<(), String>>,
}

pub struct CinnamonLayoutController {
    x11: X11LayoutController,
    requests: Mutex<mpsc::Sender<Request>>,
}

impl CinnamonLayoutController {
    /// Fails when this desktop has no such method (Cinnamon before 6.6).
    pub fn new() -> Result<Self, LayoutError> {
        let x11 = X11LayoutController::new()?;
        let (requests, incoming) = mpsc::channel::<Request>();
        let (ready, started) = mpsc::channel();
        std::thread::spawn(move || serve(&ready, &incoming));
        match started.recv_timeout(PATIENCE) {
            Ok(Ok(())) => Ok(Self {
                x11,
                requests: Mutex::new(requests),
            }),
            _ => Err(LayoutError::Unsupported),
        }
    }

    fn tell_cinnamon(&self, group: u8) -> Result<(), String> {
        let (done, answer) = mpsc::channel();
        self.requests
            .lock()
            .map_err(|error| error.to_string())?
            .send(Request { group, done })
            .map_err(|error| error.to_string())?;
        answer
            .recv_timeout(PATIENCE)
            .map_err(|error| error.to_string())?
    }
}

fn serve(ready: &mpsc::Sender<Result<(), String>>, requests: &mpsc::Receiver<Request>) {
    let call = |connection: &zbus::blocking::Connection, method: &str, group: Option<i32>| {
        match group {
            Some(index) => connection.call_method(Some(BUS), PATH, Some(BUS), method, &(index,)),
            None => connection.call_method(Some(BUS), PATH, Some(BUS), method, &()),
        }
        .map(drop)
        .map_err(|error| error.to_string())
    };
    let connection = zbus::blocking::Connection::session().map_err(|error| error.to_string());
    let probe = connection
        .as_ref()
        .map_err(Clone::clone)
        .and_then(|connection| call(connection, "GetInputSources", None));
    let usable = probe.is_ok();
    let _ = ready.send(probe);
    let (Ok(connection), true) = (connection, usable) else {
        return;
    };
    for request in requests {
        // The input sources are listed in the order of the XKB groups (up to
        // three of them, which covers every pair the daemon converts between).
        let index = Some(i32::from(request.group));
        let _ = request
            .done
            .send(call(&connection, "ActivateInputSourceIndex", index));
    }
}

impl LayoutController for CinnamonLayoutController {
    fn name(&self) -> &'static str {
        "Cinnamon (XKB)"
    }

    fn get_current_group(&self) -> Result<u8, LayoutError> {
        self.x11.get_current_group()
    }

    fn set_group(&self, group: u8) -> Result<(), LayoutError> {
        // A silent desktop still gets the plain XKB switch.
        if let Err(error) = self.tell_cinnamon(group) {
            eprintln!("Cinnamon did not take the layout switch: {error}");
        }
        self.x11.set_group(group)
    }

    fn layout_ids(&self) -> Vec<String> {
        self.x11.layout_ids()
    }

    fn layout_variants(&self) -> Vec<String> {
        self.x11.layout_variants()
    }

    fn switches_through_desktop(&self) -> bool {
        true
    }
}
