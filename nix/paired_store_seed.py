import subprocess

from storage_client import remaining


def make_store(store, root, *, deadline=None):
    def run(command):
        subprocess.run(command, check=True,
                       timeout=None if deadline is None else remaining(deadline))

    archive = root / "seed.tar"
    run(["tar", "--numeric-owner", "--owner=0", "--group=0", "-C", root,
         "-cf", archive, "attachments"])
    with store.open("xb") as image:
        image.truncate(32 << 20)
    run(["mkfs.ext4", "-q", "-F", "-d", archive, store])


def probe_store(root, storage, payloads, deadline):
    attachments = root / "attachments"
    attachments.mkdir(mode=0o700)
    for image_id, payload in enumerate(payloads, 1):
        source = root / f"disk-{image_id}.raw"
        source.write_bytes(payload)
        mode = ["--read-only"] if image_id == 2 else []
        subprocess.run([storage, "--import-attachment", str(image_id), source,
                        attachments, "disk.raw", *mode], check=True, timeout=remaining(deadline))
        source.unlink()
    store = root / "probe.raw"
    make_store(store, root, deadline=deadline)
    return store
