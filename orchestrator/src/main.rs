use axum::{Router, extract, http::StatusCode, response, routing};
use tokio::{
    fs, join,
    sync::mpsc::{UnboundedSender, unbounded_channel},
};

use crate::{
    communications::{ManagerMessages, signal_gen_manager, signal_gen_scanner},
    protocol::{AnvilPacket, GpioInstruction},
};

mod communications;
mod protocol;

// ok general architecture stuff
// shared state should be:
// SQL connection pool
// signal gen worker pool (more specifically, a queue for it)
// need to figure out way to get response back

// in the meantime, i think i have a nice way for one way communcation
// there is a manager task for managing all the signal generators. it receives events via an mpsc
// receiver. there are two kinds of events write now. one, a new signalgen is plugged in. this
// event will be sent by a task polling the fs to see if new ACM devices come online, then, pinging
// them to see that they are indeed Anvil signalgens, then, and only then, sending it as an event
// for the manager thread. the other event is a new job, sent by the axum service. once the manager
// thread sees this, it will find a not busy signalgen, and assign it a job, somehow.
//
// how does the manager thread manage the signal gens. i guess it could just hold a message passing
// handle and send it it's work, including a response handle. that seems kind of lame
//
// better idea, what if each worker handle has an Option<oneshot tx> and an mpsc Receiver, which sends
// an enum encoding the results it gets from the signal gen. Each handle starts with Some(oneshot
// tx), for sending jobs. once a job is sent, this is consumed, and becomes None. Once the worker
// finishes, it sends a new handle over the mpsc Transmitter
//
// so when an event is received from the axum service, the manager thread loops through the
// handles, and finds one that is not busy (has Some(oneshot tx)) and sends over a job. but if it's
// doing that, then when does it ever check the mpsc receiver? I guess i could just loop over all
// the handles and check each time. Wouldn't be that expensive, because I'd just be evaluating if
// the oneshot tx is None, if so, then do a nonblocking poll
//
// an interesting idea is since it's mpsc, just have all the signal gen tasks send to one consumer
// in the manager thread (as opposed to sending to handles), but then on a task completion, we'd
// have to figure out who is who, and give the correct handle the oneshot tx. let's not.

#[derive(Clone)]
struct WorkerPool {
    signal_gen_manager: UnboundedSender<ManagerMessages>,
}

#[tokio::main]
async fn main() {
    println!("Hello");

    let (signal_gen_tx, signal_gen_rx) = unbounded_channel();

    let scanner_signal_gen_handle = signal_gen_tx.clone();

    let serial_handle = tokio::spawn(async move { signal_gen_manager(signal_gen_rx).await });
    let scanner_handle =
        tokio::spawn(async move { signal_gen_scanner(scanner_signal_gen_handle).await });
    scanner_handle.await;

    let workers = WorkerPool {
        signal_gen_manager: signal_gen_tx,
    };

    let app = Router::new()
        .route("/", routing::get(index_get).post(index_post))
        .route("/jobs", routing::post(new_job))
        .with_state(workers);

    let listener = tokio::net::TcpListener::bind("127.0.0.1:8000")
        .await
        .unwrap();

    let web_server = axum::serve(listener, app);

    println!("Visit http://127.0.0.1:8000");
    join!(serial_handle, web_server);
}

async fn index_get() -> response::Html<String> {
    fs::read_to_string("index.html").await.unwrap().into()
}

async fn index_post() -> String {
    let val = AnvilPacket::JobStart;

    serde_json::to_string(&val).unwrap()
}

async fn new_job(
    extract::State(state): extract::State<WorkerPool>,
    extract::Json(payload): extract::Json<Vec<GpioInstruction>>,
) -> Result<(), StatusCode> {
    dbg!(&payload);
    state
        .signal_gen_manager
        .send(ManagerMessages::NewJob(payload))
        .map_err(|e| {
            eprintln!("{e}");
            StatusCode::INTERNAL_SERVER_ERROR
        })?;
    Ok(())
}
