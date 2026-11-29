from contextlib import contextmanager
import os
import socket
import stat
import struct
import time

IMAGE_SIZE = 1024 * 1024
CHUNK_BYTES = 64 * 1024
HOST = "127.0.0.1"


def remaining(deadline):
    timeout = deadline - time.monotonic()
    if timeout <= 0:
        raise TimeoutError("Sill startup deadline elapsed")
    return timeout


def disk_capacity(length):
    if not 0 < length < 2**63 or length % 512:
        raise ValueError("disk size must be a positive multiple of 512 bytes within the Driver offset range")
    return length


@contextmanager
def open_image(path):
    descriptor = os.open(path, os.O_RDONLY | os.O_NONBLOCK)
    with os.fdopen(descriptor, "rb", buffering=0) as image:
        metadata = os.fstat(image.fileno())
        if not stat.S_ISREG(metadata.st_mode):
            raise ValueError("the image must be a regular raw file")
        yield image, disk_capacity(metadata.st_size)


def read_image(path):
    with open_image(path) as (image, length):
        if length != IMAGE_SIZE:
            raise ValueError("the image must be a regular 1 MiB raw file")
        data = image.read(IMAGE_SIZE + 1)
        if len(data) != IMAGE_SIZE:
            raise ValueError("the image changed length while reading")
        return data


def exchange(port, deadline, header, data=b""):
    return _exchange(port, deadline, header, (data,))


def _exchange(port, deadline, header, chunks):
    with socket.create_connection((HOST, port), timeout=remaining(deadline)) as connection:
        connection.settimeout(remaining(deadline))
        connection.sendall(header)
        for chunk in chunks:
            connection.settimeout(remaining(deadline))
            connection.sendall(chunk)
        connection.shutdown(socket.SHUT_WR)
        reply = bytearray()
        while len(reply) < 9:
            connection.settimeout(remaining(deadline))
            chunk = connection.recv(9 - len(reply))
            if not chunk:
                raise RuntimeError("Driver closed the connection before replying")
            reply.extend(chunk)
        return struct.unpack("!BQ", reply)


def upload(port, deadline, token, read_only, data):
    header = b"SILLUP01" + token + struct.pack("!BI", int(read_only), len(data))
    return _upload(port, deadline, header, (data,))


def upload_file(port, deadline, token, read_only, image, length):
    disk_capacity(length)
    if length == IMAGE_SIZE:
        header = b"SILLUP01" + token + struct.pack("!BI", int(read_only), length)
    else:
        header = b"SILLUP02" + token + struct.pack("!BQ", int(read_only), length)
    return _upload(port, deadline, header, _image_chunks(image, length))


def _image_chunks(image, length):
    left = length
    while left:
        count = min(CHUNK_BYTES, left)
        chunk = image.read(count)
        if len(chunk) != count:
            raise ValueError("the image changed length while reading")
        left -= count
        if left == 0 and (image.read(1) or os.fstat(image.fileno()).st_size != length):
            raise ValueError("the image changed length while reading")
        yield chunk


def _upload(port, deadline, header, chunks):
    status, image_id = _exchange(port, deadline, header, chunks)
    if status != 0 or image_id == 0:
        raise RuntimeError(f"Driver upload failed with status {status} and ID {image_id}")
    return image_id


def attach(port, deadline, token, image_id):
    header = b"SILLSEL1" + token + struct.pack("!Q", image_id)
    status, returned = exchange(port, deadline, header)
    if status != 0 or returned != image_id:
        raise RuntimeError(f"Driver selection failed with status {status} and ID {returned}")
