import sys
from pathlib import Path


def main(payload_path, image_path):
    payload = Path(payload_path).read_bytes()
    payload += bytes(-len(payload) % 16)
    setup = bytearray(1024)
    setup[0x1F1] = 1
    setup[0x1F4:0x1F8] = (len(payload) // 16).to_bytes(4, "little")
    setup[0x1FE:0x200] = b"\x55\xaa"
    setup[0x201] = 0x62
    setup[0x202:0x206] = b"HdrS"
    setup[0x206:0x208] = b"\x0c\x02"
    setup[0x211] = 1
    setup[0x22C:0x230] = b"\xff\xff\xff\x0f"
    setup[0x236] = 1
    setup[0x238:0x23C] = (512).to_bytes(4, "little")
    Path(image_path).write_bytes(setup + payload)


if __name__ == "__main__":
    main(*sys.argv[1:])
