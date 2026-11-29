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
    io::{self, Read, Write},
    net::{IpAddr, Ipv4Addr, Shutdown, SocketAddr, TcpListener, TcpStream},
    time::{Duration, Instant},
};

use crate::{image, import::owned_directory};

use protocol::{Request, Status, TOKEN_SIZE};

const DRIVER_MANAGEMENT_IP: IpAddr = IpAddr::V4(Ipv4Addr::new(10, 0, 2, 15));
const REQUEST_TIMEOUT: Duration = Duration::from_secs(60);
const REPLY_TIMEOUT: Duration = Duration::from_secs(1);

pub fn serve(address: SocketAddr, directory: &OsStr, token_path: &OsStr) -> io::Result<()> {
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
    listen(listener, directory, token, entropy)
}

fn listen(
    listener: TcpListener,
    directory: File,
    token: [u8; protocol::TOKEN_SIZE],
    mut entropy: File,
) -> io::Result<()> {
    loop {
        let (mut stream, _) = listener.accept()?;
        let mut input = receive::DeadlineRead(&stream, Instant::now() + REQUEST_TIMEOUT);
        let (status, id) = process(&mut input, &directory, &token, &mut entropy);
        respond(&mut stream, status, id);
    }
}

fn respond(stream: &mut TcpStream, status: Status, id: u64) {
    if stream.set_write_timeout(Some(REPLY_TIMEOUT)).is_ok() {
        let _ = stream.write_all(&protocol::reply(status, id));
    }
    let _ = stream.shutdown(Shutdown::Write);
}

fn process(
    input: &mut impl Read,
    directory: &File,
    token: &[u8; TOKEN_SIZE],
    entropy: &mut impl Read,
) -> (Status, u64) {
    let read_only = match protocol::request(input, token) {
        Ok(Request::Upload { read_only }) => read_only,
        Ok(Request::Select(_)) => return (Status::Unavailable, 0),
        Err(error) => return (error, 0),
    };
    let image = match receive::image(input) {
        Ok(image) => image,
        Err(error) => return (error, 0),
    };
    publish::attachment(directory, &image, read_only, entropy)
}
