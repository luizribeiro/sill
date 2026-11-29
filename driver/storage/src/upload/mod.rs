mod auth;
mod protocol;
mod publish;
mod receive;
mod select;
#[cfg(test)]
mod tests;

use std::{
    ffi::OsStr,
    fs::File,
    io::{self, Write},
    net::{IpAddr, Ipv4Addr, Shutdown, SocketAddr, TcpListener, TcpStream},
    thread,
    time::{Duration, Instant},
};

use crate::{IMAGE_SIZE, device::Device, image, import::owned_directory, validate_block_length};

use protocol::{Request, Status};
use publish::attachment as upload;
use select::Selection;

const DRIVER_MANAGEMENT_IP: IpAddr = IpAddr::V4(Ipv4Addr::new(10, 0, 2, 15));
const REQUEST_TIMEOUT: Duration = Duration::from_secs(60);
const REPLY_TIMEOUT: Duration = Duration::from_secs(1);

pub fn serve(address: SocketAddr, directory: &OsStr, token_path: &OsStr) -> io::Result<()> {
    serve_requests(address, directory, token_path, IMAGE_SIZE, None)
}

pub fn serve_selecting(
    address: SocketAddr,
    directory: &OsStr,
    token_path: &OsStr,
    read_only: bool,
) -> io::Result<()> {
    serve_selecting_at_capacity(address, directory, token_path, read_only, IMAGE_SIZE)
}

pub fn serve_selecting_at_capacity(
    address: SocketAddr,
    directory: &OsStr,
    token_path: &OsStr,
    read_only: bool,
    capacity_bytes: u64,
) -> io::Result<()> {
    validate_block_length(capacity_bytes)?;
    let selection = Selection {
        device: Device::open()?,
        read_only,
    };
    serve_requests(
        address,
        directory,
        token_path,
        capacity_bytes,
        Some(selection),
    )
}

fn serve_requests(
    address: SocketAddr,
    directory: &OsStr,
    token_path: &OsStr,
    capacity_bytes: u64,
    selection: Option<Selection>,
) -> io::Result<()> {
    if !address.ip().is_loopback() && address.ip() != DRIVER_MANAGEMENT_IP {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "upload listener requires a loopback or pinned Driver management address",
        ));
    }
    let token = auth::load(token_path)?;
    let directory = image::pin_no_follow(directory)?;
    owned_directory(&directory)?;
    let entropy = File::open("/dev/urandom")?;
    let listener = TcpListener::bind(address)?;
    println!("SILL_DRIVER_UPLOAD_LISTENING {}", listener.local_addr()?);
    listen(
        listener,
        directory,
        token,
        entropy,
        capacity_bytes,
        selection.as_ref(),
    )
}

fn listen(
    listener: TcpListener,
    directory: File,
    token: [u8; protocol::TOKEN_SIZE],
    mut entropy: File,
    capacity_bytes: u64,
    selection: Option<&Selection>,
) -> io::Result<()> {
    loop {
        let (mut stream, _) = listener.accept()?;
        let mut input = receive::DeadlineRead(&stream, Instant::now() + REQUEST_TIMEOUT);
        let (status, id) = match protocol::request(&mut input, &token, capacity_bytes) {
            Ok(Request::Upload { read_only, bytes }) => {
                upload(&mut input, &directory, read_only, bytes, &mut entropy)
            }
            Ok(Request::Select(id)) => match selection
                .ok_or(Status::Unavailable)
                .and_then(|selection| selection.attach(&directory, id, capacity_bytes))
            {
                Ok(session) => {
                    // A network peer may stall. Keep network requests off the polling thread.
                    let worker = thread::Builder::new().spawn(move || {
                        if let Err(error) =
                            listen(listener, directory, token, entropy, capacity_bytes, None)
                        {
                            eprintln!("sill-storage: upload listener stopped: {error}");
                        }
                    });
                    if let Err(error) = worker {
                        eprintln!("sill-storage: cannot continue upload listener: {error}");
                    }
                    let (status, id) = match session.wait_for_acceptance() {
                        Ok(()) => (Status::Success, id.get()),
                        Err(_) => (Status::Unavailable, 0),
                    };
                    respond(&mut stream, status, id);
                    drop(stream);
                    session.serve();
                }
                Err(status) => (status, 0),
            },
            Err(status) => (status, 0),
        };
        respond(&mut stream, status, id);
    }
}

fn respond(stream: &mut TcpStream, status: Status, id: u64) {
    if stream.set_write_timeout(Some(REPLY_TIMEOUT)).is_ok() {
        let _ = stream.write_all(&protocol::reply(status, id));
    }
    let _ = stream.shutdown(Shutdown::Write);
}
