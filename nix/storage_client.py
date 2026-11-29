import os
import socket
import stat
import struct
import time

IMAGE_SIZE = 1024 * 1024
HOST = "127.0.0.1"


def remaining(deadline):
    timeout = deadline - time.monotonic()
    if timeout <= 0:
        raise TimeoutError("Sill startup deadline elapsed")
    return timeout


def read_image(path):
    descriptor = os.open(path, os.O_RDONLY | os.O_NONBLOCK)
    with os.fdopen(descriptor, "rb") as image:
        metadata = os.fstat(image.fileno())
        if not stat.S_ISREG(metadata.st_mode) or metadata.st_size != IMAGE_SIZE:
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
    status, image_id = exchange(port, deadline, header, data)
    if status != 0 or image_id == 0:
        raise RuntimeError(f"Driver upload failed with status {status} and ID {image_id}")
    return image_id


def attach(port, deadline, token, image_id):
    header = b"SILLSEL1" + token + struct.pack("!Q", image_id)
    status, returned = exchange(port, deadline, header)
    if status != 0 or returned != image_id:
        raise RuntimeError(f"Driver selection failed with status {status} and ID {returned}")
