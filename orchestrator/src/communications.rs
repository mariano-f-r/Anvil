use std::{error::Error, fmt::Display, ops::Deref, path::Path};

use serial2_tokio::SerialPort;
use tokio::{
    fs,
    sync::{mpsc, oneshot},
};

use crate::protocol::{ACK, AnvilPacket, GpioInstruction, PING};

#[derive(Debug)]
pub enum ManagerMessages {
    NewJob(Vec<GpioInstruction>),
    NewSignalGen(SignalGenHandle),
}

#[derive(Debug)]
pub struct SignalGenHandle {
    job_send: Option<oneshot::Sender<Vec<GpioInstruction>>>,
    response: mpsc::UnboundedReceiver<oneshot::Sender<Vec<GpioInstruction>>>,
}

impl SignalGenHandle {
    pub fn new(
        job_send: oneshot::Sender<Vec<GpioInstruction>>,
        response: mpsc::UnboundedReceiver<oneshot::Sender<Vec<GpioInstruction>>>,
    ) -> Self {
        Self {
            job_send: Some(job_send),
            response,
        }
    }

    // this is ugly. we have to manually check to see if the handle is available before sending,
    // lest we risk data loss.
    pub fn send_job(&mut self, job: Vec<GpioInstruction>) -> Result<(), Box<dyn Error>> {
        let handle = self.job_send.take();

        if let Some(h) = handle {
            h.send(job);
            Ok(())
        } else {
            Err(Box::new(SignalGenHandleError::NotAvailable))
        }
    }

    pub fn is_available(&self) -> bool {
        self.job_send.is_some()
    }
}

#[derive(Debug)]
enum SignalGenHandleError {
    NotAvailable,
    NotSent,
}

impl Error for SignalGenHandleError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        None
    }

    fn description(&self) -> &str {
        "description() is deprecated; use Display"
    }

    fn cause(&self) -> Option<&dyn Error> {
        self.source()
    }
}

impl Display for SignalGenHandleError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match *self {
            SignalGenHandleError::NotAvailable => {
                write!(f, "handle is busy and cannot process the request")
            }
            SignalGenHandleError::NotSent => {
                write!(f, "unable to send job to handle")
            }
        }
    }
}

pub async fn signal_gen_manager(mut rx: mpsc::UnboundedReceiver<ManagerMessages>) {
    println!("Signal gen manager task online");

    loop {
        if let Some(msg) = rx.recv().await {
            dbg!(msg);
        }
    }
}

pub async fn signal_gen_scanner(tx: mpsc::UnboundedSender<ManagerMessages>) {
    let mut entries = fs::read_dir("/dev")
        .await
        .expect("Should be able to read entries");

    println!("Scanner started");

    while let Some(entry) = entries
        .next_entry()
        .await
        .expect("Should be able to read next entry")
    {
        match entry.file_name().into_string() {
            Ok(name) => {
                if name.starts_with("ttyACM") {
                    let port = SerialPort::open(entry.path(), 115200).unwrap();

                    let mut buf: [u8; 128] = [0; 128];

                    println!("Writing");
                    port.write(&PING).await.unwrap();
                    println!("Reading");
                    match port.read(&mut buf).await {
                        Ok(byte_count) => {
                            let resp = &buf[..byte_count];

                            if resp == &ACK {
                                println!(
                                    "Found Anvil Signal Gen device on {}",
                                    entry.path().display()
                                );

                                let (job_send, job_rx) = oneshot::channel();
                                let (response_send, response_rx) = mpsc::unbounded_channel();

                                tokio::spawn(async move {
                                    signal_gen_task(job_rx, response_send, port, entry.path())
                                });

                                let handle = SignalGenHandle::new(job_send, response_rx);

                                tx.send(ManagerMessages::NewSignalGen(handle));
                            }
                        }
                        Err(e) => {
                            dbg!(e);
                        }
                    }
                    println!("Done");
                }
            }
            Err(e) => {
                dbg!(e);
            }
        }
    }

    println!("Scanner finished");
}

async fn signal_gen_task(
    rx: oneshot::Receiver<Vec<GpioInstruction>>,
    tx: mpsc::UnboundedSender<oneshot::Sender<Vec<GpioInstruction>>>,
    port: SerialPort,
    path: impl AsRef<Path>,
) {
    let mut rx = rx;
    while fs::metadata(&path).await.is_ok() {
        if let Ok(job) = rx.await {
            // serialize into bytes, expect ACK at each packet sent.
            // run
            // return result
        }
        let (new_send, new_rx) = oneshot::channel();

        tx.send(new_send);

        rx = new_rx;
    }
}
